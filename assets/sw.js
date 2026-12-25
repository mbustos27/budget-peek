// Hosted copy only: keeps the page's own files on this device, so it opens without a connection.
// The network always comes first. The budget is not handled here: hosted.js keeps its encrypted copy.
"use strict";

const FILES = ["/", "/app.css", "/hosted.js", "/base.js", "/top.js", "/spend.js", "/app.js", "/manifest.webmanifest", "/icon-180.png"];
const WAIT_MS = 5000;

self.addEventListener("install", (e) => e.waitUntil(caches.open("budget-peek").then((c) => c.addAll(FILES)).then(() => self.skipWaiting())));
self.addEventListener("activate", (e) => e.waitUntil(self.clients.claim()));

self.addEventListener("fetch", (e) => {
  const { origin, pathname } = new URL(e.request.url);
  if (e.request.method !== "GET" || origin !== location.origin || !FILES.includes(pathname)) return;
  e.respondWith((async () => {
    const cache = await caches.open("budget-peek"), old = await cache.match(pathname);
    // A sign-in redirect passes through untouched: only a real answer replaces the kept file.
    const live = fetch(e.request).then(async (r) => {
      if (r.ok && r.type === "basic" && !r.redirected) await cache.put(pathname, r.clone());
      return r;
    });
    if (!old) return live;
    const slow = new Promise((done) => setTimeout(done, WAIT_MS, old));
    return Promise.race([live.catch(() => old), slow]);
  })());
});
