import { writable, type Readable } from "svelte/store";

export type Contrast = "normal" | "high";
export type ChatDensity = "cozy" | "compact";
export type TimestampMode = "always" | "hover";
export type ClockFormat = "24h" | "12h";
export type SpoilerMode = "click" | "hover" | "never" | "always";

export function spoilerHidden(veiled: boolean, revealed: boolean, mode: SpoilerMode): boolean {
  return veiled && mode !== "always" && (mode === "never" || !revealed);
}
export type Locale = "fr" | "en";
export type TtsMode = "off" | "active";

export type AccessibilityPrefs = {
  contrast: Contrast;
  reducedMotion: boolean;
  fontPx: number | null;
  saturation: number;
  tts: TtsMode;
  ttsRate: number;
};

export type ChatPrefs = {
  density: ChatDensity;
  timestamps: TimestampMode;
  clock: ClockFormat;
  spoilers: SpoilerMode;
  codeWrap: boolean;
  reactions: boolean;
  jumboEmoji: boolean;
};

export type DisplayPrefs = {
  accessibility: AccessibilityPrefs;
  chat: ChatPrefs;
  locale: Locale;
  developer: boolean;
};

export type DisplayPatch = {
  accessibility?: Partial<AccessibilityPrefs>;
  chat?: Partial<ChatPrefs>;
  locale?: Locale;
  developer?: boolean;
};

export type IdentifierTarget =
  | { kind: "member"; userId: string }
  | { kind: "channel"; channelId: string }
  | { kind: "guild"; guildId: string }
  | { kind: "message"; messageId: string };

export const DISPLAY_KEY = "rcord.display";
export const FONT_PX_MIN = 12;
export const FONT_PX_MAX = 20;
export const FONT_PX_BASE = 16;
export const TTS_RATE_MIN = 0.5;
export const TTS_RATE_MAX = 2;
export const LOCALES: readonly Locale[] = ["fr", "en"];

export const DEFAULT_DISPLAY: DisplayPrefs = {
  accessibility: { contrast: "normal", reducedMotion: false, fontPx: null, saturation: 100, tts: "off", ttsRate: 1 },
  chat: {
    density: "cozy",
    timestamps: "always",
    clock: "24h",
    spoilers: "click",
    codeWrap: false,
    reactions: true,
    jumboEmoji: true,
  },
  locale: "fr",
  developer: false,
};

function record(value: unknown): Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : {};
}

function oneOf<T extends string>(value: unknown, allowed: readonly T[], fallback: T): T {
  return typeof value === "string" && (allowed as readonly string[]).includes(value) ? (value as T) : fallback;
}

function flag(value: unknown, fallback: boolean): boolean {
  return typeof value === "boolean" ? value : fallback;
}

function bounded(value: unknown, min: number, max: number, fallback: number): number {
  return typeof value === "number" && Number.isFinite(value) ? Math.min(Math.max(value, min), max) : fallback;
}

export function normalizeAccessibility(value: unknown): AccessibilityPrefs {
  const raw = record(value);
  const base = DEFAULT_DISPLAY.accessibility;
  return {
    contrast: oneOf(raw.contrast, ["normal", "high"], base.contrast),
    reducedMotion: flag(raw.reducedMotion, base.reducedMotion),
    fontPx:
      typeof raw.fontPx === "number" && Number.isFinite(raw.fontPx)
        ? Math.round(bounded(raw.fontPx, FONT_PX_MIN, FONT_PX_MAX, FONT_PX_BASE))
        : null,
    saturation: Math.round(bounded(raw.saturation, 0, 100, base.saturation)),
    tts: oneOf(raw.tts, ["off", "active"], base.tts),
    ttsRate: Math.round(bounded(raw.ttsRate, TTS_RATE_MIN, TTS_RATE_MAX, base.ttsRate) * 10) / 10,
  };
}

export function normalizeChat(value: unknown): ChatPrefs {
  const raw = record(value);
  const base = DEFAULT_DISPLAY.chat;
  return {
    density: oneOf(raw.density, ["cozy", "compact"], base.density),
    timestamps: oneOf(raw.timestamps, ["always", "hover"], base.timestamps),
    clock: oneOf(raw.clock, ["24h", "12h"], base.clock),
    spoilers: oneOf(raw.spoilers, ["click", "hover", "never", "always"], base.spoilers),
    codeWrap: flag(raw.codeWrap, base.codeWrap),
    reactions: flag(raw.reactions, base.reactions),
    jumboEmoji: flag(raw.jumboEmoji, base.jumboEmoji),
  };
}

export function normalizeDisplay(value: unknown): DisplayPrefs {
  const raw = record(value);
  return {
    accessibility: normalizeAccessibility(raw.accessibility),
    chat: normalizeChat(raw.chat),
    locale: oneOf(raw.locale, LOCALES, DEFAULT_DISPLAY.locale),
    developer: flag(raw.developer, DEFAULT_DISPLAY.developer),
  };
}

export function readDisplay(stored: string | null): DisplayPrefs {
  if (stored === null) {
    return DEFAULT_DISPLAY;
  }
  try {
    return normalizeDisplay(JSON.parse(stored));
  } catch {
    return DEFAULT_DISPLAY;
  }
}

export function patchDisplay(prefs: DisplayPrefs, patch: DisplayPatch): DisplayPrefs {
  return normalizeDisplay({
    accessibility: { ...prefs.accessibility, ...(patch.accessibility ?? {}) },
    chat: { ...prefs.chat, ...(patch.chat ?? {}) },
    locale: patch.locale ?? prefs.locale,
    developer: patch.developer ?? prefs.developer,
  });
}

export function rootAttributes(prefs: DisplayPrefs): Record<string, string | null> {
  const { accessibility, chat } = prefs;
  return {
    "data-rcord-contrast": accessibility.contrast === "high" ? "high" : null,
    "data-rcord-motion": accessibility.reducedMotion ? "reduced" : null,
    "data-rcord-saturation": accessibility.saturation < 100 ? String(accessibility.saturation) : null,
    "data-rcord-chat": chat.density === "compact" ? "compact" : null,
    "data-rcord-timestamps": chat.timestamps === "hover" ? "hover" : null,
    "data-rcord-spoilers": chat.spoilers === "click" ? null : chat.spoilers,
    "data-rcord-code-wrap": chat.codeWrap ? "on" : null,
    "data-rcord-reactions": chat.reactions ? null : "off",
    "data-rcord-jumbo": chat.jumboEmoji ? null : "off",
    "data-rcord-developer": prefs.developer ? "on" : null,
  };
}

export function developerIdentifier(enabled: boolean, target: IdentifierTarget): string | null {
  if (!enabled) {
    return null;
  }
  switch (target.kind) {
    case "member":
      return target.userId;
    case "channel":
      return target.channelId;
    case "guild":
      return target.guildId;
    case "message":
      return target.messageId;
  }
}

export function effectiveFontPx(prefs: AccessibilityPrefs, serverScale: number): number {
  return prefs.fontPx ?? Math.round((FONT_PX_BASE * serverScale) / 100);
}

export function applyDisplay(root: HTMLElement, prefs: DisplayPrefs): void {
  for (const [name, value] of Object.entries(rootAttributes(prefs))) {
    if (value === null) {
      root.removeAttribute(name);
    } else {
      root.setAttribute(name, value);
    }
  }
  if (prefs.accessibility.saturation < 100) {
    root.style.setProperty("--rcord-saturation", String(prefs.accessibility.saturation / 100));
  } else {
    root.style.removeProperty("--rcord-saturation");
  }
  if (prefs.accessibility.fontPx === null) {
    root.style.removeProperty("font-size");
  } else {
    root.style.setProperty("font-size", `${prefs.accessibility.fontPx}px`);
  }
  root.lang = prefs.locale;
}

const state = writable<DisplayPrefs>(DEFAULT_DISPLAY);
let current: DisplayPrefs = DEFAULT_DISPLAY;

export const display: Readable<DisplayPrefs> = { subscribe: state.subscribe };

export function displayNow(): DisplayPrefs {
  return current;
}

function persist(prefs: DisplayPrefs): void {
  try {
    localStorage.setItem(DISPLAY_KEY, JSON.stringify(prefs));
  } catch {
    return;
  }
}

export function restoreDisplay(): void {
  let stored: string | null = null;
  try {
    stored = localStorage.getItem(DISPLAY_KEY);
  } catch {
    stored = null;
  }
  current = readDisplay(stored);
  state.set(current);
  applyDisplay(document.documentElement, current);
}

export function setDisplay(patch: DisplayPatch): DisplayPrefs {
  current = patchDisplay(current, patch);
  persist(current);
  state.set(current);
  applyDisplay(document.documentElement, current);
  return current;
}
