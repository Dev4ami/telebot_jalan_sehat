// Service worker: precache the field app shell + WASM so lookup works with no
// network. API calls (/api/*) are always network-only — they only matter while
// online (sync); offline lookup runs from IndexedDB via WASM, not the network.
//
// Bump CACHE when any precached asset changes so clients pick up the update.
const CACHE = "jalan-sehat-field-v2";

const SHELL = [
  "field.html",
  "app.css",
  "field.js",
  "manifest.webmanifest",
  "icon.svg",
  "pkg/jalan_sehat_wasm.js",
  "pkg/jalan_sehat_wasm_bg.wasm",
];

self.addEventListener("install", (e) => {
  e.waitUntil(
    caches.open(CACHE).then((c) => c.addAll(SHELL)).then(() => self.skipWaiting())
  );
});

self.addEventListener("activate", (e) => {
  e.waitUntil(
    caches
      .keys()
      .then((keys) => Promise.all(keys.filter((k) => k !== CACHE).map((k) => caches.delete(k))))
      .then(() => self.clients.claim())
  );
});

self.addEventListener("fetch", (e) => {
  const url = new URL(e.request.url);

  // Never cache the API. If offline, let it fail — the app falls back to the
  // cached snapshot in IndexedDB.
  if (url.pathname.startsWith("/api/")) return;

  // Cache-first for the shell; fall back to network for anything else.
  e.respondWith(
    caches.match(e.request, { ignoreSearch: true }).then((hit) => hit || fetch(e.request))
  );
});
