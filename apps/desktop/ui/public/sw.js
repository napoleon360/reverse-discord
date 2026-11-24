const CACHE = "rcord-shell-v1";
const OFFLINE_PAGE = "offline.html";
const PRECACHE = [OFFLINE_PAGE, "offline.css", "favicon.svg", "icons/icon-192.png"];

self.addEventListener("install", (event) => {
  event.waitUntil(
    caches
      .open(CACHE)
      .then((cache) => cache.addAll(PRECACHE))
      .then(() => self.skipWaiting()),
  );
});

self.addEventListener("activate", (event) => {
  event.waitUntil(
    caches
      .keys()
      .then((keys) =>
        Promise.all(
          keys
            .filter((key) => key.startsWith("rcord-") && key !== CACHE)
            .map((key) => caches.delete(key)),
        ),
      )
      .then(() => self.clients.claim()),
  );
});

self.addEventListener("notificationclick", (event) => {
  const tag = event.notification.tag;
  const action = event.action;
  event.notification.close();
  event.waitUntil(
    self.clients.matchAll({ type: "window", includeUncontrolled: true }).then((windows) => {
      const target = windows.find((client) => "focus" in client);
      if (target === undefined) {
        return self.clients.openWindow("/");
      }
      target.postMessage({ type: "rcord-notification", tag, action });
      return target.focus();
    }),
  );
});

self.addEventListener("fetch", (event) => {
  const request = event.request;
  if (request.method !== "GET" || request.mode !== "navigate") {
    return;
  }
  event.respondWith(
    fetch(request).catch(async () => (await caches.match(OFFLINE_PAGE)) ?? Response.error()),
  );
});
