import { idSegment, request } from "./api";
import type { Id } from "./api";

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
