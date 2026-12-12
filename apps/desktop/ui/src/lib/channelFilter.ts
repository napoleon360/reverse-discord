export const HIDE_MUTED_KEY = "rcord.hideMuted";

const GUILD_ID = /^\d{1,20}$/;
const GUILDS_MAX = 200;

export type GuildMenuAction =
  | "invite"
  | "settings"
  | "create-channel"
  | "create-category"
  | "create-event"
  | "notifications"
  | "privacy"
  | "channels-roles"
  | "profile"
  | "hide-muted"
  | "copy-id"
  | "official-config"
  | "leave";

export type ChannelVisibility = {
  kind: string;
  muted: boolean;
  mentions: number;
  active: boolean;
  hideMuted: boolean;
};

export function readHideMuted(stored: string | null): string[] {
  if (stored === null) {
    return [];
  }
  try {
    const parsed: unknown = JSON.parse(stored);
    if (!Array.isArray(parsed)) {
      return [];
    }
    const listed = parsed.filter((entry): entry is string => typeof entry === "string" && GUILD_ID.test(entry));
    return [...new Set(listed)].slice(-GUILDS_MAX);
  } catch {
    return [];
  }
}

export function withHideMuted(guildIds: readonly string[], guildId: string, hidden: boolean): string[] {
  const others = guildIds.filter((entry) => entry !== guildId);
  if (!hidden || !GUILD_ID.test(guildId)) {
    return others;
  }
  return [...others, guildId].slice(-GUILDS_MAX);
}

export function channelShown(channel: ChannelVisibility): boolean {
  if (!channel.hideMuted || (channel.kind !== "text" && channel.kind !== "forum" && channel.kind !== "media") || !channel.muted) {
    return true;
  }
  return channel.mentions > 0 || channel.active;
}
