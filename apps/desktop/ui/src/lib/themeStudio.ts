import { get, writable, type Readable } from "svelte/store";
import { accentTokens, parseColor, parseHex } from "./accent";
import {
  DEFAULT_GUIDED,
  compileThemes,
  guidedActive,
  guidedCss,
  normalizeGuided,
  removeTheme,
  sniffWallpaper,
  wallpaperIssue,
} from "./customTheme";
import type { GuidedTheme, ThemeOutcome, UserTheme } from "./customTheme";
import { saveBlob } from "./download";
import { lookConfirmed, lookOwner, onLook, readOwn, writeOwn } from "./look";
import { forgetLocalInstall, heldRevoked, revokedHash, wearsRevoked } from "./mods/marketRegistry";
import type { WornMod } from "./mods/marketRegistry";
import type { VerifiedMod } from "./mods/modFormat";
import { openOwn } from "./ownDatabase";
import {
  applyCompiledCss,
  COMPILED_VERSION_KEY,
  clearWallpaperStyle,
  leaveSafeMode,
  refreshGuard,
  safeModeOn,
  storeCompiledCss,
} from "./safeMode";

export type StudioState = {
  themes: UserTheme[];
  guided: GuidedTheme;
  trial: VerifiedMod | null;
  wallpaperName: string | null;
  applied: boolean;
  safeMode: boolean;
  issues: number;
  loaded: boolean;
};

export const GUIDED_KEY = "rcord.customCss.guided";
export const GUIDED_UNSAVED =
  "Réglage appliqué, mais pas enregistré : l'espace de stockage du navigateur est peut-être plein. Il sera perdu au prochain chargement de la page.";

const STORE = "items";
const THEMES_ID = "themes";
const WALLPAPER_ID = "wallpaper";
const TRIAL_THEME_ID = "market-trial";
const REVISION_KEY = "rcord.customCss.revision";
const FALLBACK_SURFACE = [29, 33, 42] as const;

type WallpaperRecord = { id: string; blob: Blob; name: string; type: string };
type ThemesRecord = { id: string; themes: UserTheme[] };
type ThemeChange = (themes: UserTheme[]) => UserTheme[] | ThemeOutcome;

const EMPTY: StudioState = {
  themes: [],
  guided: DEFAULT_GUIDED,
  trial: null,
  wallpaperName: null,
  applied: false,
  safeMode: false,
  issues: 0,
  loaded: false,
};

const state = writable<StudioState>(EMPTY);

export const studio: Readable<StudioState> = { subscribe: state.subscribe };

let wallpaperUrl: string | null = null;
let worn: WornMod[] = [];
let changes = 0;
let revision: string | null = null;
let guidedUnsaved = false;

function openDb(): Promise<IDBDatabase> {
  return openOwn("rcord-studio", [[STORE, "id"]]);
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

function storedRevision(): string | null {
  return readOwn(REVISION_KEY);
}

function markRevision(at: string | null): string | null {
  writeOwn(REVISION_KEY, newThemeId(), at);
  if (at !== lookOwner()) {
    writeOwn(COMPILED_VERSION_KEY, null, at);
  }
  return readOwn(REVISION_KEY, at);
}

async function rewriteThemes(change: ThemeChange): Promise<{ outcome: ThemeOutcome; mark: string | null }> {
  const at = lookOwner();
  const db = await openDb();
  try {
    return await new Promise((resolve, reject) => {
      const transaction = db.transaction(STORE, "readwrite");
      const items = transaction.objectStore(STORE);
      const request = items.get(THEMES_ID);
      let outcome: ThemeOutcome = { ok: true, themes: [] };
      let mark: string | null = null;
      request.onsuccess = () => {
        const changed = change((request.result as ThemesRecord | undefined)?.themes ?? []);
        outcome = Array.isArray(changed) ? { ok: true, themes: changed } : changed;
        if (outcome.ok) {
          items.put({ id: THEMES_ID, themes: outcome.themes });
          mark = markRevision(at);
        }
      };
      transaction.oncomplete = () => resolve({ outcome, mark });
      transaction.onerror = () => reject(transaction.error ?? new Error("Écriture impossible"));
      transaction.onabort = () => reject(transaction.error ?? new Error("Écriture interrompue"));
    });
  } finally {
    db.close();
  }
}

async function writeItem(value: WallpaperRecord): Promise<void> {
  const db = await openDb();
  try {
    await new Promise<void>((resolve, reject) => {
      const transaction = db.transaction(STORE, "readwrite");
      transaction.objectStore(STORE).put(value);
      transaction.oncomplete = () => resolve();
      transaction.onabort = () => reject(transaction.error ?? new Error("Écriture interrompue"));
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
      transaction.onabort = () => reject(transaction.error ?? new Error("Suppression interrompue"));
    });
  } finally {
    db.close();
  }
}

function readGuided(): GuidedTheme {
  try {
    const raw = readOwn(GUIDED_KEY);
    return raw === null ? DEFAULT_GUIDED : normalizeGuided(JSON.parse(raw));
  } catch {
    return DEFAULT_GUIDED;
  }
}

function writeGuided(guided: GuidedTheme): void {
  guidedUnsaved = !writeOwn(GUIDED_KEY, guidedActive(guided) ? JSON.stringify(guided) : null);
}

function currentGuided(): GuidedTheme {
  return guidedUnsaved ? get(state).guided : readGuided();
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
  if (blob === null || safeModeOn() || !lookConfirmed()) {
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
  const at = lookOwner();
  const guided = readGuided();
  const record = guided.wallpaper ? await wallpaperRecord() : null;
  if (at !== lookOwner()) {
    return;
  }
  setWallpaperStyle(record?.blob ?? null);
  refreshGuard();
}

function allowed(themes: readonly UserTheme[]): UserTheme[] {
  return themes.filter((theme) => heldRevoked("theme", theme.id, theme.name, theme.origin?.sha256 ?? null) === null);
}

function trialTheme(mod: VerifiedMod): UserTheme {
  return { id: TRIAL_THEME_ID, name: "Essai", enabled: true, css: mod.styles.map((style) => style.css).join("\n"), updatedAt: 0 };
}

function wear(change: Partial<StudioState> = {}): boolean {
  const next = { ...get(state), guided: currentGuided(), ...change };
  const guidedText = guidedCss(next.guided, accentVars(next.guided));
  const usable = allowed(next.themes);
  const mods = usable.filter((theme) => theme.enabled && theme.origin !== undefined);
  const trial = next.trial === null || revokedHash(next.trial.sha256) || safeModeOn() ? null : next.trial;
  const compiled = compileThemes(guidedText, usable);
  if (next.loaded) {
    storeCompiledCss(compiled.css, next.guided.wallpaper, mods.length > 0, storedRevision() === revision);
  }
  worn = [
    ...mods.map((theme) => ({ id: theme.id, sha256: theme.origin?.sha256 ?? null })),
    ...(trial === null ? [] : [{ id: TRIAL_THEME_ID, sha256: trial.sha256 }]),
  ];
  const applied = applyCompiledCss(trial === null ? compiled.css : compileThemes(guidedText, [...usable, trialTheme(trial)]).css);
  state.set({ ...next, trial, applied, issues: compiled.issues, safeMode: safeModeOn() });
  return applied;
}

export function startTrial(mod: VerifiedMod): "worn" | "revoked" | "refused" {
  if (revokedHash(mod.sha256)) {
    return "revoked";
  }
  if (safeModeOn()) {
    return "refused";
  }
  if (wear({ trial: mod })) {
    return "worn";
  }
  wear({ trial: null });
  return "refused";
}

export function endTrial(): void {
  if (get(state).trial !== null) {
    wear({ trial: null });
  }
}

export async function storedThemes(): Promise<UserTheme[]> {
  return (await readItem<ThemesRecord>(THEMES_ID))?.themes ?? [];
}

export async function loadStudio(): Promise<void> {
  const before = changes;
  const who = lookOwner();
  const at = storedRevision();
  const read = await storedThemes().catch(() => null);
  const record = await wallpaperRecord();
  if (who !== lookOwner()) {
    return;
  }
  const stored = changes === before ? read : null;
  if (stored !== null) {
    revision = at;
  }
  const guided = currentGuided();
  const current = get(state);
  wear({
    themes: stored ?? current.themes,
    guided,
    wallpaperName: record?.name ?? null,
    loaded: read !== null || current.loaded,
  });
  if (guided.wallpaper) {
    setWallpaperStyle(record?.blob ?? null);
  }
  refreshGuard();
}

export async function changeThemes(change: ThemeChange): Promise<string | null> {
  const at = lookOwner();
  const { outcome, mark } = await rewriteThemes(change);
  if (!outcome.ok) {
    return outcome.error;
  }
  if (at !== lookOwner()) {
    return null;
  }
  changes += 1;
  revision = mark;
  wear({ themes: outcome.themes, loaded: true });
  return null;
}

export async function deleteTheme(id: string): Promise<void> {
  await changeThemes((themes) => removeTheme(themes, id));
  forgetLocalInstall("theme", id);
}

export async function dropRevoked(bare: boolean): Promise<void> {
  if (!get(state).loaded) {
    await loadStudio();
  } else if (bare || wearsRevoked("theme", worn)) {
    wear();
  }
}

export function patchGuided(patch: Partial<GuidedTheme>): boolean {
  const guided = normalizeGuided({ ...currentGuided(), ...patch });
  writeGuided(guided);
  wear({ guided });
  return !guidedUnsaved;
}

export function resetGuided(): boolean {
  return patchGuided({ ...DEFAULT_GUIDED, wallpaper: currentGuided().wallpaper });
}

export async function storeWallpaper(file: File): Promise<string | null> {
  const at = lookOwner();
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
  if (at !== lookOwner()) {
    return null;
  }
  await writeItem({ id: WALLPAPER_ID, blob, name: file.name.slice(0, 80), type: sniffed });
  if (at !== lookOwner()) {
    return null;
  }
  state.update((value) => ({ ...value, wallpaperName: file.name.slice(0, 80) }));
  const saved = patchGuided({ wallpaper: true });
  setWallpaperStyle(blob);
  refreshGuard();
  return saved ? null : GUIDED_UNSAVED;
}

export async function dropWallpaper(): Promise<void> {
  const at = lookOwner();
  await deleteItem(WALLPAPER_ID);
  if (at !== lookOwner()) {
    return;
  }
  state.update((value) => ({ ...value, wallpaperName: null }));
  patchGuided({ wallpaper: false });
  setWallpaperStyle(null);
  refreshGuard();
}

onLook(() => {
  changes += 1;
  worn = [];
  revision = null;
  guidedUnsaved = false;
  setWallpaperStyle(null);
  state.set({ ...EMPTY, safeMode: safeModeOn() });
});

export async function resumeCustomCss(): Promise<void> {
  leaveSafeMode();
  await loadStudio();
}

export function markSafeMode(on: boolean): void {
  if (on && wallpaperUrl !== null) {
    URL.revokeObjectURL(wallpaperUrl);
    wallpaperUrl = null;
  }
  state.update((value) => ({ ...value, safeMode: on, applied: on ? false : value.applied, trial: on ? null : value.trial }));
}

export function exportTheme(theme: UserTheme, fileName: string): void {
  saveBlob(new Blob([theme.css], { type: "text/css;charset=utf-8" }), fileName);
}

export function newThemeId(): string {
  const bytes = new Uint8Array(8);
  crypto.getRandomValues(bytes);
  return Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
}
