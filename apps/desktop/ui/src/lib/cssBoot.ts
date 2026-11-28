export const COMPILED_CSS_KEY = "rcord.customCss.compiled";
export const SAFE_MODE_KEY = "rcord.customCss.safe";
export const WALLPAPER_FLAG_KEY = "rcord.customCss.wallpaper";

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

export function bootCustomCss(): Promise<void> | null {
  window.addEventListener("keydown", onKey, true);
  if (read(SAFE_MODE_KEY) === "1") {
    return null;
  }
  if (read(WALLPAPER_FLAG_KEY) === "1") {
    void import("./themeStudio").then((studio) => studio.restoreWallpaper()).catch(() => undefined);
  }
  const compiled = read(COMPILED_CSS_KEY);
  if (compiled === null) {
    return null;
  }
  return import("./safeMode")
    .then((safe) => {
      safe.applyCompiledCss(compiled);
    })
    .catch(() => undefined);
}
