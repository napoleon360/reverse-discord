import { SERVED_ORIGIN, getBaseUrl } from "./api";

export type LookKey =
  | "rcord.appearance"
  | "rcord.display"
  | "rcord.avatarMotion"
  | "rcord.appIcon"
  | "rcord.typingIndicator"
  | "rcord.profileLook"
  | "rcord.customCss.compiled"
  | "rcord.customCss.version"
  | "rcord.customCss.wallpaper"
  | "rcord.customCss.guided"
  | "rcord.customCss.mods"
  | "rcord.customCss.revision"
  | "rcord.mods.soundPacks"
  | "rcord.mods.revision"
  | "rcord.plugins.on"
  | "rcord.plugins.revision"
  | "rcord.plugins.run"
  | "rcord.market.installed"
  | "rcord.market.view"
  | "rcord.cameraBackdrop"
  | "rcord.chess.prefs"
  | "rcord.poker.prefs"
  | `mod_kv:${string}`;

export const LOOKS_KEY = "rcord.looks";
export const CLEAR_KEY = "rcord.looks.clear";

const watchers = new Map<() => void, boolean>();
export let lookTurn = 0;
let owner: string | null = null;
let confirmed = false;
let opened: string | null = null;
let shut: string | null = null;

export function recall(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

export function remember(key: string, value: string | null): boolean {
  try {
    if (value === null) {
      localStorage.removeItem(key);
    } else {
      localStorage.setItem(key, value);
    }
    return true;
  } catch {
    return false;
  }
}

export function ownerOf(id: string, server = getBaseUrl() || window.location.origin): string {
  return `${server}|${id}`;
}

export function lookOwner(): string | null {
  return owner;
}

export function lookConfirmed(): boolean {
  return confirmed;
}

export function lookOpen(at: string | null): boolean {
  return at !== null && at !== shut && (at === opened || recall(LOOKS_KEY)?.[0] === "1");
}

export function openLook(at: string): void {
  opened = at;
}

export function shutLook(at: string | null): void {
  shut = at;
}

export function ownName(name: string, at = owner): string {
  return `${name}@${at}`;
}

export function readOwn(key: LookKey, at = owner): string | null {
  return at === null ? null : recall(ownName(key, at));
}

export function writeOwn(key: LookKey, value: string | null, at = owner): boolean {
  return lookOpen(at) && remember(ownName(key, at), value);
}

export function onLook(run: () => void, always = false): void {
  watchers.set(run, always);
}

export function wearLook(next: string | null, again = false): void {
  const turned = again || next !== owner;
  if (turned || confirmed !== (next !== null)) {
    lookTurn += turned ? 1 : 0;
    owner = next;
    confirmed = next !== null;
    watchers.forEach((always, run) => (turned || always) && run());
  }
}

export function bootLook(): void {
  const server = SERVED_ORIGIN ?? recall("rcord.baseUrl");
  const id = recall("rcord.activeAccount");
  if (recall("rcord.token") !== null && server !== null && id !== null) {
    owner = ownerOf(id, server);
  }
}
