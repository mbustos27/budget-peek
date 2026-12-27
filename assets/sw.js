// Hosted copy only: keeps the page's own files on this device, so it opens without a connection.
// The network always comes first. The budget is not handled here: hosted.js keeps its encrypted copy.
"use strict";

const FILES = ["/", "/app.css", "/hosted.js", "/base.js", "/top.js", "/spend.js", "/list.js", "/trip.js", "/app.js", "/manifest.webmanifest", "/icon-180.png"];
const WAIT_MS = 3000;
// Once one file was too slow, the rest of that page comes from here at once, so all of it is from one day.
let slowUntil = 0;

self.addEventListener("install", (e) => e.waitUntil(caches.open("budget-peek").then((c) => c.addAll(FILES)).then(() => self.skipWaiting())));
self.addEventListener("activate", (e) => e.waitUntil(self.clients.claim()));

// An alert brings its own words, encrypted for this device. One without any gets these.
const WORDS = "A bill is due by tomorrow, the bills before the next paycheck are more than what is in the account, or a subscription went up. Open to see which.";
self.addEventListener("push", (e) => {
  let v = null;
  try { v = e.data && e.data.json(); } catch (_) { /* Not ours: the fixed words. */ }
  const own = v && typeof v.title === "string" && typeof v.body === "string";
  const { title, body, tag } = own ? v : { title: "Budget", body: WORDS, tag: "budget" };
  e.waitUntil(self.registration.showNotification(title, { body, tag: String(tag), renotify: true, icon: "/icon-180.png" }));
});
self.addEventListener("notificationclick", (e) => {
  e.notification.close();
  e.waitUntil(self.clients.matchAll({ type: "window" }).then((w) => (w.length ? w[0].focus() : self.clients.openWindow("/"))));
});

self.addEventListener("fetch", (e) => {
  const { origin, pathname } = new URL(e.request.url);
  if (e.request.method !== "GET" || origin !== location.origin || !FILES.includes(pathname)) return;
  e.respondWith((async () => {
    const cache = await caches.open("budget-peek"), old = await cache.match(pathname);
    // A sign-in redirect passes through untouched: only a real answer replaces the kept file.
    const live = fetch(e.request).then(async (r) => {
      if (r.ok && r.type === "basic" && !r.redirected) await cache.put(pathname, r.clone());
      return old && r.status >= 500 ? old : r;
    });
    if (!old) return live;
    let timer;
    const slow = new Promise((done) => { timer = setTimeout(() => { slowUntil = Date.now() + 10000; done(old); }, Date.now() < slowUntil ? 0 : WAIT_MS); });
    return Promise.race([live.catch(() => old).finally(() => clearTimeout(timer)), slow]);
  })());
});
