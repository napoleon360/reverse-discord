import { idSegment, request } from "./api";
import type { Guild, Id } from "./api";
import type { GithubFeed } from "./feedSources";
import { templateFileName } from "./templatePreview";

export type FeedKind = "rss" | "github_releases" | "github_commits";

export type ChannelFeed = {
  id: Id;
  guild_id: Id;
  channel_id: Id;
  kind: FeedKind;
  source_url: string;
  normalized_url: string;
  title: string;
  last_checked_at?: number | null;
  last_error?: string | null;
  error_count: number;
  disabled: boolean;
  created_at: number;
};

export type FeedCheck = { posted: number; not_modified: boolean };

export function exportTemplate(guildId: Id): Promise<Record<string, unknown>> {
  return request<Record<string, unknown>>("GET", `/guilds/${idSegment(guildId)}/template`);
}

export async function downloadTemplate(guildId: Id, guildName: string): Promise<string> {
  const template = await exportTemplate(guildId);
  const blob = new Blob([JSON.stringify(template, null, 2)], { type: "application/json" });
  const link = document.createElement("a");
  const name = templateFileName(guildName);
  link.href = URL.createObjectURL(blob);
  link.download = name;
  link.rel = "noopener";
  document.body.append(link);
  link.click();
  link.remove();
  window.setTimeout(() => URL.revokeObjectURL(link.href), 1_000);
  return name;
}

export function createFromTemplate(template: Record<string, unknown>): Promise<Guild> {
  return request<Guild>("POST", "/guilds/from-template", template);
}

export function listFeeds(guildId: Id): Promise<ChannelFeed[]> {
  return request<ChannelFeed[]>("GET", `/guilds/${idSegment(guildId)}/feeds`);
}

export function createFeed(guildId: Id, channelId: Id, url: string, github: GithubFeed): Promise<ChannelFeed> {
  return request<ChannelFeed>("POST", `/guilds/${idSegment(guildId)}/feeds`, {
    channel_id: channelId,
    url,
    github,
  });
}

export function updateFeed(
  guildId: Id,
  feedId: Id,
  patch: { channel_id?: Id; enabled?: boolean },
): Promise<ChannelFeed> {
  return request<ChannelFeed>("PATCH", `/guilds/${idSegment(guildId)}/feeds/${idSegment(feedId)}`, patch);
}

export function deleteFeed(guildId: Id, feedId: Id): Promise<void> {
  return request<void>("DELETE", `/guilds/${idSegment(guildId)}/feeds/${idSegment(feedId)}`);
}

export function checkFeed(guildId: Id, feedId: Id): Promise<FeedCheck> {
  return request<FeedCheck>("POST", `/guilds/${idSegment(guildId)}/feeds/${idSegment(feedId)}/check`, {});
}
