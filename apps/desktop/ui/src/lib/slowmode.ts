import { get, writable } from "svelte/store";

export const slowmodeUntil = writable<Record<string, number>>({});

export function holdSlowmode(channelId: string, seconds: number): void {
  if (seconds > 0) {
    slowmodeUntil.update((held) => ({ ...held, [channelId]: Date.now() + seconds * 1000 }));
  }
}

export function slowmodeHeld(channelId: string | null): boolean {
  return channelId !== null && (get(slowmodeUntil)[channelId] ?? 0) > Date.now();
}

export function slowmodeLeft(channelId: string): number {
  return Math.max(0, Math.ceil(((get(slowmodeUntil)[channelId] ?? 0) - Date.now()) / 1000));
}
