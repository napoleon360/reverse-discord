import { writable, type Readable } from "svelte/store";

export type Theme = "dark" | "light";
export type FontScale = 90 | 100 | 110 | 125;
export type Appearance = { theme: Theme; fontScale: FontScale };

export const THEMES: readonly Theme[] = ["dark", "light"];
export const FONT_SCALES: readonly FontScale[] = [90, 100, 110, 125];
export const DEFAULT_APPEARANCE: Appearance = { theme: "dark", fontScale: 100 };
export const APPEARANCE_STORAGE_KEY = "rcord.appearance";

const SWITCH_ATTRIBUTE = "data-theme-switch";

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

export function applyAppearance(theme: Theme, fontScale: FontScale): void {
  const root = document.documentElement;
  const scale = String(fontScale);
  if (root.dataset.theme === theme && root.dataset.fontScale === scale) {
    return;
  }
  root.setAttribute(SWITCH_ATTRIBUTE, "");
  root.dataset.theme = theme;
  root.dataset.fontScale = scale;
  if (document.body !== null) {
    void document.body.offsetHeight;
  }
  root.removeAttribute(SWITCH_ATTRIBUTE);
}

const state = writable<Appearance>(DEFAULT_APPEARANCE);
let current: Appearance = DEFAULT_APPEARANCE;

export const appearance: Readable<Appearance> = { subscribe: state.subscribe };

function commit(next: Appearance, persist: boolean): Appearance {
  current = next;
  applyAppearance(next.theme, next.fontScale);
  if (persist) {
    writeCache(next);
  }
  state.set(next);
  return next;
}

export function setAppearance(change: { theme?: Theme; fontScale?: FontScale }): Appearance {
  return commit(
    {
      theme: isTheme(change.theme) ? change.theme : current.theme,
      fontScale: isFontScale(change.fontScale) ? change.fontScale : current.fontScale,
    },
    true,
  );
}

export function restoreAppearance(): Appearance {
  return commit(readCache(), false);
}
