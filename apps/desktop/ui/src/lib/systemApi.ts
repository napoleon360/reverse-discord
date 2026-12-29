import { idSegment, request } from "./api";
import type { HealthReport, Id, SystemCard } from "./api";
import type { AiEngine } from "./automodAi";
import type { AiPause, SummaryTuning } from "./socialText";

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

export type InstanceStatus = { version: string; uptime_secs: number; ask_enabled: boolean; ai_pause?: AiPause };

export type InstanceAiSettings = {
  enabled: boolean;
  endpoint: string | null;
  model: string | null;
  automod: boolean;
  external: boolean;
  external_confirmed: boolean;
  external_service?: string;
  engine?: AiEngine;
  ai_pause?: AiPause;
} & SummaryTuning;

export type InstanceAiPatch = {
  enabled?: boolean;
  endpoint?: string | null;
  model?: string | null;
  automod?: boolean;
  external?: boolean;
  confirm_external?: boolean;
} & Partial<SummaryTuning>;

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

export function instanceStatus(): Promise<InstanceStatus> {
  return request<InstanceStatus>("GET", "/instance/status");
}

export function instanceAiSettings(): Promise<InstanceAiSettings> {
  return request<InstanceAiSettings>("GET", "/admin/instance-ai");
}

export function updateInstanceAi(patch: InstanceAiPatch): Promise<InstanceAiSettings> {
  return request<InstanceAiSettings>("PATCH", "/admin/instance-ai", patch);
}

export type CardAction = { dm_id: Id; message_id: Id; card: SystemCard; signed_out: boolean };

export type ChangelogEntry = { version: string; date: string; highlights: string[] };

export type Changelog = { current_version: string; entries: ChangelogEntry[] };

export type HealthReportSettings = { enabled: boolean; interval_days: number; last_sent_at: number | null };

export type HealthReportSent = { recipients: number; report: HealthReport };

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
