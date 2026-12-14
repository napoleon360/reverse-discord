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

export type LauncherContext = {
  voice: { connected: boolean; guildId: Id | null; channelId: Id | null };
  channels: ReadonlyArray<{ id: Id; name: string }>;
};

export function composerPlace(context: LauncherContext, channelId: Id, guildId: Id | null, title: string): ActivityPlace {
  const { voice } = context;
  if (voice.connected && voice.channelId !== null) {
    if (guildId !== null && voice.guildId === guildId) {
      const room = context.channels.find((entry) => entry.id === voice.channelId);
      return { channelId: voice.channelId, guildId, title: room?.name ?? "votre salon vocal", voice: true };
    }
    if (guildId === null && voice.channelId === channelId) {
      return { channelId, guildId: null, title, voice: true };
    }
  }
  return { channelId, guildId, title, voice: false };
}

export const ACTIVITY_CARDS_MAX = 3;

const HIDDEN = /```[\s\S]*?```|`[^`\n]+`|\|\|[\s\S]+?\|\|/g;

export const activityLauncher = writable<ActivityPlace | null>(null);
export const activityStage = writable<Id | null>(null);
export const activityStageLayout = writable<"focused" | "pip">("focused");
export const activitySessions = writable<Record<Id, ActivitySession>>({});
export const channelActivities = writable<Record<Id, ActivitySummary[]>>({});

function linkedIds(content: string, kind: string): Id[] {
  if (!content.includes(`rcord://${kind}/`)) {
    return [];
  }
  const found: Id[] = [];
  for (const match of content.replace(HIDDEN, " ").matchAll(new RegExp(`rcord:\\/\\/${kind}\\/(\\d{1,20})(?![\\w/])`, "g"))) {
    const id = match[1];
    if (id !== undefined && !found.includes(id) && found.length < ACTIVITY_CARDS_MAX) {
      found.push(id);
    }
  }
  return found;
}

export function activityIdsIn(content: string): Id[] {
  return linkedIds(content, "activity");
}

export function activityLinkOnly(content: string): boolean {
  return /^rcord:\/\/(?:activity|game|review)\/\d{1,20}$/.test(content.trim());
}

export function gameResultIdsIn(content: string): Id[] {
  return linkedIds(content, "game");
}

export function reviewIdsIn(content: string): Id[] {
  return linkedIds(content, "review");
}

export type InviteRules = { codesIn: (text: string) => string[]; codeOf: (url: string) => string | null };

export type MessageLoads<Link extends { url: string }> = {
  invites: string[];
  activities: Id[];
  results: Id[];
  reviews: Id[];
  previews: Link[];
  remote: boolean;
};

const SEALED: MessageLoads<never> = { invites: [], activities: [], results: [], reviews: [], previews: [], remote: false };

export function messageLoads<Link extends { url: string }>(
  content: string,
  links: readonly Link[],
  spoilers: number,
  secret: boolean,
  invite: InviteRules,
): MessageLoads<Link> {
  if (secret) {
    return SEALED;
  }
  const invites = invite.codesIn(content);
  return {
    invites,
    activities: activityIdsIn(content),
    results: gameResultIdsIn(content),
    reviews: reviewIdsIn(content),
    previews: spoilers > 0 ? [] : links.filter((link) => invites.length === 0 || invite.codeOf(link.url) === null),
    remote: true,
  };
}

export type ChessReviewTarget = { kind: "review"; resultId: Id; ply: number | null } | { kind: "exercises" };

const REVIEW_KEY = "rcord.chess.review";

function storedReview(): ChessReviewTarget | null {
  try {
    const raw = JSON.parse(sessionStorage.getItem(REVIEW_KEY) ?? "null") as Record<string, unknown> | null;
    if (raw?.kind === "exercises") {
      return { kind: "exercises" };
    }
    return raw?.kind === "review" && typeof raw.resultId === "string" && /^\d{1,20}$/.test(raw.resultId)
      ? { kind: "review", resultId: raw.resultId, ply: typeof raw.ply === "number" ? raw.ply : null }
      : null;
  } catch {
    return null;
  }
}

export const chessReview = writable<ChessReviewTarget | null>(storedReview());

chessReview.subscribe((target) => {
  try {
    if (target === null) {
      sessionStorage.removeItem(REVIEW_KEY);
    } else {
      sessionStorage.setItem(REVIEW_KEY, JSON.stringify(target));
    }
  } catch {
    return;
  }
});

export function activityLinkOf(url: string): Id | null {
  return /^rcord:\/\/activity\/(\d{1,20})\/?$/.exec(url.trim())?.[1] ?? null;
}
