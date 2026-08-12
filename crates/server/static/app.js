// Dashboard logic. Talks to the /api JSON endpoints. Deliberately dependency-
// free vanilla JS so it can later be wrapped as an offline PWA without a build.

const $ = (sel) => document.querySelector(sel);
const api = async (method, path, body) => {
  const res = await fetch(path, {
    method,
    headers: body ? { "content-type": "application/json" } : undefined,
    body: body ? JSON.stringify(body) : undefined,
  });
  const data = await res.json().catch(() => ({}));
  if (!res.ok) throw new Error(data.error || res.statusText);
  return data;
};

let currentEvent = null; // {id, name, ...}

// ----- events & holders -----------------------------------------------------

async function loadEvents() {
  const events = await api("GET", "/api/events");
  const sel = $("#eventSelect");
  sel.innerHTML = "";
  for (const e of events) {
    const o = document.createElement("option");
    o.value = e.id;
    o.textContent = `${e.name} (${e.date})`;
    sel.appendChild(o);
  }
  if (events.length) {
    currentEvent = events.find((e) => e.active) || events[0];
    sel.value = currentEvent.id;
    await onEventChange();
  } else {
    currentEvent = null;
  }
}

async function onEventChange() {
  const id = Number($("#eventSelect").value);
  currentEvent = { id };
  $("#exportBtn").href = `/api/events/${id}/export`;
  await Promise.all([loadHolders(), loadRecap(), loadWins()]);
  $("#lookupInput").focus();
}

async function loadHolders() {
  const holders = await api("GET", "/api/holders");
  const sel = $("#holderSelect");
  sel.innerHTML = "";
  for (const h of holders) {
    const o = document.createElement("option");
    o.value = h.id;
    o.textContent = h.name;
    sel.appendChild(o);
  }
}

// ----- lookup (hot path) ----------------------------------------------------

async function doLookup(number) {
  const box = $("#lookupResult");
  if (!currentEvent) { box.textContent = "Pilih/buat event dulu."; return; }
  try {
    const r = await api("POST", `/api/events/${currentEvent.id}/lookup`, { number });
    if (r === "NotOurs" || r.NotOurs !== undefined) {
      box.className = "result not";
      box.innerHTML = `❌ BUKAN punya kita <span class="sub">${escapeHtml(number)}</span>`;
      return;
    }
    // Ours { ticket, holder_name, already_won }
    const o = r.Ours;
    box.className = "result ours";
    let html = `✅ MENANG — <b>${escapeHtml(o.holder_name)}</b>`;
    html += `<span class="sub">nomor ${escapeHtml(o.ticket.number_raw)}</span>`;
    if (o.already_won) {
      html += `<span class="won">⚠ sudah tercatat menang: ${escapeHtml(o.already_won.prize)}</span>`;
    } else {
      openWinDialog(o.ticket.number_raw, o.holder_name);
    }
    box.innerHTML = html;
  } catch (e) {
    box.className = "result not";
    box.textContent = "Error: " + e.message;
  }
}

// ----- record win dialog ----------------------------------------------------

function openWinDialog(number, holder) {
  $("#winNumber").textContent = number;
  $("#winHolder").textContent = holder;
  $("#winPrize").value = "";
  const dlg = $("#winDialog");
  dlg.returnValue = "";
  dlg.showModal();
  $("#winPrize").focus();
  dlg.addEventListener("close", async function handler() {
    dlg.removeEventListener("close", handler);
    if (dlg.returnValue !== "save") return;
    const prize = $("#winPrize").value.trim();
    if (!prize) return;
    try {
      await api("POST", `/api/events/${currentEvent.id}/wins`, { number, prize });
      await Promise.all([loadWins(), loadRecap()]);
    } catch (e) {
      alert("Gagal simpan menang: " + e.message);
    }
  });
}

// ----- recap & wins ---------------------------------------------------------

async function loadRecap() {
  if (!currentEvent) return;
  const r = await api("GET", `/api/events/${currentEvent.id}/recap`);
  let html = `<div class="tally"><span>Total kartu</span><span class="big">${r.total_tickets}</span></div>`;
  html += `<div class="tally"><span>Total menang</span><span class="big">${r.total_wins}</span></div>`;
  html += `<div class="tally"><span>Belum diambil</span><span class="big">${r.unclaimed_wins}</span></div>`;
  for (const t of r.per_holder) {
    html += `<div class="tally"><span>${escapeHtml(t.holder_name)}</span><span>${t.win_count} menang / ${t.ticket_count} kartu</span></div>`;
  }
  $("#recap").innerHTML = html;
}

async function loadWins() {
  if (!currentEvent) return;
  const [wins, tickets, holders] = await Promise.all([
    api("GET", `/api/events/${currentEvent.id}/wins`),
    api("GET", `/api/events/${currentEvent.id}/tickets`),
    api("GET", "/api/holders"),
  ]);
  const tById = Object.fromEntries(tickets.map((t) => [t.id, t]));
  const hById = Object.fromEntries(holders.map((h) => [h.id, h.name]));
  const tbody = $("#winsTable tbody");
  tbody.innerHTML = "";
  for (const w of wins) {
    const t = tById[w.ticket_id];
    const holder = t ? hById[t.holder_id] : "?";
    const tr = document.createElement("tr");
    tr.innerHTML =
      `<td>${escapeHtml(t ? t.number_raw : "?")}</td>` +
      `<td>${escapeHtml(w.prize)}</td>` +
      `<td>${escapeHtml(holder || "?")}</td>` +
      `<td><input type="checkbox" ${w.claimed ? "checked" : ""} data-win="${w.id}"></td>`;
    tbody.appendChild(tr);
  }
  $("#winsEmpty").style.display = wins.length ? "none" : "block";
  tbody.querySelectorAll("input[type=checkbox]").forEach((cb) => {
    cb.addEventListener("change", async () => {
      try {
        await api("PUT", `/api/wins/${cb.dataset.win}/claimed`, { claimed: cb.checked });
        await loadRecap();
      } catch (e) { alert(e.message); cb.checked = !cb.checked; }
    });
  });
}

// ----- forms ----------------------------------------------------------------

function wire() {
  $("#eventSelect").addEventListener("change", onEventChange);

  $("#lookupForm").addEventListener("submit", (e) => {
    e.preventDefault();
    const n = $("#lookupInput").value.trim();
    if (n) doLookup(n);
    $("#lookupInput").select();
  });

  $("#newEventBtn").addEventListener("click", async () => {
    const name = prompt("Nama event:", "Jalan Sehat Agustus 2026");
    if (!name) return;
    const date = prompt("Tanggal (YYYY-MM-DD):", "2026-08-17") || "";
    await api("POST", "/api/events", { name, date, active: true });
    await loadEvents();
  });

  $("#newHolderBtn").addEventListener("click", async () => {
    const name = prompt("Nama pemegang:", "");
    if (!name) return;
    await api("POST", "/api/holders", { name });
    await loadHolders();
  });

  $("#ticketForm").addEventListener("submit", async (e) => {
    e.preventDefault();
    const msg = $("#ticketMsg");
    if (!currentEvent) { msg.textContent = "Pilih event dulu."; return; }
    const holder_id = Number($("#holderSelect").value);
    const numbers = $("#numbersInput").value;
    if (!holder_id) { msg.className = "msg err"; msg.textContent = "Buat/pilih pemegang dulu."; return; }
    try {
      const r = await api("POST", `/api/events/${currentEvent.id}/tickets`, { holder_id, numbers });
      msg.className = "msg ok";
      msg.textContent = `✅ ${r.added} kartu ditambahkan.`;
      $("#numbersInput").value = "";
      await loadRecap();
    } catch (e) {
      msg.className = "msg err";
      msg.textContent = "Gagal: " + e.message;
    }
  });

  $("#refreshRecap").addEventListener("click", () => { loadRecap(); loadWins(); });
}

function escapeHtml(s) {
  return String(s).replace(/[&<>"']/g, (c) =>
    ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
}

wire();
loadEvents().catch((e) => { $("#lookupResult").textContent = "Gagal muat: " + e.message; });
