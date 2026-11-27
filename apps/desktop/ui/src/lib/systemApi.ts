import { idSegment, request } from "./api";
import type { HealthReport, Id, SystemCard } from "./api";

export type AnnouncementSeverity = "info" | "maintenance" | "security";

export type SystemAnnouncement = {
  id: Id;
  author_id: Id | null;
  severity: AnnouncementSeverity;
  title: string;
  body: string;
  target_user_id: Id | null;
  recipient_count: number;
  created_at: number;
};

export type AnnouncementDraft = {
  title: string;
  body: string;
  severity: AnnouncementSeverity;
  target_user_id?: Id;
};

export type CompanionStatus = { version: string; uptime_secs: number; ask_enabled: boolean };

export type AskAnswer = { answer: string; model: string; truncated: boolean; local: boolean };

export type CompanionAiSettings = { enabled: boolean; endpoint: string | null; model: string | null };

export type CompanionAiPatch = { enabled?: boolean; endpoint?: string | null; model?: string | null };

export function listAnnouncements(): Promise<SystemAnnouncement[]> {
  return request<SystemAnnouncement[]>("GET", "/admin/system-announcements");
}

export function publishAnnouncement(draft: AnnouncementDraft): Promise<SystemAnnouncement> {
  const body: Record<string, unknown> = {
    title: draft.title,
    body: draft.body,
    severity: draft.severity,
  };
  if (draft.target_user_id !== undefined) {
    body.target_user_id = idSegment(draft.target_user_id);
  }
  return request<SystemAnnouncement>("POST", "/admin/system-announcements", body);
}

export function companionStatus(): Promise<CompanionStatus> {
  return request<CompanionStatus>("GET", "/companion/status");
}

export function askCompanion(question: string): Promise<AskAnswer> {
  return request<AskAnswer>("POST", "/companion/ask", { question });
}

export function companionAiSettings(): Promise<CompanionAiSettings> {
  return request<CompanionAiSettings>("GET", "/admin/companion-ai");
}

export function updateCompanionAi(patch: CompanionAiPatch): Promise<CompanionAiSettings> {
  return request<CompanionAiSettings>("PATCH", "/admin/companion-ai", patch);
}

export type AfkStatus = { reason: string; since: number };

export type StatsChannel = { channel_id: Id; guild_id: Id; channel_name: string; guild_name: string; messages: number };

export type UserStats = {
  window_days: number;
  messages_sent: number;
  voice_secs: number;
  top_channels: StatsChannel[];
  generated_at: number;
};

export type RecapAnswer = { summary: string; model: string; truncated: boolean; message_count: number; local: boolean };

export type RecapTarget = { channel_id: Id } | { dm_id: Id };

export type CardAction = { dm_id: Id; message_id: Id; card: SystemCard; signed_out: boolean };

export type ChangelogEntry = { version: string; date: string; highlights: string[] };

export type Changelog = { current_version: string; entries: ChangelogEntry[] };

export type HealthReportSettings = { enabled: boolean; interval_days: number; last_sent_at: number | null };

export type HealthReportSent = { recipients: number; report: HealthReport };

export function setAfk(reason: string): Promise<AfkStatus> {
  return request<AfkStatus>("PUT", "/users/@me/afk", { reason });
}

export function fetchStats(): Promise<UserStats> {
  return request<UserStats>("GET", "/users/@me/stats");
}

export function requestRecap(target: RecapTarget, count: number): Promise<RecapAnswer> {
  const body = "channel_id" in target
    ? { channel_id: idSegment(target.channel_id), count }
    : { dm_id: idSegment(target.dm_id), count };
  return request<RecapAnswer>("POST", "/companion/recap", body);
}

export function acknowledgeLogin(messageId: Id): Promise<CardAction> {
  return request<CardAction>("POST", `/system/notices/${idSegment(messageId)}/acknowledge`, {});
}

export function revokeLoginSession(messageId: Id): Promise<CardAction> {
  return request<CardAction>("POST", `/system/notices/${idSegment(messageId)}/revoke-session`, {});
}

export function fetchChangelog(since: string | null): Promise<Changelog> {
  const query = since === null ? "" : `?since=${encodeURIComponent(since)}`;
  return request<Changelog>("GET", `/system/changelog${query}`);
}

export function healthReportSettings(): Promise<HealthReportSettings> {
  return request<HealthReportSettings>("GET", "/admin/health-report");
}

export function updateHealthReport(patch: { enabled?: boolean; interval_days?: number }): Promise<HealthReportSettings> {
  return request<HealthReportSettings>("PATCH", "/admin/health-report", patch);
}

export function sendHealthReport(): Promise<HealthReportSent> {
  return request<HealthReportSent>("POST", "/admin/health-report/send", {});
}
