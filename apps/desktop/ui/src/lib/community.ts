import { asked } from "./admission";
import type { Outcome } from "./admission";
import { getBaseUrl, idSegment, request } from "./api";
import type { Id } from "./api";

export type SlotLimits = { emojis: number; stickers: number; sounds: number };

export type OwnBoosts = {
  placed: number;
  available: number;
  per_user: number;
  movable_at: number | null;
  next_at: number | null;
  account_ready_at: number | null;
};

export type GuildBoosts = {
  guild_id: Id;
  count: number;
  tier: number;
  everything_open: boolean;
  thresholds: number[];
  tiers: SlotLimits[];
  limits: SlotLimits;
  used: SlotLimits;
  own: OwnBoosts;
};

export type PublicChannel = {
  channel_id: Id;
  open: boolean;
  public_since?: number;
  obstacle?: "private" | "age_limited";
};

export type PublicWeb = {
  guild_id: Id;
  available: boolean;
  enabled: boolean;
  slug: string;
  invited: boolean;
  channels: PublicChannel[];
  concealed: number;
  updated_at: number | null;
};

export type PublicName = { guild_id: Id; shown: boolean; name: string; sheltered: boolean };

const CHANGED =
  "Quelqu'un d'autre a modifié ces réglages depuis que vous les avez ouverts. Rien n'a été changé : la liste vient d'être relue, recommencez si c'est toujours utile.";

const REFUSALS: Readonly<Record<number, string>> = {
  40035: "Vous êtes en exclusion temporaire : ces réglages vous sont fermés jusqu'à la fin.",
  40183: CHANGED,
  40184: "Votre compte est trop récent pour soutenir un serveur.",
  40185: "Vous n'avez plus de soutien disponible pour ce serveur.",
  40186: "Les pages publiques sont fermées sur cette instance ou sur ce serveur.",
  40187: "Seul un salon textuel visible par tout le monde, sans limite d'âge, peut être public sur le web.",
  40188: "Un compte protégé paraît toujours sous le nom « Membre ».",
};

export function guildBoosts(guildId: Id): Promise<Outcome<GuildBoosts>> {
  return asked(() => request<GuildBoosts>("GET", `/guilds/${idSegment(guildId)}/boosts`), REFUSALS);
}

export function placeBoosts(guildId: Id, slots: number): Promise<Outcome<GuildBoosts>> {
  return asked(() => request<GuildBoosts>("PUT", `/guilds/${idSegment(guildId)}/boosts`, { slots }), REFUSALS);
}

export function publicWeb(guildId: Id): Promise<Outcome<PublicWeb>> {
  return asked(() => request<PublicWeb>("GET", `/guilds/${idSegment(guildId)}/public-web`), REFUSALS);
}

export function allowPublicWeb(known: PublicWeb, enabled: boolean): Promise<Outcome<PublicWeb>> {
  return asked(
    () => request<PublicWeb>("PUT", `/guilds/${idSegment(known.guild_id)}/public-web`, { enabled, updated_at: known.updated_at }),
    REFUSALS,
  );
}

export function openPublicChannel(known: PublicWeb, channelId: Id, open: boolean): Promise<Outcome<PublicWeb>> {
  return asked(
    () =>
      request<PublicWeb>("PUT", `/guilds/${idSegment(known.guild_id)}/public-web/channels/${idSegment(channelId)}`, {
        open,
        updated_at: known.updated_at,
      }),
    REFUSALS,
  );
}

export function publicName(guildId: Id): Promise<Outcome<PublicName>> {
  return asked(() => request<PublicName>("GET", `/guilds/${idSegment(guildId)}/public-web/name`), REFUSALS);
}

export function showPublicName(guildId: Id, shown: boolean): Promise<Outcome<PublicName>> {
  return asked(() => request<PublicName>("PUT", `/guilds/${idSegment(guildId)}/public-web/name`, { shown }), REFUSALS);
}

export function publicAddress(slug: string, channelId: Id, origin: string = getBaseUrl()): string {
  const base = origin.replace(/\/+$/, "") || (typeof location === "undefined" ? "" : location.origin);
  return `${base}/public/g/${encodeURIComponent(slug)}/c/${idSegment(channelId)}`;
}

export function boostsLabel(count: number): string {
  return `${count} soutien${count > 1 ? "s" : ""}`;
}

export type Progress = { share: number; next: number | null; missing: number };

export function boostProgress(boosts: Pick<GuildBoosts, "count" | "tier" | "thresholds" | "everything_open">): Progress {
  const next = boosts.everything_open ? null : (boosts.thresholds[boosts.tier] ?? null);
  if (next === null) {
    return { share: 1, next: null, missing: 0 };
  }
  const start = boosts.tier === 0 ? 0 : boosts.thresholds[boosts.tier - 1];
  return { share: Math.min(Math.max((boosts.count - start) / (next - start), 0), 1), next, missing: next - boosts.count };
}

export function gainOf(boosts: GuildBoosts, tier: number): string {
  const limits = boosts.tiers[tier];
  return `${limits.emojis} emojis, ${limits.stickers} autocollants, ${limits.sounds} sons`;
}
