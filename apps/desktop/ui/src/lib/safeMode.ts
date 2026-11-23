export const COMPILED_CSS_KEY = "rcord.customCss.compiled";
export const SAFE_MODE_KEY = "rcord.customCss.safe";
export const WALLPAPER_FLAG_KEY = "rcord.customCss.wallpaper";
export const SAFE_MODE_EVENT = "rcord:safe-mode";
export const GUARD_TAG = "rcord-safe-guard";

const NOTICE_MS = 9000;
const ROOT_GUARD: ReadonlyArray<[string, string]> = [
  ["display", "block"],
  ["visibility", "visible"],
  ["opacity", "1"],
  ["filter", "none"],
  ["transform", "none"],
  ["scale", "none"],
  ["translate", "none"],
  ["rotate", "none"],
  ["zoom", "1"],
  ["content-visibility", "visible"],
  ["clip-path", "none"],
  ["mask", "none"],
];
const HOST_STYLE: ReadonlyArray<[string, string]> = [
  ["all", "initial"],
  ["position", "fixed"],
  ["inset", "auto auto 6px 6px"],
  ["z-index", "2147483647"],
  ["display", "block"],
  ["visibility", "visible"],
  ["opacity", "1"],
  ["width", "auto"],
  ["height", "auto"],
  ["margin", "0"],
  ["padding", "0"],
  ["border", "0"],
  ["background", "transparent"],
  ["overflow", "visible"],
  ["pointer-events", "auto"],
  ["transform", "none"],
  ["scale", "none"],
  ["translate", "none"],
  ["rotate", "none"],
  ["filter", "none"],
  ["clip-path", "none"],
  ["mask", "none"],
  ["zoom", "1"],
  ["content-visibility", "visible"],
  ["transition", "none"],
  ["animation", "none"],
  ["contain", "none"],
];
const GUARD_CSS = `:host{all:initial}
.wrap{display:flex;flex-direction:column;align-items:flex-start;gap:6px;font:600 12px/1.3 "Segoe UI",system-ui,sans-serif;color:#f3f4f6}
button{all:initial;box-sizing:border-box;display:inline-flex;align-items:center;gap:6px;min-width:24px;height:24px;padding:0 5px;border:1px solid rgba(255,255,255,.35);border-radius:999px;background:#111318;color:#f3f4f6;font:600 12px/1.3 "Segoe UI",system-ui,sans-serif;cursor:pointer;opacity:.45;box-shadow:0 4px 14px rgba(0,0,0,.45)}
button:hover,button:focus-visible{opacity:1;padding:0 10px 0 5px;outline:2px solid #f59e0b;outline-offset:2px}
svg{width:14px;height:14px;flex:none}
.label{display:none}
button:hover .label,button:focus-visible .label{display:inline}
.notice{max-width:320px;padding:8px 12px;border:1px solid #f59e0b;border-radius:10px;background:#111318;color:#f3f4f6;box-shadow:0 6px 18px rgba(0,0,0,.5)}
.notice[hidden]{display:none}`;

let sheet: CSSStyleSheet | null = null;
let guard: HTMLElement | null = null;
let guardButton: HTMLButtonElement | null = null;
let guardNotice: HTMLParagraphElement | null = null;
let noticeTimer: ReturnType<typeof setTimeout> | null = null;
let listening = false;

function read(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

function write(key: string, value: string | null): void {
  try {
    if (value === null) {
      localStorage.removeItem(key);
    } else {
      localStorage.setItem(key, value);
    }
  } catch {
    return;
  }
}

export function safeModeOn(): boolean {
  return read(SAFE_MODE_KEY) === "1";
}

function localUrl(raw: string, font: boolean): boolean {
  const value = raw.trim().replace(/^["']|["']$/g, "").replace(/[\t\n\r]/g, "").toLowerCase();
  if (value.startsWith("#") || /^data:image\/(png|jpeg|gif|webp|avif|svg\+xml)[;,]/.test(value)) {
    return true;
  }
  return font && /^data:(font\/|application\/(x-)?font-)/.test(value);
}

function rulesOf(list: CSSRuleList): CSSRule[] {
  const all: CSSRule[] = [];
  for (const rule of Array.from(list)) {
    all.push(rule);
    if ("cssRules" in rule && (rule as CSSGroupingRule).cssRules !== undefined) {
      all.push(...rulesOf((rule as CSSGroupingRule).cssRules));
    }
  }
  return all;
}

export function verifySheet(candidate: CSSStyleSheet): boolean {
  for (const rule of rulesOf(candidate.cssRules)) {
    if (rule instanceof CSSImportRule || rule.cssText.trimStart().toLowerCase().startsWith("@import")) {
      return false;
    }
    const font = rule instanceof CSSFontFaceRule;
    const text = rule.cssText;
    for (const match of text.matchAll(/url\(\s*("[^"]*"|'[^']*'|[^)]*)\)/gi)) {
      if (!localUrl(match[1], font)) {
        return false;
      }
    }
    for (const match of text.matchAll(/image-set\(([^)]*)\)/gi)) {
      for (const quoted of match[1].matchAll(/"([^"]*)"|'([^']*)'/g)) {
        if (!localUrl(quoted[1] ?? quoted[2] ?? "", false)) {
          return false;
        }
      }
    }
    if (/expression\s*\(|javascript:|vbscript:|-moz-binding|(^|[;{\s])(-ms-)?behavior\s*:/i.test(text)) {
      return false;
    }
  }
  return true;
}

function guardRoot(on: boolean): void {
  const root = document.documentElement;
  for (const [property, value] of ROOT_GUARD) {
    if (on) {
      root.style.setProperty(property, value, "important");
    } else {
      root.style.removeProperty(property);
    }
  }
}

function detach(): void {
  if (sheet !== null) {
    document.adoptedStyleSheets = document.adoptedStyleSheets.filter((entry) => entry !== sheet);
    sheet = null;
  }
}

export function applyCompiledCss(css: string): boolean {
  detach();
  if (css.trim() === "" || safeModeOn()) {
    guardRoot(false);
    syncGuard();
    return css.trim() === "";
  }
  const next = new CSSStyleSheet();
  try {
    next.replaceSync(css);
  } catch {
    syncGuard();
    return false;
  }
  if (!verifySheet(next)) {
    syncGuard();
    return false;
  }
  sheet = next;
  document.adoptedStyleSheets = [...document.adoptedStyleSheets, next];
  guardRoot(true);
  syncGuard();
  return true;
}

export function customCssApplied(): boolean {
  return sheet !== null || document.documentElement.hasAttribute("data-rcord-wallpaper");
}

function pinHost(host: HTMLElement): void {
  for (const [property, value] of HOST_STYLE) {
    host.style.setProperty(property, value, "important");
  }
}

function mountGuard(): void {
  if (guard !== null) {
    return;
  }
  const host = document.createElement(GUARD_TAG);
  host.setAttribute("data-testid", "safe-mode-guard");
  pinHost(host);
  const shadow = host.attachShadow({ mode: "closed" });
  const styles = new CSSStyleSheet();
  styles.replaceSync(GUARD_CSS);
  shadow.adoptedStyleSheets = [styles];
  const wrap = document.createElement("div");
  wrap.className = "wrap";
  const notice = document.createElement("p");
  notice.className = "notice";
  notice.setAttribute("role", "status");
  notice.hidden = true;
  const button = document.createElement("button");
  button.type = "button";
  const mark = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  mark.setAttribute("viewBox", "0 0 24 24");
  mark.setAttribute("fill", "none");
  mark.setAttribute("stroke", "currentColor");
  mark.setAttribute("stroke-width", "2");
  mark.setAttribute("aria-hidden", "true");
  const outline = document.createElementNS("http://www.w3.org/2000/svg", "path");
  outline.setAttribute("d", "M12 3l7.5 2.8v5.7c0 4.4-3 8-7.5 9.5-4.5-1.5-7.5-5.1-7.5-9.5V5.8z");
  mark.append(outline);
  const label = document.createElement("span");
  label.className = "label";
  label.textContent = "Mode sans échec";
  button.append(mark, label);
  button.setAttribute("aria-label", "Mode sans échec : désactiver tout le CSS personnalisé (Ctrl+Maj+F12)");
  button.title = "Désactiver tout le CSS personnalisé (Ctrl+Maj+F12)";
  button.setAttribute("aria-keyshortcuts", "Control+Shift+F12");
  button.addEventListener("click", () => enterSafeMode("button"));
  wrap.append(notice, button);
  shadow.append(wrap);
  document.documentElement.append(host);
  if (typeof host.showPopover === "function") {
    host.setAttribute("popover", "manual");
    host.showPopover();
  }
  guard = host;
  guardButton = button;
  guardNotice = notice;
}

function unmountGuard(): void {
  guard?.remove();
  guard = null;
  guardButton = null;
  guardNotice = null;
}

function syncGuard(): void {
  const wanted = customCssApplied() && !safeModeOn();
  if (wanted) {
    mountGuard();
    if (guardButton !== null) {
      guardButton.hidden = false;
    }
  } else if (guard !== null && (guardNotice === null || guardNotice.hidden)) {
    unmountGuard();
  } else if (guardButton !== null) {
    guardButton.hidden = true;
  }
}

function showNotice(text: string): void {
  mountGuard();
  if (guardNotice === null || guardButton === null) {
    return;
  }
  guardNotice.textContent = text;
  guardNotice.hidden = false;
  guardButton.hidden = true;
  if (noticeTimer !== null) {
    clearTimeout(noticeTimer);
  }
  noticeTimer = setTimeout(() => {
    noticeTimer = null;
    if (guardNotice !== null) {
      guardNotice.hidden = true;
    }
    syncGuard();
  }, NOTICE_MS);
}

export function clearWallpaperStyle(): void {
  const root = document.documentElement;
  root.removeAttribute("data-rcord-wallpaper");
  root.style.removeProperty("--rcord-wallpaper");
}

export function enterSafeMode(source: "shortcut" | "button" | "settings"): void {
  write(SAFE_MODE_KEY, "1");
  detach();
  clearWallpaperStyle();
  guardRoot(false);
  showNotice("Mode sans échec : tout le CSS personnalisé est désactivé. Réactivez-le dans Paramètres → Personnalisation CSS.");
  window.dispatchEvent(new CustomEvent(SAFE_MODE_EVENT, { detail: { on: true, source } }));
}

export function leaveSafeMode(): void {
  write(SAFE_MODE_KEY, null);
  window.dispatchEvent(new CustomEvent(SAFE_MODE_EVENT, { detail: { on: false, source: "settings" } }));
}

export function storeCompiledCss(css: string, wallpaper: boolean): void {
  write(COMPILED_CSS_KEY, css === "" ? null : css);
  write(WALLPAPER_FLAG_KEY, wallpaper ? "1" : null);
}

export function refreshGuard(): void {
  syncGuard();
}

function onKey(event: KeyboardEvent): void {
  if (event.ctrlKey && event.shiftKey && !event.altKey && (event.key === "F12" || event.code === "F12")) {
    event.preventDefault();
    event.stopPropagation();
    enterSafeMode("shortcut");
  }
}

export function bootCustomCss(): void {
  if (!listening) {
    listening = true;
    window.addEventListener("keydown", onKey, true);
  }
  if (safeModeOn()) {
    return;
  }
  const compiled = read(COMPILED_CSS_KEY);
  if (compiled !== null) {
    applyCompiledCss(compiled);
  }
  if (read(WALLPAPER_FLAG_KEY) === "1") {
    void import("./themeStudio").then((studio) => studio.restoreWallpaper()).catch(() => undefined);
  }
}
