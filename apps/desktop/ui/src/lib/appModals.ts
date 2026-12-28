import type { ChannelKind, Id } from "./api";
import type { UserSection } from "./settingsTree";

export type NotificationTarget = { scope: "guild" | "channel"; id: Id };

export type AccountTab = UserSection;

export type GuildSection = "overview" | "boosts" | "profile" | "applications";

export type PrivacyView = { serverUrl: string; returnTab: AccountTab | null };

export type ChannelDraft = { parentId: Id | null; kind: ChannelKind };
