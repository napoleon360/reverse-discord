const CACHE = "rcord-shell-v2";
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

self.addEventListener("push", (event) => {
  let payload = {};
  try {
    payload = event.data ? event.data.json() : {};
  } catch {
    payload = {};
  }
  const title = typeof payload.title === "string" && payload.title !== "" ? payload.title : "rcord";
  const url = typeof payload.url === "string" && payload.url.startsWith("/") ? payload.url : "/";
  event.waitUntil(
    self.registration.showNotification(title, {
      body: typeof payload.body === "string" ? payload.body : "",
      tag: typeof payload.tag === "string" ? payload.tag : undefined,
      renotify: payload.vip === true,
      silent: payload.silent === true,
      icon: "icons/icon-192.png",
      badge: "icons/icon-192.png",
      data: { url },
    }),
  );
});

function openPushed(url) {
  const target = new URL(url.replace(/^\/+/, ""), self.registration.scope).href;
  return self.clients.matchAll({ type: "window", includeUncontrolled: true }).then((windows) => {
    const open = windows.find((client) => "focus" in client && "navigate" in client);
    if (open === undefined) {
      return self.clients.openWindow(target);
    }
    return open
      .focus()
      .then((focused) => (focused ?? open).navigate(target))
      .catch(() => self.clients.openWindow(target));
  });
}

self.addEventListener("notificationclick", (event) => {
  const tag = event.notification.tag;
  const action = event.action;
  const pushed = event.notification.data && event.notification.data.url;
  event.notification.close();
  if (typeof pushed === "string") {
    event.waitUntil(openPushed(pushed));
    return;
  }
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
