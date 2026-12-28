export const HIDE_MUTED_KEY = "rcord.hideMuted";

export type GuildMenuAction =
  | "invite"
  | "settings"
  | "boosts"
  | "create-channel"
  | "create-category"
  | "create-event"
  | "notifications"
  | "privacy"
  | "channels-roles"
  | "guide"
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

export function channelShown(channel: ChannelVisibility): boolean {
  if (!channel.hideMuted || (channel.kind !== "text" && channel.kind !== "forum" && channel.kind !== "media") || !channel.muted) {
    return true;
  }
  return channel.mentions > 0 || channel.active;
}
