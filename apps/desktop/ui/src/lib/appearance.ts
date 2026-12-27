import { writable, type Readable } from "svelte/store";
import { ACCENT_PROPERTIES, accentTokens, isAccent, parseColor } from "./accent";

export type Theme =
  | "dark"
  | "light"
  | "midnight_obsidian"
  | "abyssal_cyan"
  | "crimson_eclipse"
  | "emerald_forest";
export type FontScale = 90 | 100 | 110 | 125;
export type Appearance = { theme: Theme; fontScale: FontScale; accent: number | null };

export const THEMES: readonly Theme[] = [
  "dark",
  "light",
  "midnight_obsidian",
  "abyssal_cyan",
  "crimson_eclipse",
  "emerald_forest",
];
export const THEME_LABELS: Readonly<Record<Theme, string>> = {
  dark: "Sombre",
  light: "Clair",
  midnight_obsidian: "Midnight Obsidian",
  abyssal_cyan: "Abyssal Cyan",
  crimson_eclipse: "Crimson Eclipse",
  emerald_forest: "Emerald Forest",
};
export const FONT_SCALES: readonly FontScale[] = [90, 100, 110, 125];
export const DEFAULT_APPEARANCE: Appearance = { theme: "dark", fontScale: 100, accent: null };
export const APPEARANCE_STORAGE_KEY = "rcord.appearance";

const SWITCH_ATTRIBUTE = "data-theme-switch";
const FALLBACK_SURFACE = [29, 33, 42] as const;

export function isTheme(value: unknown): value is Theme {
  return THEMES.includes(value as Theme);
}

export function isFontScale(value: unknown): value is FontScale {
  return FONT_SCALES.includes(value as FontScale);
}

function normalize(value: unknown): Appearance {
  if (typeof value !== "object" || value === null) {
    return DEFAULT_APPEARANCE;
  }
  const record = value as Record<string, unknown>;
  return {
    theme: isTheme(record.theme) ? record.theme : DEFAULT_APPEARANCE.theme,
    fontScale: isFontScale(record.fontScale) ? record.fontScale : DEFAULT_APPEARANCE.fontScale,
    accent: isAccent(record.accent) ? record.accent : null,
  };
}

function readCache(): Appearance {
  try {
    const raw = localStorage.getItem(APPEARANCE_STORAGE_KEY);
    return raw === null ? DEFAULT_APPEARANCE : normalize(JSON.parse(raw));
  } catch {
    return DEFAULT_APPEARANCE;
  }
}

function writeCache(value: Appearance): void {
  try {
    localStorage.setItem(APPEARANCE_STORAGE_KEY, JSON.stringify(value));
  } catch {
    return;
  }
}

function applyAccent(root: HTMLElement, accent: number | null): void {
  for (const name of ACCENT_PROPERTIES) {
    root.style.removeProperty(name);
  }
  if (accent === null) {
    return;
  }
  const surface =
    parseColor(getComputedStyle(root).getPropertyValue("--rcord-surface-main")) ?? FALLBACK_SURFACE;
  for (const [name, value] of Object.entries(accentTokens(accent, surface))) {
    root.style.setProperty(name, value);
  }
}

export function refreshAccent(): void {
  if (current.accent !== null) {
    applyAccent(document.documentElement, current.accent);
  }
  worn.set({});
}

export function applyAppearance(theme: Theme, fontScale: FontScale, accent: number | null): void {
  const root = document.documentElement;
  const scale = String(fontScale);
  const shade = accent === null ? "" : String(accent);
  if (
    root.dataset.theme === theme &&
    root.dataset.fontScale === scale &&
    (root.dataset.accent ?? "") === shade
  ) {
    return;
  }
  root.setAttribute(SWITCH_ATTRIBUTE, "");
  root.dataset.theme = theme;
  root.dataset.fontScale = scale;
  if (accent === null) {
    delete root.dataset.accent;
  } else {
    root.dataset.accent = shade;
  }
  applyAccent(root, accent);
  if (document.body !== null) {
    void document.body.offsetHeight;
  }
  root.removeAttribute(SWITCH_ATTRIBUTE);
}

const state = writable<Appearance>(DEFAULT_APPEARANCE);
let current: Appearance = DEFAULT_APPEARANCE;

const worn = writable({});

export const appearance: Readable<Appearance> = { subscribe: state.subscribe };
export const surfacesWorn: Readable<object> = { subscribe: worn.subscribe };

function commit(next: Appearance, persist: boolean): Appearance {
  current = next;
  applyAppearance(next.theme, next.fontScale, next.accent);
  if (persist) {
    writeCache(next);
  }
  state.set(next);
  worn.set({});
  return next;
}

export function setAppearance(change: {
  theme?: Theme;
  fontScale?: FontScale;
  accent?: number | null;
}): Appearance {
  return commit(
    {
      theme: isTheme(change.theme) ? change.theme : current.theme,
      fontScale: isFontScale(change.fontScale) ? change.fontScale : current.fontScale,
      accent:
        change.accent === undefined
          ? current.accent
          : isAccent(change.accent)
            ? change.accent
            : null,
    },
    true,
  );
}

export function restoreAppearance(): Appearance {
  return commit(readCache(), false);
}
