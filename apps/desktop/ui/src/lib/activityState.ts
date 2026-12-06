import { writable } from "svelte/store";
import type { Id } from "./api";

export type ActivityRole = "player" | "spectator";
export type ActivityPhase = "lobby" | "playing" | "finished";

export type ActivitySeat = {
  user_id: Id;
  role: ActivityRole;
  ready?: boolean;
  connected?: boolean;
  joined_at: number;
};

export type ActivitySession = {
  session_id: Id;
  activity_id: string;
  name: string;
  channel_id: Id;
  guild_id?: Id | null;
  host_id: Id;
  state: ActivityPhase;
  participants: ActivitySeat[];
  max_players: number;
  settings?: Record<string, unknown>;
  shared_state?: Record<string, unknown>;
  seq: number;
  created_at: number;
};

export type ActivitySummary = {
  session_id: Id;
  activity_id: string;
  name: string;
  channel_id: Id;
  guild_id?: Id | null;
  host_id: Id;
  state: ActivityPhase;
  players: number;
  spectators: number;
  max_players: number;
};

export type ActivityPlace = {
  channelId: Id;
  guildId: Id | null;
  title: string;
  voice: boolean;
};

export const ACTIVITY_CARDS_MAX = 3;

const LINK = /rcord:\/\/activity\/(\d{1,20})(?![\w/])/g;
const GAME_LINK = /rcord:\/\/game\/(\d{1,20})(?![\w/])/g;
const HIDDEN = /```[\s\S]*?```|`[^`\n]+`|\|\|[\s\S]+?\|\|/g;

export const activityLauncher = writable<ActivityPlace | null>(null);
export const activityStage = writable<Id | null>(null);
export const activityStageLayout = writable<"focused" | "pip">("focused");
export const activitySessions = writable<Record<Id, ActivitySession>>({});
export const channelActivities = writable<Record<Id, ActivitySummary[]>>({});

export function activityIdsIn(content: string): Id[] {
  if (!content.includes("rcord://activity/")) {
    return [];
  }
  const found: Id[] = [];
  for (const match of content.replace(HIDDEN, " ").matchAll(LINK)) {
    const id = match[1];
    if (id !== undefined && !found.includes(id) && found.length < ACTIVITY_CARDS_MAX) {
      found.push(id);
    }
  }
  return found;
}

export function activityLinkOnly(content: string): boolean {
  return /^rcord:\/\/(?:activity|game)\/\d{1,20}$/.test(content.trim());
}

export function gameResultIdsIn(content: string): Id[] {
  if (!content.includes("rcord://game/")) {
    return [];
  }
  const found: Id[] = [];
  for (const match of content.replace(HIDDEN, " ").matchAll(GAME_LINK)) {
    const id = match[1];
    if (id !== undefined && !found.includes(id) && found.length < ACTIVITY_CARDS_MAX) {
      found.push(id);
    }
  }
  return found;
}

export function activityLinkOf(url: string): Id | null {
  return /^rcord:\/\/activity\/(\d{1,20})\/?$/.exec(url.trim())?.[1] ?? null;
}
