const WORKER_PATH = "/sw.js";
const CHUNK_FAILURE = /Failed to fetch dynamically imported module|Importing a module script failed|error loading dynamically imported module|Unable to preload CSS/i;

export function isChunkFailure(reason: unknown): boolean {
  const message = reason instanceof Error ? reason.message : typeof reason === "string" ? reason : "";
  return CHUNK_FAILURE.test(message);
}

export function quietChunkFailures(onFailure: () => void): void {
  window.addEventListener("vite:preloadError", onFailure);
  window.addEventListener("unhandledrejection", (event) => {
    if (isChunkFailure(event.reason)) {
      event.preventDefault();
      onFailure();
    }
  });
}

export function removeServiceWorkers(): void {
  if (!("serviceWorker" in navigator)) {
    return;
  }
  void navigator.serviceWorker
    .getRegistrations()
    .then((registrations) => Promise.all(registrations.map((registration) => registration.unregister())))
    .catch(() => undefined);
}

export function registerServiceWorker(): void {
  if (!("serviceWorker" in navigator) || !window.isSecureContext) {
    return;
  }
  const register = (): void => {
    const worker = new URL(WORKER_PATH, window.location.origin);
    void navigator.serviceWorker.register(worker, { scope: "/" }).catch(() => undefined);
  };
  if (document.readyState === "complete") {
    register();
  } else {
    window.addEventListener("load", register, { once: true });
  }
}
