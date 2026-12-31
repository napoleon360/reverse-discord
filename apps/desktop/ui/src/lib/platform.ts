export const DESKTOP: boolean = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export type DesktopSystem = "windows" | "macos" | "linux";

export function systemOf(userAgent: string): DesktopSystem {
  if (/Macintosh|Mac OS X/i.test(userAgent)) {
    return "macos";
  }
  return /Linux|X11/i.test(userAgent) ? "linux" : "windows";
}

export const SYSTEM_LABELS: Readonly<Record<DesktopSystem, string>> = {
  windows: "Windows (WebView2)",
  macos: "macOS (WebKit)",
  linux: "Linux (WebKitGTK)",
};

export const SYSTEM: DesktopSystem = systemOf(typeof navigator === "undefined" ? "" : (navigator.userAgent ?? ""));

