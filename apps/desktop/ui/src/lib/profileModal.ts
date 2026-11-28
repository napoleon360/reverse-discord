import { writable } from "svelte/store";
import type { Id } from "./api";

export type FullProfileTarget = { userId: Id; guildId: Id | null; focus: "nickname" | "note" | null };

export const fullProfile = writable<FullProfileTarget | null>(null);

export const accountSwitcher = writable(false);

export function openFullProfile(
  userId: Id,
  guildId: Id | null = null,
  focus: FullProfileTarget["focus"] = null,
): void {
  fullProfile.set({ userId, guildId, focus });
}

export function closeFullProfile(): void {
  fullProfile.set(null);
}
