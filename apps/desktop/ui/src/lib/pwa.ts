const WORKER_PATH = "sw.js";

export function registerServiceWorker(): void {
  if (!("serviceWorker" in navigator) || !window.isSecureContext) {
    return;
  }
  const register = (): void => {
    const worker = new URL(WORKER_PATH, document.baseURI);
    void navigator.serviceWorker
      .register(worker, { scope: new URL("./", worker).pathname })
      .catch(() => undefined);
  };
  if (document.readyState === "complete") {
    register();
  } else {
    window.addEventListener("load", register, { once: true });
  }
}
