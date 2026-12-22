import { get, writable, type Readable } from "svelte/store";
import { accentTokens, parseColor, parseHex } from "./accent";
import {
  DEFAULT_GUIDED,
  compileThemes,
  guidedActive,
  guidedCss,
  normalizeGuided,
  sniffWallpaper,
  wallpaperIssue,
} from "./customTheme";
import type { GuidedTheme, UserTheme } from "./customTheme";
import { saveBlob } from "./download";
import { heldRevoked } from "./mods/marketRegistry";
import {
  applyCompiledCss,
  clearWallpaperStyle,
  leaveSafeMode,
  refreshGuard,
  safeModeOn,
  storeCompiledCss,
} from "./safeMode";

export type StudioState = {
  themes: UserTheme[];
  guided: GuidedTheme;
  wallpaperName: string | null;
  applied: boolean;
  safeMode: boolean;
  issues: number;
  loaded: boolean;
};

export const GUIDED_KEY = "rcord.customCss.guided";

const DB_NAME = "rcord-studio";
const DB_VERSION = 1;
const STORE = "items";
const THEMES_ID = "themes";
const WALLPAPER_ID = "wallpaper";
const FALLBACK_SURFACE = [29, 33, 42] as const;

type WallpaperRecord = { id: string; blob: Blob; name: string; type: string };
type ThemesRecord = { id: string; themes: UserTheme[] };

const state = writable<StudioState>({
  themes: [],
  guided: DEFAULT_GUIDED,
  wallpaperName: null,
  applied: false,
  safeMode: false,
  issues: 0,
  loaded: false,
});

export const studio: Readable<StudioState> = { subscribe: state.subscribe };

let wallpaperUrl: string | null = null;

function openDb(): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    const request = indexedDB.open(DB_NAME, DB_VERSION);
    request.onupgradeneeded = () => {
      if (!request.result.objectStoreNames.contains(STORE)) {
        request.result.createObjectStore(STORE, { keyPath: "id" });
      }
    };
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error ?? new Error("IndexedDB indisponible"));
  });
}

async function readItem<T>(id: string): Promise<T | null> {
  const db = await openDb();
  try {
    return await new Promise<T | null>((resolve, reject) => {
      const request = db.transaction(STORE, "readonly").objectStore(STORE).get(id);
      request.onsuccess = () => resolve((request.result as T | undefined) ?? null);
      request.onerror = () => reject(request.error ?? new Error("Lecture impossible"));
    });
  } finally {
    db.close();
  }
}

async function writeItem(value: ThemesRecord | WallpaperRecord): Promise<void> {
  const db = await openDb();
  try {
    await new Promise<void>((resolve, reject) => {
      const transaction = db.transaction(STORE, "readwrite");
      transaction.objectStore(STORE).put(value);
      transaction.oncomplete = () => resolve();
      transaction.onerror = () => reject(transaction.error ?? new Error("Écriture impossible"));
    });
  } finally {
    db.close();
  }
}

async function deleteItem(id: string): Promise<void> {
  const db = await openDb();
  try {
    await new Promise<void>((resolve, reject) => {
      const transaction = db.transaction(STORE, "readwrite");
      transaction.objectStore(STORE).delete(id);
      transaction.oncomplete = () => resolve();
      transaction.onerror = () => reject(transaction.error ?? new Error("Suppression impossible"));
    });
  } finally {
    db.close();
  }
}

function readGuided(): GuidedTheme {
  try {
    const raw = localStorage.getItem(GUIDED_KEY);
    return raw === null ? DEFAULT_GUIDED : normalizeGuided(JSON.parse(raw));
  } catch {
    return DEFAULT_GUIDED;
  }
}

function writeGuided(guided: GuidedTheme): void {
  try {
    if (guidedActive(guided)) {
      localStorage.setItem(GUIDED_KEY, JSON.stringify(guided));
    } else {
      localStorage.removeItem(GUIDED_KEY);
    }
  } catch {
    return;
  }
}

function accentVars(guided: GuidedTheme): Record<string, string> | null {
  const value = guided.accent === null ? null : parseHex(guided.accent);
  if (value === null) {
    return null;
  }
  const surface =
    parseColor(getComputedStyle(document.documentElement).getPropertyValue("--rcord-surface-main")) ??
    FALLBACK_SURFACE;
  return accentTokens(value, surface);
}

function setWallpaperStyle(blob: Blob | null): void {
  if (wallpaperUrl !== null) {
    URL.revokeObjectURL(wallpaperUrl);
    wallpaperUrl = null;
  }
  if (blob === null || safeModeOn()) {
    clearWallpaperStyle();
    return;
  }
  wallpaperUrl = URL.createObjectURL(blob);
  const root = document.documentElement;
  root.style.setProperty("--rcord-wallpaper", `url("${wallpaperUrl}")`);
  root.setAttribute("data-rcord-wallpaper", "");
}

async function wallpaperRecord(): Promise<WallpaperRecord | null> {
  try {
    return await readItem<WallpaperRecord>(WALLPAPER_ID);
  } catch {
    return null;
  }
}

export async function restoreWallpaper(): Promise<void> {
  const guided = readGuided();
  const record = guided.wallpaper ? await wallpaperRecord() : null;
  setWallpaperStyle(record?.blob ?? null);
  refreshGuard();
}

function allowed(themes: readonly UserTheme[]): UserTheme[] {
  return themes.filter((theme) => heldRevoked("theme", theme.id, theme.name, theme.origin?.sha256 ?? null) === null);
}

function apply(themes: UserTheme[], guided: GuidedTheme): { applied: boolean; issues: number } {
  const usable = allowed(themes);
  const compiled = compileThemes(guidedCss(guided, accentVars(guided)), usable);
  storeCompiledCss(compiled.css, guided.wallpaper, usable.some((theme) => theme.enabled && theme.origin !== undefined));
  const applied = applyCompiledCss(compiled.css);
  return { applied, issues: compiled.issues };
}

export const TRIAL_THEME_ID = "market-trial";

export function previewTheme(css: string | null): boolean {
  const current = get(state);
  const trial: UserTheme[] = css === null ? [] : [{ id: TRIAL_THEME_ID, name: "Essai", enabled: true, css, updatedAt: 0 }];
  if (current.safeMode) {
    return false;
  }
  return applyCompiledCss(compileThemes(guidedCss(current.guided, accentVars(current.guided)), [...allowed(current.themes), ...trial]).css);
}

export async function storedThemes(): Promise<UserTheme[]> {
  return (await readItem<ThemesRecord>(THEMES_ID))?.themes ?? [];
}

export async function loadStudio(): Promise<void> {
  const guided = readGuided();
  let themes: UserTheme[] = [];
  try {
    themes = await storedThemes();
  } catch {
    themes = [];
  }
  const record = await wallpaperRecord();
  const outcome = apply(themes, guided);
  if (guided.wallpaper) {
    setWallpaperStyle(record?.blob ?? null);
  }
  refreshGuard();
  state.set({
    themes,
    guided,
    wallpaperName: record?.name ?? null,
    applied: outcome.applied,
    safeMode: safeModeOn(),
    issues: outcome.issues,
    loaded: true,
  });
}

export async function saveThemes(themes: UserTheme[]): Promise<void> {
  await writeItem({ id: THEMES_ID, themes });
  const current = readGuided();
  const outcome = apply(themes, current);
  state.update((value) => ({ ...value, themes, applied: outcome.applied, issues: outcome.issues, safeMode: safeModeOn() }));
}

export function saveGuided(guided: GuidedTheme): void {
  const normalized = normalizeGuided(guided);
  writeGuided(normalized);
  const outcome = apply(get(state).themes, normalized);
  state.update((value) => ({ ...value, guided: normalized, applied: outcome.applied, issues: outcome.issues }));
}

export async function storeWallpaper(file: File): Promise<string | null> {
  const issue = wallpaperIssue(file);
  if (issue !== null) {
    return issue;
  }
  const head = new Uint8Array(await file.slice(0, 16).arrayBuffer());
  const sniffed = sniffWallpaper(head);
  if (sniffed === null || sniffed !== file.type) {
    return "Le contenu du fichier ne correspond pas à une image PNG, JPEG ou WebP.";
  }
  const blob = new Blob([await file.arrayBuffer()], { type: sniffed });
  await writeItem({ id: WALLPAPER_ID, blob, name: file.name.slice(0, 80), type: sniffed });
  state.update((value) => ({ ...value, wallpaperName: file.name.slice(0, 80) }));
  saveGuided({ ...get(state).guided, wallpaper: true });
  setWallpaperStyle(blob);
  refreshGuard();
  return null;
}

export async function dropWallpaper(): Promise<void> {
  await deleteItem(WALLPAPER_ID);
  state.update((value) => ({ ...value, wallpaperName: null }));
  saveGuided({ ...get(state).guided, wallpaper: false });
  setWallpaperStyle(null);
  refreshGuard();
}

export async function resumeCustomCss(): Promise<void> {
  leaveSafeMode();
  await loadStudio();
}

export function markSafeMode(on: boolean): void {
  if (on && wallpaperUrl !== null) {
    URL.revokeObjectURL(wallpaperUrl);
    wallpaperUrl = null;
  }
  state.update((value) => ({ ...value, safeMode: on, applied: on ? false : value.applied }));
}

export function exportTheme(theme: UserTheme, fileName: string): void {
  saveBlob(new Blob([theme.css], { type: "text/css;charset=utf-8" }), fileName);
}

export function newThemeId(): string {
  const bytes = new Uint8Array(8);
  crypto.getRandomValues(bytes);
  return Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
}
