import { writable } from "svelte/store";
import type { Id } from "./api";

export type FullProfileTab = "about" | "activity" | "guilds" | "friends";

export type FullProfileTarget = {
  userId: Id;
  guildId: Id | null;
  focus: "nickname" | "note" | null;
  tab?: FullProfileTab | null;
};

export const fullProfile = writable<FullProfileTarget | null>(null);

export const accountSwitcher = writable(false);

export function openFullProfile(
  userId: Id,
  guildId: Id | null = null,
  focus: FullProfileTarget["focus"] = null,
  tab: FullProfileTab | null = null,
): void {
  fullProfile.set({ userId, guildId, focus, tab });
}

export function closeFullProfile(): void {
  fullProfile.set(null);
}
