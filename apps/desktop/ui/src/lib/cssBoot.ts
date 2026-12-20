export const COMPILED_CSS_KEY = "rcord.customCss.compiled";
export const COMPILED_VERSION_KEY = "rcord.customCss.version";
export const COMPILED_VERSION = "2";
export const SAFE_MODE_KEY = "rcord.customCss.safe";
export const SAFE_MODE_PARAM = "safemode";
export const WALLPAPER_FLAG_KEY = "rcord.customCss.wallpaper";
export const SAFE_MODE_EVENT = "rcord:safe-mode";
export const PLUGINS_FLAG_KEY = "rcord.plugins.on";

function read(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

function onKey(event: KeyboardEvent): void {
  if (event.ctrlKey && event.shiftKey && !event.altKey && (event.key === "F12" || event.code === "F12")) {
    event.preventDefault();
    event.stopPropagation();
    void import("./safeMode").then((safe) => safe.enterSafeMode("shortcut"));
  }
}

function safeModeFromUrl(): void {
  const url = new URL(window.location.href);
  if (url.searchParams.get(SAFE_MODE_PARAM) !== "1") {
    return;
  }
  try {
    localStorage.setItem(SAFE_MODE_KEY, "1");
  } catch {
    return;
  }
  url.searchParams.delete(SAFE_MODE_PARAM);
  history.replaceState(history.state, "", url.toString());
}

export function bootCustomCss(): Promise<void> | null {
  window.addEventListener("keydown", onKey, true);
  safeModeFromUrl();
  if (read(SAFE_MODE_KEY) === "1") {
    void import("./safeMode").then((safe) => safe.showSafeBanner(true)).catch(() => undefined);
    return null;
  }
  if (read(PLUGINS_FLAG_KEY) === "1") {
    void import("./plugins/runtime").then((plugins) => plugins.bootPlugins()).catch(() => undefined);
  }
  if (read(WALLPAPER_FLAG_KEY) === "1") {
    void import("./themeStudio").then((studio) => studio.restoreWallpaper()).catch(() => undefined);
  }
  const compiled = read(COMPILED_CSS_KEY);
  if (compiled === null) {
    return null;
  }
  if (read(COMPILED_VERSION_KEY) !== COMPILED_VERSION) {
    return import("./themeStudio")
      .then((studio) => studio.loadStudio())
      .catch(() => undefined);
  }
  return import("./safeMode")
    .then((safe) => {
      safe.applyCompiledCss(compiled);
    })
    .catch(() => undefined);
}
