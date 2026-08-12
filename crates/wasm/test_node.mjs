// Verifies the compiled WASM gives the same lookup answers as the server.
// Loads the real .wasm bytes (as the PWA would), builds a LookupEngine from
// the server-exported snapshot, and cross-checks several numbers over HTTP.
import { readFile } from "node:fs/promises";
import init, { LookupEngine, normalize_number } from "../server/static/pkg/jalan_sehat_wasm.js";

const B = "http://127.0.0.1:8099";
const wasmBytes = await readFile(new URL("../server/static/pkg/jalan_sehat_wasm_bg.wasm", import.meta.url));
await init({ module_or_path: wasmBytes });

const snapshotJson = await readFile(process.env.SNAP_PATH, "utf8");
const engine = new LookupEngine(snapshotJson);
console.log(`engine: "${engine.event_name}" ${engine.ticket_count} tickets`);
console.log("normalize('0473') =", normalize_number("0473"));

const cases = ["473", "0473", "001", "060", "061", "120", "999", "121"];
let pass = 0, fail = 0;

for (const num of cases) {
  const local = engine.lookup(num);
  const res = await fetch(`${B}/api/events/1/lookup`, {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ number: num }),
  });
  const server = await res.json();

  // Normalize: serde_wasm_bindgen drops `already_won: null` (None -> undefined),
  // the server emits explicit null. Both are falsy in JS, so canonicalize
  // before comparing to check *logic* parity, not serialization quirks.
  const canon = (r) => {
    if (r === "NotOurs" || r?.NotOurs !== undefined) return "NotOurs";
    const o = r.Ours;
    return JSON.stringify({
      id: o.ticket.id,
      holder: o.holder_name,
      won: o.already_won ? o.already_won.prize : null,
    });
  };
  const localStr = canon(local);
  const serverStr = canon(server);
  const ok = localStr === serverStr;
  if (ok) pass++; else fail++;
  const verdict = ok ? "OK " : "MISMATCH";
  const summary = local === "NotOurs" ? "NotOurs" : `Ours(${local.Ours.holder_name}${local.Ours.already_won ? ", won" : ""})`;
  console.log(`  ${verdict} ${num.padEnd(5)} -> ${summary}`);
  if (!ok) {
    console.log("    local :", localStr);
    console.log("    server:", serverStr);
  }
}
console.log(`\n${pass} match, ${fail} mismatch`);
process.exit(fail ? 1 : 0);
