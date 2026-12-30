import { idSegment, request } from "./api";
import type { Guild, Id, User } from "./api";
import type { AiPause, LeaveFailureReason, SummaryState } from "./socialText";

export type ChannelSummary = {
  id: Id;
  guild_id: Id;
  channel_id: Id;
  topic: string;
  summary: string;
  first_message_id: Id;
  last_message_id: Id;
  message_count: number;
  participant_count: number;
  model: string;
  created_at: number;
  started_at: number;
  ended_at: number;
  reported?: boolean;
  report_count?: number;
};

export type ChannelSummaries = {
  state: SummaryState;
  ai_pause?: AiPause;
  topics: ChannelSummary[];
  has_more: boolean;
  moderator: boolean;
  window_minutes: number;
  burst_messages: number;
};

export type GuildSummarySettings = { guild_id: Id; enabled: boolean; adult_rooms: boolean; updated_at: number };

export type SummaryQuery = { before?: Id; after?: Id; limit?: number };

export type ReportOutcome = { withdrawn: boolean; reports: number };

export type InactiveGroup = {
  id: Id;
  name: string | null;
  icon_url: string | null;
  owner_id: Id | null;
  recipients: User[];
  last_activity_at: number;
};

export type InactiveGroups = { days: number; groups: InactiveGroup[]; group_count: number };

export type LeaveGroupsResult = { left: Id[]; failed: { id: Id; reason: LeaveFailureReason }[] };

export const SUMMARY_PAGE = 10;

export function channelSummaries(channelId: Id, query: SummaryQuery = {}): Promise<ChannelSummaries> {
  const params = new URLSearchParams();
  if (query.before !== undefined) {
    params.set("before", idSegment(query.before));
  }
  if (query.after !== undefined) {
    params.set("after", idSegment(query.after));
  }
  params.set("limit", String(query.limit ?? SUMMARY_PAGE));
  return request<ChannelSummaries>("GET", `/channels/${idSegment(channelId)}/summaries?${params.toString()}`);
}

export function reportSummary(channelId: Id, summaryId: Id): Promise<ReportOutcome> {
  return request<ReportOutcome>(
    "POST",
    `/channels/${idSegment(channelId)}/summaries/${idSegment(summaryId)}/report`,
    {},
  );
}

export function withdrawSummary(channelId: Id, summaryId: Id): Promise<void> {
  return request<void>("DELETE", `/channels/${idSegment(channelId)}/summaries/${idSegment(summaryId)}`);
}

export function setGuildSummaries(guildId: Id, enabled: boolean): Promise<Guild> {
  return request<Guild>("PATCH", `/guilds/${idSegment(guildId)}/summaries`, { enabled });
}

export function guildSummarySettings(guildId: Id): Promise<GuildSummarySettings> {
  return request<GuildSummarySettings>("GET", `/guilds/${idSegment(guildId)}/summaries`);
}

export function setAdultSummaries(guildId: Id, adultRooms: boolean, readAt: number): Promise<GuildSummarySettings> {
  return request<GuildSummarySettings>("PUT", `/guilds/${idSegment(guildId)}/summaries`, { adult_rooms: adultRooms, updated_at: readAt });
}

export function inactiveGroups(days: number): Promise<InactiveGroups> {
  return request<InactiveGroups>("GET", `/users/@me/inactive-groups?days=${days}`);
}

export function leaveGroups(groupIds: Id[], silent: boolean): Promise<LeaveGroupsResult> {
  return request<LeaveGroupsResult>("POST", "/users/@me/groups/leave", {
    group_ids: groupIds.map(idSegment),
    silent,
  });
}
