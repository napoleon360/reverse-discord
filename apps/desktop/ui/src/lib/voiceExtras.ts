import { writable } from "svelte/store";
import { NORMALIZE_KEY, readNormalizePrefs, toggleNormalized } from "./normalizePrefs";
import type { NormalizePrefs } from "./normalizePrefs";
import { REPLAY_PREFS_KEY, patchReplayPrefs, readReplayPrefs, writtenReplayPrefs } from "./replayPrefs";
import type { ReplayPrefs } from "./replayPrefs";

function stored(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

function keep(key: string, value: unknown): void {
  try {
    localStorage.setItem(key, JSON.stringify(value));
  } catch {
    return;
  }
}

export const replayPrefs = writable<ReplayPrefs>(readReplayPrefs(stored(REPLAY_PREFS_KEY)));

export const normalizePrefs = writable<NormalizePrefs>(readNormalizePrefs(stored(NORMALIZE_KEY)));

export function setReplayPrefs(patch: Parameters<typeof patchReplayPrefs>[1]): void {
  replayPrefs.update((current) => {
    const next = patchReplayPrefs(current, patch);
    keep(REPLAY_PREFS_KEY, writtenReplayPrefs(next));
    return next;
  });
}

export function setNormalizeAll(all: boolean): void {
  normalizePrefs.update((current) => {
    const next = { ...current, all };
    keep(NORMALIZE_KEY, next);
    return next;
  });
}

export function toggleUserNormalized(userId: string): void {
  normalizePrefs.update((current) => {
    const next = toggleNormalized(current, userId);
    keep(NORMALIZE_KEY, next);
    return next;
  });
}
