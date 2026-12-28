import { onLook, readOwn, recall } from "./look";

export const COMPILED_CSS_KEY = "rcord.customCss.compiled";
export const COMPILED_VERSION_KEY = "rcord.customCss.version";
export const COMPILED_VERSION = "3";
export const SAFE_MODE_KEY = "rcord.customCss.safe";
export const SAFE_MODE_PARAM = "safemode";
export const WALLPAPER_FLAG_KEY = "rcord.customCss.wallpaper";
export const SAFE_MODE_EVENT = "rcord:safe-mode";
export const PLUGINS_FLAG_KEY = "rcord.plugins.on";

let asked = false;

function onKey(event: KeyboardEvent): void {
  if (event.ctrlKey && event.shiftKey && !event.altKey && (event.key === "F12" || event.code === "F12")) {
    event.preventDefault();
    event.stopPropagation();
    void import("./safeMode").then((safe) => safe.enterSafeMode("shortcut"));
  }
}

function askedByUrl(): boolean {
  const url = new URL(window.location.href);
  if (url.searchParams.get(SAFE_MODE_PARAM) !== "1") {
    return false;
  }
  url.searchParams.delete(SAFE_MODE_PARAM);
  history.replaceState(history.state, "", url.toString());
  return recall(SAFE_MODE_KEY) !== "1";
}

function wearCss(): Promise<void> | null {
  if (asked || recall(SAFE_MODE_KEY) === "1") {
    return null;
  }
  if (readOwn(PLUGINS_FLAG_KEY) === "1") {
    void import("./plugins/runtime").then((plugins) => plugins.bootPlugins()).catch(() => undefined);
  }
  if (readOwn(WALLPAPER_FLAG_KEY) === "1") {
    void import("./themeStudio").then((studio) => studio.restoreWallpaper()).catch(() => undefined);
  }
  if (readOwn(COMPILED_CSS_KEY) === null) {
    return null;
  }
  return import("./safeMode").then((safe) => safe.wearStoredCss()).catch(() => undefined);
}

export function bootCustomCss(): Promise<void> | null {
  window.addEventListener("keydown", onKey, true);
  onLook(() => {
    document.documentElement.removeAttribute("data-rcord-wallpaper");
    document.documentElement.style.removeProperty("--rcord-wallpaper");
    void wearCss();
  }, true);
  asked = askedByUrl();
  if (asked) {
    void import("./mods/safeQuestion").then((question) => question.askSafeMode(() => window.location.reload(), () => (asked = false))).catch(() => undefined);
  } else if (recall(SAFE_MODE_KEY) === "1") {
    void import("./safeMode").then((safe) => safe.showSafeBanner(true)).catch(() => undefined);
  }
  return wearCss();
}
