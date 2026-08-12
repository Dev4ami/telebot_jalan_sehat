// Offline field lookup + win recording. Loads the core Rust logic via WASM,
// keeps the event snapshot in IndexedDB, and answers lookups with NO network —
// the same logic the server runs online.
//
// Two sync legs:
//   ▼ sync():      server -> HP  (download snapshot, when online)
//   ▲ pushWins():  HP -> server  (upload wins recorded offline, when back online)
// Wins recorded in the field are queued in IndexedDB (store "pendingWins") and
// merged into the in-memory snapshot so a re-check shows "sudah menang" offline.

import init, { LookupEngine } from "./pkg/jalan_sehat_wasm.js";

const $ = (s) => document.querySelector(s);

// ----- IndexedDB: snapshots (by event id) + pendingWins (by ticket id) ------

const DB_NAME = "jalan-sehat";
const STORE = "snapshots";
const PENDING = "pendingWins";

function openDb() {
  return new Promise((resolve, reject) => {
    const req = indexedDB.open(DB_NAME, 2);
    req.onupgradeneeded = (e) => {
      const db = req.result;
      if (!db.objectStoreNames.contains(STORE)) db.createObjectStore(STORE, { keyPath: "eventId" });
      if (!db.objectStoreNames.contains(PENDING)) db.createObjectStore(PENDING, { keyPath: "key" });
    };
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error);
  });
}

function txDone(tx) {
  return new Promise((resolve, reject) => {
    tx.oncomplete = () => resolve();
    tx.onerror = () => reject(tx.error);
    tx.onabort = () => reject(tx.error);
  });
}

async function idbPut(store, record) {
  const db = await openDb();
  const tx = db.transaction(store, "readwrite");
  tx.objectStore(store).put(record);
  return txDone(tx);
}

async function idbGetAll(store) {
  const db = await openDb();
  return new Promise((resolve, reject) => {
    const req = db.transaction(store, "readonly").objectStore(store).getAll();
    req.onsuccess = () => resolve(req.result || []);
    req.onerror = () => reject(req.error);
  });
}

async function idbClear(store) {
  const db = await openDb();
  const tx = db.transaction(store, "readwrite");
  tx.objectStore(store).clear();
  return txDone(tx);
}

async function idbGetLatestSnapshot() {
  const all = await idbGetAll(STORE);
  all.sort((a, b) => (b.syncedAt || 0) - (a.syncedAt || 0));
  return all[0] || null;
}

// Pending wins for the currently-loaded event.
async function pendingForEvent(eventId) {
  const all = await idbGetAll(PENDING);
  return all.filter((w) => w.eventId === eventId);
}

// ----- engine state ---------------------------------------------------------

let engine = null;
let loadedSnapshot = null; // parsed snapshot object of the loaded event
let loadedMeta = null; // { eventId, syncedAt, name }

function setStatus(text, cls) {
  const el = $("#status");
  el.textContent = text;
  el.className = "pill " + (cls || "");
}

// Build the engine from a snapshot object, folding in any queued offline wins so
// an offline re-check reports "sudah menang". Server wins win over pending on
// ticket_id conflicts (server is source of truth once synced).
async function buildEngineFrom(snapshot, meta) {
  await init(); // idempotent
  const pend = await pendingForEvent(meta.eventId);
  const merged = { ...snapshot, wins: mergeWins(snapshot.wins || [], pend) };
  loadedSnapshot = snapshot;
  loadedMeta = meta;
  engine = new LookupEngine(JSON.stringify(merged));

  $("#loaded").innerHTML =
    `<b>${escapeHtml(engine.event_name)}</b> — ${engine.ticket_count} kartu` +
    (meta?.syncedAt ? `<br><span class="muted">disync: ${new Date(meta.syncedAt).toLocaleString()}</span>` : "");
  setStatus("siap • offline", "ok");
  await refreshPendingUi();
  $("#lookupInput").focus();
}

// Union by ticket_id; entries in `base` (server) take precedence.
function mergeWins(base, pending) {
  const seen = new Set(base.map((w) => w.ticket_id));
  const extra = pending.filter((w) => !seen.has(w.ticket_id)).map((w) => w.win);
  return base.concat(extra);
}

// ----- lookup ---------------------------------------------------------------

let lastOurs = null; // last MENANG ticket, so "Catat menang" knows the target

function doLookup(number) {
  const box = $("#lookupResult");
  $("#recordWrap").hidden = true;
  lastOurs = null;
  if (!engine) { box.textContent = "Belum ada data. Sync dulu saat online."; return; }
  let r;
  try {
    r = engine.lookup(number);
  } catch (e) {
    box.className = "result not";
    box.textContent = "Error: " + e;
    return;
  }
  if (r === "NotOurs") {
    box.className = "result not";
    box.innerHTML = `❌ BUKAN punya kita <span class="sub">${escapeHtml(number)}</span>`;
    return;
  }
  const o = r.Ours;
  box.className = "result ours";
  let html = `✅ MENANG — <b>${escapeHtml(o.holder_name)}</b>`;
  html += `<span class="sub">nomor ${escapeHtml(o.ticket.number_raw)}</span>`;
  if (o.already_won) {
    html += `<span class="won">⚠ sudah tercatat menang: ${escapeHtml(o.already_won.prize)}</span>`;
    box.innerHTML = html;
    return; // already recorded — no need to record again
  }
  box.innerHTML = html;
  // Offer to record a win against this ticket.
  lastOurs = o.ticket;
  $("#prizeInput").value = "";
  $("#recordWrap").hidden = false;
  $("#prizeInput").focus();
}

// ----- record a win offline -------------------------------------------------

async function recordWinOffline() {
  if (!lastOurs || !loadedSnapshot) return;
  const prize = $("#prizeInput").value.trim();
  if (!prize) { $("#prizeInput").focus(); return; }

  // Build a full Win object (same shape the server import expects). The id is
  // ignored by the server (INSERT assigns one); ticket_id/event_id come from the
  // lookup result. drawn_at is stamped now, RFC3339 like the server.
  const win = {
    id: 0,
    event_id: lastOurs.event_id,
    ticket_id: lastOurs.id,
    prize,
    claimed: false,
    drawn_at: new Date().toISOString(),
  };
  await idbPut(PENDING, {
    key: `${loadedMeta.eventId}:${lastOurs.id}`,
    eventId: loadedMeta.eventId,
    ticket_id: lastOurs.id,
    number_raw: lastOurs.number_raw,
    win,
  });

  // Re-fold into the engine so an immediate re-check shows "sudah menang".
  await buildEngineFrom(loadedSnapshot, loadedMeta);
  $("#recordWrap").hidden = true;
  $("#lookupResult").innerHTML +=
    `<span class="sub" style="color:var(--ok)">✔ dicatat offline: ${escapeHtml(prize)}</span>`;
  lastOurs = null;
}

// Show the pending-wins panel: count, list, and the ▲ push button.
async function refreshPendingUi() {
  if (!loadedMeta) return;
  const pend = await pendingForEvent(loadedMeta.eventId);
  const wrap = $("#pending");
  const btn = $("#pushBtn");
  if (!pend.length) {
    wrap.innerHTML = `<span class="muted">Belum ada menang dicatat di lapangan.</span>`;
    btn.hidden = true;
    return;
  }
  btn.hidden = false;
  btn.textContent = `⬆ Kirim ${pend.length} menang ke server`;
  const rows = pend
    .map(
      (p) =>
        `<div class="tally"><span><code>${escapeHtml(p.number_raw)}</code> — ${escapeHtml(p.win.prize)}</span>` +
        `<span class="muted">${new Date(p.win.drawn_at).toLocaleTimeString()}</span></div>`
    )
    .join("");
  wrap.innerHTML = rows;
}

// ----- ▼ sync from server ---------------------------------------------------

async function sync() {
  setStatus("sync…", "");
  try {
    const events = await fetchJson("/api/events");
    if (!events.length) { setStatus("server: tak ada event", "err"); return; }
    const ev = events.find((e) => e.active) || events[0];
    const snapshot = await fetchJson(`/api/events/${ev.id}/export`);
    const record = { eventId: ev.id, json: JSON.stringify(snapshot), syncedAt: Date.now(), name: ev.name };
    await idbPut(STORE, record);
    await buildEngineFrom(snapshot, record);
  } catch (e) {
    setStatus("sync gagal (offline?)", "err");
    console.error(e);
  }
}

// ----- ▲ push wins to server ------------------------------------------------

async function pushWins() {
  if (!loadedSnapshot || !loadedMeta) return;
  const pend = await pendingForEvent(loadedMeta.eventId);
  if (!pend.length) return;

  const btn = $("#pushBtn");
  btn.disabled = true;
  setStatus("kirim menang…", "");
  try {
    // Send a full snapshot with wins = server-known + pending. The server import
    // is idempotent (ON CONFLICT (ticket_id) DO NOTHING), so re-sends are safe.
    const snapshot = {
      ...loadedSnapshot,
      wins: mergeWins(loadedSnapshot.wins || [], pend),
    };
    const res = await fetch("/api/import", {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify(snapshot),
    });
    if (!res.ok) throw new Error(await res.text());

    // Committed on the server — clear the local queue and re-sync so the loaded
    // snapshot now carries these wins as server-known (already_won on re-check).
    await idbClear(PENDING);
    setStatus("terkirim ✓ • sync ulang…", "ok");
    await sync();
  } catch (e) {
    setStatus("kirim gagal (offline?)", "err");
    console.error(e);
  } finally {
    btn.disabled = false;
    await refreshPendingUi();
  }
}

async function fetchJson(path) {
  const res = await fetch(path);
  if (!res.ok) throw new Error(await res.text());
  return res.json();
}

// ----- boot -----------------------------------------------------------------

async function boot() {
  // Offline path: restore the most recent cached snapshot first.
  try {
    const cached = await idbGetLatestSnapshot();
    if (cached) {
      await buildEngineFrom(JSON.parse(cached.json), cached);
    } else {
      setStatus("belum ada data — sync saat online", "err");
    }
  } catch (e) {
    setStatus("gagal muat cache", "err");
    console.error(e);
  }

  $("#lookupForm").addEventListener("submit", (e) => {
    e.preventDefault();
    const n = $("#lookupInput").value.trim();
    if (n) doLookup(n);
    $("#lookupInput").select();
  });
  $("#recordForm").addEventListener("submit", (e) => {
    e.preventDefault();
    recordWinOffline();
  });
  $("#syncBtn").addEventListener("click", sync);
  $("#pushBtn").addEventListener("click", pushWins);

  if ("serviceWorker" in navigator) {
    navigator.serviceWorker.register("sw.js").catch((e) => console.warn("sw:", e));
  }
}

function escapeHtml(s) {
  return String(s).replace(/[&<>"']/g, (c) =>
    ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
}

boot();
