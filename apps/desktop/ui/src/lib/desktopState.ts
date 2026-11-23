import { writable } from "svelte/store";
import type { UserActivity } from "./richPresence";

export type ShortcutReport = { pushToTalk: string | null; toggleMute: string | null; toggleDeafen: string | null };

export const desktopShortcuts = writable<ShortcutReport>({ pushToTalk: null, toggleMute: null, toggleDeafen: null });

export type GameSeen = { name: string; executable: string; startedAt: number };

export type MediaSeen = {
  app: string;
  icon: string;
  title: string;
  artist: string | null;
  album: string | null;
  playing: boolean;
  video: boolean;
  startedAt: number | null;
  endsAt: number | null;
};

export type ActivityReport = {
  game: GameSeen | null;
  media: MediaSeen | null;
  session: string | null;
  activities: UserActivity[];
};

export const EMPTY_REPORT: ActivityReport = { game: null, media: null, session: null, activities: [] };

export const detectedActivity = writable<ActivityReport>(EMPTY_REPORT);

export const gameSessionState = writable<{ game: string; summary: string[] } | null>(null);
