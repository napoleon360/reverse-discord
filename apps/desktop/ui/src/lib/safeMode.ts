import {
  COMPILED_CSS_KEY,
  COMPILED_VERSION,
  COMPILED_VERSION_KEY,
  PLUGINS_FLAG_KEY,
  SAFE_MODE_EVENT,
  SAFE_MODE_KEY,
  SAFE_MODE_PARAM,
  WALLPAPER_FLAG_KEY,
} from "./cssBoot";
import { refreshAccent } from "./appearance";
import { lookOwner, onLook, readOwn, recall, remember, writeOwn } from "./look";
import { watchMods } from "./mods/guardWatch";
import { blockKey, marketRegistry } from "./mods/marketRegistry";
import type { MarketRegistry } from "./mods/marketRegistry";
import { ZONE_ANCESTOR, pinHost } from "./pinnedHost";
import { COMPOSE_SELECTOR, SCREEN_SELECTOR, SCREEN_ZONE, SHOWN_ZONE, TRIAL_SELECTOR, sensitiveScreenShown } from "./protectedScreen";

export { COMPILED_CSS_KEY, COMPILED_VERSION_KEY, SAFE_MODE_EVENT, SAFE_MODE_KEY, SHOWN_ZONE, WALLPAPER_FLAG_KEY, ZONE_ANCESTOR, sensitiveScreenShown };
export const GUARD_TAG = "rcord-safe-guard";
export const RESERVED_Z_INDEX = 2_000_000_000;
export const THEME_MODS_KEY = "rcord.customCss.mods";
export const NO_THEME_MOD = "0";

const LOGIN_SELECTOR = '[data-rcord-protected="login"]';
const SECRET_SELECTOR = '[data-rcord-protected="secret"]';
const PROTECTED_TEXT = /rcord-protected|rcord-safe-guard/i;
export const ZONE_FENCE = `:where(:not([data-rcord-protected], [data-rcord-protected] *, [${ZONE_ANCESTOR}]):not([hidden], [hidden] *))`;
export const COMPOSE_HOST = "data-rcord-protected-host";
export const FREE_CSS_MARK = "data-rcord-protected-worn";
export const HOST_FENCE = `:where(:not([${COMPOSE_HOST}]))`;
export const THEME_KEYFRAMES_PREFIX = "rcord-theme-";
export const APP_FONT_FAMILIES: ReadonlySet<string> = new Set([
  "-apple-system",
  "arial",
  "arial narrow",
  "bahnschrift semicondensed",
  "book antiqua",
  "cascadia code",
  "cascadia mono",
  "consolas",
  "cursive",
  "emoji",
  "fangsong",
  "fantasy",
  "georgia",
  "helvetica neue",
  "inter",
  "iowan old style",
  "jetbrains mono",
  "liberation mono",
  "math",
  "monospace",
  "nunito",
  "palatino",
  "palatino linotype",
  "roboto",
  "roboto condensed",
  "sans-serif",
  "segoe ui",
  "segoe ui variable display",
  "segoe ui variable text",
  "serif",
  "sf pro rounded",
  "sfmono-regular",
  "system-ui",
  "times new roman",
  "ui-monospace",
  "ui-rounded",
  "ui-sans-serif",
  "ui-serif",
  "varela round",
]);
const HOST_DENIED =
  /^(-webkit-)?(position|inset|top|right|bottom|left|z-index|float|display|visibility|opacity|filter|transform|translate|rotate|scale|perspective|offset|clip|mask|zoom|content|contain|mix-blend|pointer-events|interactivity|user-select|animation|order$|will-change|direction$|writing-mode|unicode-bidi|text-orientation)/;
const NEAR_PX = 24;
const NEAR_REM = 1.5;
const LEGACY_PSEUDO = /^:(?:before|after|first-line|first-letter)(?![\w-])/i;

const NOTICE_MS = 9000;
const PAUSE_TEXT = "Thème et CSS personnalisé en pause : cet écran protégé garde l'apparence de rcord. Ils reviennent quand vous le quittez.";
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
  ["interactivity", "auto"],
];
const GUARD_CSS = `:host{all:initial}
.wrap{display:flex;flex-direction:column;align-items:flex-start;gap:6px;font:600 12px/1.3 "Segoe UI",system-ui,sans-serif;color:#f3f4f6}
button{all:initial;box-sizing:border-box;display:inline-flex;align-items:center;gap:6px;min-width:24px;height:24px;padding:0 5px;border:1px solid rgba(255,255,255,.35);border-radius:999px;background:#111318;color:#f3f4f6;font:600 12px/1.3 "Segoe UI",system-ui,sans-serif;cursor:pointer;opacity:.45;box-shadow:0 4px 14px rgba(0,0,0,.45)}
button:hover,button:focus-visible{opacity:1;padding:0 10px 0 5px;outline:2px solid #f59e0b;outline-offset:2px}
svg{width:14px;height:14px;flex:none}
.label{display:none}
button:hover .label,button:focus-visible .label{display:inline}
.notice{max-width:320px;padding:8px 12px;border:1px solid #f59e0b;border-radius:10px;background:#111318;color:#f3f4f6;box-shadow:0 6px 18px rgba(0,0,0,.5)}
.notice[hidden]{display:none}
@media (max-height:560px){.notice{position:fixed;top:8px;left:8px}}`;

let sheet: CSSStyleSheet | null = null;
let measuredUnder: CSSStyleSheet | null = null;
let themeCss = "";
let pluginCss = "";
let guard: HTMLElement | null = null;
let guardButton: HTMLButtonElement | null = null;
let guardNotice: HTMLParagraphElement | null = null;
let noticeTimer: ReturnType<typeof setTimeout> | null = null;
let suspended: CSSStyleSheet | null = null;
let blamed = false;
const blames = new Map<string, string>();
let freeCss = false;
let composeHosts = new Set<Element>();
let composeWatch: { stop: () => void } | null = null;
let pauseTold = false;
let zoneObserver: MutationObserver | null = null;
let zoneAncestors = new Set<Element>();
let zoneTimer: ReturnType<typeof setTimeout> | null = null;
let zoneTick: ReturnType<typeof setInterval> | null = null;
let lastScan = 0;
let probe: { source: CSSStyleSheet; sheet: CSSStyleSheet } | null = null;
let refusals: ReadonlySet<string> | null = null;
const SCAN_GAP_MS = 250;
const TICK_MS = 1000;

export function safeModeOn(): boolean {
  return recall(SAFE_MODE_KEY) === "1";
}

function localUrl(raw: string, font: boolean): boolean {
  const value = raw.trim().replace(/^["']|["']$/g, "").replace(/[\t\n\r]/g, "").toLowerCase();
  if (value.startsWith("#") || /^data:image\/(png|jpeg|gif|webp|avif|svg\+xml)[;,]/.test(value)) {
    return true;
  }
  return font && /^data:(font\/|application\/(x-)?font-)/.test(value);
}

function rulesOf(list: ArrayLike<CSSRule>): CSSRule[] {
  const all: CSSRule[] = [];
  for (const rule of Array.from(list)) {
    all.push(rule);
    if ("cssRules" in rule && (rule as CSSGroupingRule).cssRules !== undefined) {
      all.push(...rulesOf((rule as CSSGroupingRule).cssRules));
    }
  }
  return all;
}

function reservedStyle(style: CSSStyleDeclaration): boolean {
  for (let index = 0; index < style.length; index += 1) {
    const name = style.item(index);
    if (name !== "z-index" && !name.startsWith("--")) {
      continue;
    }
    for (const match of style.getPropertyValue(name).matchAll(/-?\d+(\.\d+)?(e\d+)?/gi)) {
      if (Math.abs(Number(match[0])) >= RESERVED_Z_INDEX) {
        return true;
      }
    }
  }
  return false;
}

export function verifySheet(candidate: CSSStyleSheet): boolean {
  for (const rule of rulesOf(candidate.cssRules)) {
    if (rule instanceof CSSStyleRule && (PROTECTED_TEXT.test(rule.selectorText) || reservedStyle(rule.style))) {
      return false;
    }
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

function fencePart(part: string, cut: number, outside: boolean): string {
  if (cut < 0) {
    return `${part.trim()}${ZONE_FENCE}${outside ? HOST_FENCE : ""}`;
  }
  const head = part.slice(0, cut);
  const bare = head.trim();
  const subject = bare === "" || /[>+~]$/.test(bare) || /\s$/.test(head) ? `${bare} *`.trim() : bare;
  return `${subject}${ZONE_FENCE}${HOST_FENCE}${part.slice(cut).trim()}`;
}

export function fenceSelector(selector: string, outside = false): string {
  const parts: string[] = [];
  let depth = 0;
  let quote = "";
  let start = 0;
  let cut = -1;
  for (let index = 0; index < selector.length; index += 1) {
    const char = selector[index];
    if (char === "\\") {
      index += 1;
      continue;
    }
    if (quote !== "") {
      if (char === quote) {
        quote = "";
      }
      continue;
    }
    if (char === '"' || char === "'") {
      quote = char;
    } else if (char === "(" || char === "[") {
      depth += 1;
    } else if (char === ")" || char === "]") {
      depth = Math.max(0, depth - 1);
    } else if (depth === 0 && char === ",") {
      parts.push(fencePart(selector.slice(start, index), cut, outside));
      start = index + 1;
      cut = -1;
    } else if (depth === 0 && char === ":" && cut < 0 && (selector[index + 1] === ":" || LEGACY_PSEUDO.test(selector.slice(index)))) {
      cut = index - start;
    }
  }
  parts.push(fencePart(selector.slice(start), cut, outside));
  return parts.join(", ");
}

export function familyOf(value: string): string {
  return value
    .trim()
    .replace(/^["']|["']$/g, "")
    .replace(/\s+/g, " ")
    .toUpperCase()
    .toLowerCase();
}

export function scopedDeclarations(rule: CSSRule): boolean {
  for (let parent = rule.parentRule; parent !== null; parent = parent.parentRule) {
    const kind = parent.constructor.name;
    if (kind === "CSSStyleRule") {
      return false;
    }
    if (kind === "CSSScopeRule") {
      return true;
    }
  }
  return true;
}

export function themeAnimationName(name: string): string {
  const bare = name.trim();
  if (bare === "" || bare.toLowerCase() === "none") {
    return bare;
  }
  const plain = /^["'].*["']$/.test(bare) ? bare.slice(1, -1) : bare;
  return JSON.stringify(`${THEME_KEYFRAMES_PREFIX}${plain}`);
}

function renameAnimations(style: CSSStyleDeclaration): void {
  const names = style.getPropertyValue("animation-name");
  if (names.trim() === "") {
    return;
  }
  const renamed = names.split(",").map(themeAnimationName).join(", ");
  style.setProperty("animation-name", renamed, style.getPropertyPriority("animation-name"));
}

type RuleOwner = { cssRules: ArrayLike<CSSRule>; deleteRule: (index: number) => void; insertRule: (text: string, index: number) => number };

function ownerOf(rule: CSSRule): RuleOwner | null {
  return (rule.parentRule ?? rule.parentStyleSheet) as RuleOwner | null;
}

const COLOURS = /(?:rgba?|hsla?|color|color-mix|oklch|oklab|lab|lch|hwb)\([^()]*(?:\([^()]*\)[^()]*)*\)|#[\da-f]+/gi;

export function drawsFar(shadow: string): boolean {
  const lengths = shadow.replace(COLOURS, "");
  if (/[(]/.test(lengths)) {
    return true;
  }
  return Array.from(lengths.matchAll(/(-?[\d.]+(?:e[+-]?\d+)?)([a-z%]*)/gi)).some(
    ([, size, unit]) => unit !== "" && !(/^(px|rem)$/i.test(unit) && Math.abs(Number(size)) <= (unit.toLowerCase() === "px" ? NEAR_PX : NEAR_REM)),
  );
}

function dropFarDrawings(style: CSSStyleDeclaration): void {
  style.removeProperty("-webkit-box-reflect");
  style.removeProperty("border-image-outset");
  if (style.getPropertyValue("text-shadow") === "" ? /text-shadow/i.test(style.cssText) : drawsFar(style.getPropertyValue("text-shadow"))) {
    style.removeProperty("text-shadow");
  }
  for (const name of ["filter", "backdrop-filter"]) {
    const value = style.getPropertyValue(name);
    const shadows = Array.from(value.matchAll(/drop-shadow\(((?:[^()]|\([^()]*(?:\([^()]*\)[^()]*)*\))*)\)/gi), (match) => match[1]);
    if (/url\(|var\(/i.test(value) || shadows.some(drawsFar) || (shadows.length === 0 && /drop-shadow/i.test(value))) {
      style.removeProperty(name);
    }
  }
}

function deniedOnHosts(style: CSSStyleDeclaration): string[] {
  const denied: string[] = [];
  for (let index = 0; index < style.length; index += 1) {
    const name = style.item(index);
    if (!name.startsWith("--") && HOST_DENIED.test(name)) {
      denied.push(name);
    }
  }
  return denied;
}

function spareNested(rule: CSSRule & { style: CSSStyleDeclaration }): void {
  const denied = deniedOnHosts(rule.style);
  const owner = ownerOf(rule);
  if (denied.length === 0 || owner === null) {
    return;
  }
  owner.insertRule(`&${HOST_FENCE} { ${rule.style.cssText} }`, Array.from(owner.cssRules).indexOf(rule));
  for (const name of denied) {
    rule.style.removeProperty(name);
  }
}

function spareHosts(rule: CSSStyleRule, selector: string): void {
  const denied = deniedOnHosts(rule.style);
  if (denied.length === 0) {
    return;
  }
  if (rule.cssRules !== undefined && rule.cssRules.length > 0) {
    rule.insertRule(`&${HOST_FENCE} { ${rule.style.cssText} }`, 0);
    for (const name of denied) {
      rule.style.removeProperty(name);
    }
    return;
  }
  const owner = ownerOf(rule);
  const index = owner === null ? -1 : Array.from(owner.cssRules).indexOf(rule);
  const fenced = rule.selectorText;
  rule.selectorText = fenceSelector(selector, true);
  if (owner === null || index < 0 || !rule.selectorText.includes(COMPOSE_HOST)) {
    rule.style.cssText = "";
    return;
  }
  owner.insertRule(`${fenced} { ${rule.style.cssText} }`, index);
  const kept = (owner.cssRules[index] as CSSStyleRule).style;
  for (const name of denied) {
    kept.removeProperty(name);
  }
}

function removeRule(rule: CSSRule): void {
  const owner = ownerOf(rule);
  if (owner === null) {
    return;
  }
  const index = Array.from(owner.cssRules).indexOf(rule);
  if (index >= 0) {
    owner.deleteRule(index);
  }
}

export function fenceRules(list: ArrayLike<CSSRule>): void {
  const dropped: CSSRule[] = [];
  for (const rule of rulesOf(list)) {
    const kind = rule.constructor.name;
    if (kind === "CSSStyleRule") {
      const styled = rule as CSSStyleRule;
      const selector = styled.selectorText;
      styled.selectorText = fenceSelector(selector);
      if (!styled.selectorText.includes("data-rcord-protected")) {
        styled.style.cssText = "";
      }
      renameAnimations(styled.style);
      dropFarDrawings(styled.style);
      spareHosts(styled, selector);
    } else if (kind === "CSSNestedDeclarations") {
      const nested = rule as CSSRule & { style: CSSStyleDeclaration };
      if (scopedDeclarations(rule)) {
        nested.style.cssText = "";
      } else {
        renameAnimations(nested.style);
        dropFarDrawings(nested.style);
        spareNested(nested);
      }
    } else if (kind === "CSSKeyframeRule") {
      dropFarDrawings((rule as CSSKeyframeRule).style);
    } else if (kind === "CSSKeyframesRule") {
      const frames = rule as CSSKeyframesRule;
      frames.name = `${THEME_KEYFRAMES_PREFIX}${frames.name}`;
    } else if (kind === "CSSPropertyRule") {
      dropped.push(rule);
    } else if (kind === "CSSFontFaceRule" && APP_FONT_FAMILIES.has(familyOf((rule as CSSFontFaceRule).style.getPropertyValue("font-family")))) {
      dropped.push(rule);
    }
  }
  for (const rule of dropped) {
    removeRule(rule);
  }
}

type ZoneNode = { parentElement: ZoneNode | null; setAttribute: (name: string, value: string) => void; removeAttribute: (name: string) => void };

export function onlyVariables(list: ArrayLike<CSSRule>): boolean {
  return Array.from(list).every((rule) => {
    if (rule.constructor.name !== "CSSStyleRule" || !/^(:root)+$/.test((rule as CSSStyleRule).selectorText) || (rule as CSSStyleRule).cssRules?.length > 0) {
      return false;
    }
    const { style } = rule as CSSStyleRule;
    for (let index = 0; index < style.length; index += 1) {
      const name = style.item(index);
      if (!name.startsWith("--") || /url\(|image/i.test(style.getPropertyValue(name))) {
        return false;
      }
    }
    return true;
  });
}

export function markZoneAncestors(zones: Iterable<ZoneNode>, marked: ReadonlySet<ZoneNode>, mark = ZONE_ANCESTOR): Set<ZoneNode> {
  const next = new Set<ZoneNode>();
  for (const zone of zones) {
    for (let node = zone.parentElement; node !== null && !next.has(node); node = node.parentElement) {
      next.add(node);
    }
  }
  for (const node of next) {
    if (!marked.has(node)) {
      node.setAttribute(mark, "");
    }
  }
  for (const node of marked) {
    if (!next.has(node)) {
      node.removeAttribute(mark);
    }
  }
  return next;
}

function syncZoneAncestors(on: boolean): void {
  const zones = on ? Array.from(document.querySelectorAll<HTMLElement>(SCREEN_ZONE)) : [];
  zoneAncestors = markZoneAncestors(zones, zoneAncestors) as Set<Element>;
  const fields = on && freeCss ? Array.from(document.querySelectorAll<HTMLElement>(COMPOSE_SELECTOR)) : [];
  composeHosts = markZoneAncestors(fields, composeHosts, COMPOSE_HOST) as Set<Element>;
}

function onZoneMutation(): void {
  syncZoneAncestors(true);
  syncSheet();
  checkProtectedZones();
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
  const removed = sheetWorn() ? sheet : null;
  markFreeCss(false);
  sheet = null;
  suspended = null;
  blamed = false;
  freeCss = false;
  watchZones(false);
  if (removed !== null) {
    swap(removed, null);
  }
}

type ZoneLook = { visible: boolean; area: number; hits: number; opacity: number; ink: number; blocked: boolean; animated: boolean };

const SAMPLES: ReadonlyArray<[number, number]> = [
  [0.5, 0.5],
  [0.2, 0.2],
  [0.8, 0.2],
  [0.2, 0.8],
  [0.8, 0.8],
];

function alphaOf(color: string): number {
  const match = /rgba?\(([^)]*)\)/.exec(color);
  if (match === null) {
    return color === "transparent" ? 0 : 1;
  }
  const parts = match[1].split(/[\s,/]+/).filter((part) => part !== "");
  const alpha = parts[3];
  if (alpha === undefined) {
    return 1;
  }
  return alpha.endsWith("%") ? Number(alpha.slice(0, -1)) / 100 : Number(alpha);
}

function hiddenFilter(filter: string): boolean {
  if (filter === "none" || filter === "") {
    return false;
  }
  for (const match of filter.matchAll(/(blur|opacity|brightness|contrast)\(([^)]*)\)/g)) {
    const amount = Number.parseFloat(match[2]);
    if (match[1] === "blur" ? amount > 2 : amount < (match[2].endsWith("%") ? 50 : 0.5)) {
      return true;
    }
  }
  return false;
}

function hitsOf(zone: HTMLElement): number {
  const rect = zone.getBoundingClientRect();
  const left = Math.max(rect.left, 0);
  const top = Math.max(rect.top, 0);
  const right = Math.min(rect.right, window.innerWidth);
  const bottom = Math.min(rect.bottom, window.innerHeight);
  if (right <= left || bottom <= top) {
    return 0;
  }
  let hits = 0;
  for (const [x, y] of SAMPLES) {
    const target = document.elementFromPoint(left + (right - left) * x, top + (bottom - top) * y);
    if (target !== null && (zone.contains(target) || target.closest(SCREEN_SELECTOR) !== null || target.tagName.toLowerCase() === GUARD_TAG)) {
      hits += 1;
    }
  }
  return hits;
}

function lookAt(zone: HTMLElement): ZoneLook {
  const rect = zone.getBoundingClientRect();
  const own = getComputedStyle(zone);
  let opacity = 1;
  let animated = false;
  let visible = rect.width > 0 && rect.height > 0 && own.visibility === "visible" && own.contentVisibility !== "hidden";
  for (let node: Element | null = zone; node !== null && visible; node = node.parentElement) {
    const style = getComputedStyle(node);
    opacity *= Number(style.opacity);
    animated ||= style.animationName !== "none" && style.animationName !== "";
    if (style.clipPath !== "none" || (style.mask !== "" && style.mask !== "none") || hiddenFilter(style.filter)) {
      visible = false;
    }
  }
  const width = Math.max(0, Math.min(rect.right, window.innerWidth) - Math.max(rect.left, 0));
  const height = Math.max(0, Math.min(rect.bottom, window.innerHeight) - Math.max(rect.top, 0));
  return {
    visible,
    area: width * height,
    hits: hitsOf(zone),
    opacity,
    ink: alphaOf(own.color),
    blocked: own.pointerEvents === "none",
    animated,
  };
}

function compromised(before: ZoneLook, after: ZoneLook, reach: number): boolean {
  if (!before.visible) {
    return false;
  }
  return (
    !after.visible ||
    after.area < before.area * 0.5 ||
    reach < before.hits ||
    after.opacity < before.opacity * 0.9 ||
    (before.ink >= 0.5 && after.ink < 0.5) ||
    (after.blocked && !before.blocked) ||
    (after.animated && !before.animated)
  );
}

function stripPointerEvents(list: CSSRuleList): void {
  for (const rule of rulesOf(list)) {
    if (rule instanceof CSSStyleRule) {
      rule.style.removeProperty("pointer-events");
    }
  }
}

function probeOf(current: CSSStyleSheet): CSSStyleSheet | null {
  if (probe !== null && probe.source === current) {
    return probe.sheet;
  }
  const next = new CSSStyleSheet();
  try {
    next.replaceSync(Array.from(current.cssRules, (rule) => rule.cssText).join("\n"));
    stripPointerEvents(next.cssRules);
  } catch {
    return null;
  }
  probe = { source: current, sheet: next };
  return next;
}

function endTransitions(): void {
  for (const motion of document.getAnimations?.() ?? []) {
    if (motion instanceof CSSTransition) {
      motion.cancel();
    }
  }
}

function swap(from: CSSStyleSheet | null, to: CSSStyleSheet | null): void {
  const kept = document.adoptedStyleSheets.filter((entry) => entry !== from);
  document.adoptedStyleSheets = to === null ? kept : [...kept, to];
  endTransitions();
}

function remeasure(): void {
  const worn = sheetWorn() ? sheet : null;
  if (worn === measuredUnder) {
    return;
  }
  measuredUnder = worn;
  refreshAccent();
  window.dispatchEvent(new Event("resize"));
}

function markFreeCss(on: boolean): void {
  const root = document.documentElement;
  if (on) {
    root.setAttribute(FREE_CSS_MARK, "");
  } else {
    root.removeAttribute(FREE_CSS_MARK);
  }
}

function sheetWorn(): boolean {
  return sheet !== null && document.adoptedStyleSheets.includes(sheet);
}

function syncSheet(): void {
  const paused = sensitiveScreenShown();
  const wanted = sheet !== null && suspended === null && !paused;
  if (wanted === sheetWorn()) {
    return;
  }
  guardRoot(wanted);
  markFreeCss(wanted && freeCss);
  swap(sheet, wanted ? sheet : null);
  remeasure();
  if (paused && !pauseTold && document.querySelector(LOGIN_SELECTOR) === null) {
    pauseTold = true;
    showNotice(PAUSE_TEXT);
  }
}

function suspend(): void {
  if (sheet === null) {
    return;
  }
  suspended = sheet;
  syncSheet();
  showNotice("CSS personnalisé suspendu : il masquait ou recouvrait une zone protégée de rcord. Il revient quand vous quittez cet écran.");
}

function blameTheme(): void {
  if (sheet === null || !sheetWorn()) {
    return;
  }
  suspended = sheet;
  blamed = true;
  blames.set(lookOwner() ?? "", themeCss);
  syncSheet();
  showNotice(
    "CSS personnalisé suspendu : il masquait ou recouvrait la zone où vous écrivez vos messages. Il reviendra au prochain chargement de rcord, ou quand vous modifierez vos thèmes.",
  );
}

function resume(): void {
  if (blamed) {
    return;
  }
  suspended = null;
  syncSheet();
}

function scanZones(): void {
  zoneTimer = null;
  lastScan = performance.now();
  const zones = Array.from(document.querySelectorAll<HTMLElement>(TRIAL_SELECTOR));
  if (suspended !== null) {
    if (zones.length === 0) {
      resume();
    }
    return;
  }
  const current = sheet;
  if (current === null || !sheetWorn() || zones.length === 0) {
    return;
  }
  const themed = zones.map(lookAt);
  const reachSheet = probeOf(current);
  swap(current, reachSheet);
  const reach = zones.map(hitsOf);
  swap(reachSheet, null);
  const plain = zones.map(lookAt);
  swap(null, current);
  if (plain.some((before, index) => compromised(before, themed[index], reach[index]))) {
    suspend();
  }
}

export function checkProtectedZones(): void {
  if (zoneTimer !== null) {
    return;
  }
  const wait = Math.max(0, SCAN_GAP_MS - (performance.now() - lastScan));
  zoneTimer = setTimeout(() => requestAnimationFrame(scanZones), wait);
}

function onTick(): void {
  if (document.visibilityState === "visible" && document.querySelector(TRIAL_SELECTOR) !== null) {
    checkProtectedZones();
  }
}

function watchZones(on: boolean): void {
  if (!on) {
    zoneObserver?.disconnect();
    zoneObserver = null;
    syncZoneAncestors(false);
    if (zoneTimer !== null) {
      clearTimeout(zoneTimer);
      zoneTimer = null;
    }
    if (zoneTick !== null) {
      clearInterval(zoneTick);
      zoneTick = null;
    }
    probe = null;
    composeWatch?.stop();
    composeWatch = null;
    window.removeEventListener("resize", checkProtectedZones);
    document.removeEventListener("focusin", checkProtectedZones, true);
    document.removeEventListener("input", checkProtectedZones, true);
    return;
  }
  if (zoneObserver !== null) {
    return;
  }
  zoneObserver = new MutationObserver(onZoneMutation);
  zoneObserver.observe(document.documentElement, { childList: true, subtree: true, attributes: true, attributeFilter: ["class", "open", "hidden", "type", "autocomplete", "data-rcord-protected"] });
  syncZoneAncestors(true);
  zoneTick = setInterval(onTick, TICK_MS);
  window.addEventListener("resize", checkProtectedZones);
  document.addEventListener("focusin", checkProtectedZones, true);
  document.addEventListener("input", checkProtectedZones, true);
  checkProtectedZones();
  if (freeCss) {
    watchCompose(sheet);
  }
}

function watchCompose(watched: CSSStyleSheet | null): void {
  void import("./composeGuard")
    .then((guarding) => {
      if (sheet === watched && composeWatch === null && zoneObserver !== null) {
        composeWatch = guarding.guardCompose({ worn: () => (sheetWorn() ? sheet : null), settle: () => syncZoneAncestors(true), swap, blame: blameTheme });
      }
    })
    .catch(() => {
      if (sheet === watched) {
        blameTheme();
      }
    });
}

export function secretBehind(): boolean {
  return document.querySelector(SECRET_SELECTOR) !== null;
}

export function applyCompiledCss(css: string): boolean {
  if (css !== "" && readOwn(THEME_MODS_KEY) !== NO_THEME_MOD) {
    watchMods("theme");
  }
  themeCss = css;
  if (applySheet()) {
    return true;
  }
  if (pluginCss === "") {
    return false;
  }
  pluginCss = "";
  return applySheet();
}

export async function wearStoredCss(): Promise<void> {
  if (readOwn(COMPILED_VERSION_KEY) === COMPILED_VERSION) {
    const css = readOwn(COMPILED_CSS_KEY) ?? "";
    if (css === themeCss && sheet !== null) {
      return;
    }
    applyCompiledCss(css);
    if (blames.get(lookOwner() ?? "") === css) {
      blameTheme();
    }
    return;
  }
  const studio = await import("./themeStudio");
  await studio.loadStudio();
}

onLook(() => {
  themeCss = "";
  pluginCss = "";
  pauseTold = false;
  hideNotice();
  applySheet();
});

function refusedThemes({ revokedHashes, blocked }: MarketRegistry): string[] {
  return [...revokedHashes, ...Object.keys(blocked).filter((key) => key.startsWith(blockKey("theme", "")))];
}

marketRegistry.subscribe((registry) => {
  const known = refusals;
  refusals = new Set(refusedThemes(registry));
  if (themeCss !== "" && known !== null && [...refusals].some((entry) => !known.has(entry))) {
    const without = readOwn(THEME_MODS_KEY) === NO_THEME_MOD;
    if (!without) {
      applyCompiledCss("");
    }
    void import("./themeStudio")
      .then((studio) => studio.dropRevoked(!without))
      .catch(() => undefined);
  }
});

export function themeCssBytes(): number {
  return new TextEncoder().encode(themeCss).length;
}

export function pluginCssValid(css: string): boolean {
  if (css.trim() === "") {
    return true;
  }
  const candidate = new CSSStyleSheet();
  try {
    candidate.replaceSync(css);
  } catch {
    return false;
  }
  return verifySheet(candidate);
}

export function setPluginCss(css: string): boolean {
  const previous = pluginCss;
  pluginCss = css;
  if (applySheet()) {
    return true;
  }
  pluginCss = previous;
  applySheet();
  return false;
}

function applySheet(): boolean {
  const applied = replaceSheet();
  remeasure();
  return applied;
}

function replaceSheet(): boolean {
  const css = [themeCss, pluginCss].filter((part) => part.trim() !== "").join("\n");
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
  const free = !onlyVariables(next.cssRules);
  fenceRules(next.cssRules);
  sheet = next;
  freeCss = free;
  watchZones(true);
  syncSheet();
  syncGuard();
  return true;
}

export function customCssApplied(): boolean {
  return sheet !== null || document.documentElement.hasAttribute("data-rcord-wallpaper");
}

function mountGuard(): void {
  if (guard !== null) {
    return;
  }
  const host = document.createElement(GUARD_TAG);
  host.setAttribute("data-testid", "safe-mode-guard");
  pinHost(host);
  host.style.setProperty("pointer-events", "none", "important");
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
  button.setAttribute("aria-label", "Mode sans échec : désactiver thèmes, CSS personnalisé, packs de sons et plugins (Ctrl+Maj+F12)");
  button.title = "Désactiver thèmes, CSS personnalisé, packs de sons et plugins (Ctrl+Maj+F12)";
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
  noticeTimer = setTimeout(hideNotice, NOTICE_MS);
}

function hideNotice(): void {
  if (noticeTimer !== null) {
    clearTimeout(noticeTimer);
    noticeTimer = null;
  }
  if (guardNotice !== null) {
    guardNotice.hidden = true;
  }
  syncGuard();
}

export function clearWallpaperStyle(): void {
  const root = document.documentElement;
  root.removeAttribute("data-rcord-wallpaper");
  root.style.removeProperty("--rcord-wallpaper");
}

export function showSafeBanner(on: boolean): void {
  void import("./mods/safeBanner").then((banner) => banner.syncSafeBanner(on)).catch(() => undefined);
}

export function enterSafeMode(source: "shortcut" | "button" | "settings" | "link"): void {
  remember(SAFE_MODE_KEY, "1");
  detach();
  remeasure();
  clearWallpaperStyle();
  guardRoot(false);
  showNotice("Mode sans échec : thèmes, CSS personnalisé, packs de sons et plugins sont désactivés. Gérez-les dans Paramètres → Personnalisation CSS & Modding local.");
  window.dispatchEvent(new CustomEvent(SAFE_MODE_EVENT, { detail: { on: true, source } }));
  showSafeBanner(true);
}

export function leaveSafeMode(): void {
  remember(SAFE_MODE_KEY, null);
  window.dispatchEvent(new CustomEvent(SAFE_MODE_EVENT, { detail: { on: false, source: "settings" } }));
  showSafeBanner(false);
  if (readOwn(PLUGINS_FLAG_KEY) === "1") {
    void import("./plugins/runtime").then((plugins) => plugins.bootPlugins()).catch(() => undefined);
  }
}

export function storeCompiledCss(css: string, wallpaper: boolean, mods: boolean, current: boolean): void {
  if (current || css !== "") {
    writeOwn(THEME_MODS_KEY, current && css !== "" && !mods ? NO_THEME_MOD : null);
    writeOwn(COMPILED_CSS_KEY, css === "" ? null : css);
  }
  writeOwn(COMPILED_VERSION_KEY, current && css !== "" ? COMPILED_VERSION : null);
  writeOwn(WALLPAPER_FLAG_KEY, wallpaper ? "1" : null);
}

export function safeModeUrl(href: string): string {
  const url = new URL(href);
  url.searchParams.set(SAFE_MODE_PARAM, "1");
  return url.toString();
}

export function restartInSafeMode(): void {
  remember(SAFE_MODE_KEY, "1");
  window.location.assign(safeModeUrl(window.location.href));
}

export function refreshGuard(): void {
  syncGuard();
}

