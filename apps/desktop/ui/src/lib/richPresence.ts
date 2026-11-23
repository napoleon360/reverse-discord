export type ActivityKind = "playing" | "listening" | "watching" | "streaming" | "custom";

export type UserActivity = {
  kind: ActivityKind;
  name: string;
  details: string | null;
  state: string | null;
  started_at: number | null;
  ends_at: number | null;
  app_icon_hint: string | null;
};

export type CustomStatus = { text: string | null; emoji: string | null; expires_at: number | null };

export type RichPresence = { customStatus: CustomStatus | null; activities: UserActivity[] };

export const NO_RICH: RichPresence = { customStatus: null, activities: [] };
export const STATUS_TEXT_MAX = 128;
export const STATUS_EMOJI_MAX = 32;
export const ACTIVITIES_SHOWN = 4;

const KINDS: readonly ActivityKind[] = ["playing", "listening", "watching", "streaming", "custom"];
const VERBS: Record<ActivityKind, string> = {
  playing: "Joue à",
  listening: "Écoute",
  watching: "Regarde",
  streaming: "En direct sur",
  custom: "",
};

function line(value: unknown, max: number): string | null {
  if (typeof value !== "string") {
    return null;
  }
  const trimmed = value.replace(/[\u0000-\u001f\u007f]/g, "").trim();
  return trimmed === "" ? null : [...trimmed].slice(0, max).join("");
}

function stamp(value: unknown): number | null {
  return typeof value === "number" && Number.isFinite(value) && value > 0 ? value : null;
}

function fields(value: unknown): Record<string, unknown> | null {
  return typeof value === "object" && value !== null && !Array.isArray(value) ? (value as Record<string, unknown>) : null;
}

export function readCustomStatus(value: unknown): CustomStatus | null {
  const raw = fields(value);
  if (raw === null) {
    return null;
  }
  const text = line(raw.text, STATUS_TEXT_MAX);
  const emoji = line(raw.emoji, STATUS_EMOJI_MAX);
  return text === null && emoji === null ? null : { text, emoji, expires_at: stamp(raw.expires_at) };
}

export function readActivity(value: unknown): UserActivity | null {
  const raw = fields(value);
  const name = line(raw?.name, 128);
  if (raw === null || name === null || !KINDS.includes(raw.kind as ActivityKind)) {
    return null;
  }
  const hint = typeof raw.app_icon_hint === "string" && /^[a-z0-9_-]{1,32}$/.test(raw.app_icon_hint) ? raw.app_icon_hint : null;
  return {
    kind: raw.kind as ActivityKind,
    name,
    details: line(raw.details, 128),
    state: line(raw.state, 128),
    started_at: stamp(raw.started_at),
    ends_at: stamp(raw.ends_at),
    app_icon_hint: hint,
  };
}

export function readActivities(value: unknown): UserActivity[] {
  if (!Array.isArray(value)) {
    return [];
  }
  return value.flatMap((entry) => readActivity(entry) ?? []).slice(0, ACTIVITIES_SHOWN);
}

export function readRich(payload: Record<string, unknown> | null): RichPresence {
  if (payload === null || payload.status === "offline") {
    return NO_RICH;
  }
  const customStatus = readCustomStatus(payload.custom_status);
  const activities = readActivities(payload.activities);
  return customStatus === null && activities.length === 0 ? NO_RICH : { customStatus, activities };
}

export function activeStatus(status: CustomStatus | null | undefined, nowSecs: number): CustomStatus | null {
  if (!status || (status.expires_at !== null && status.expires_at <= nowSecs)) {
    return null;
  }
  return status;
}

export function statusLine(status: CustomStatus | null): string | null {
  if (status === null) {
    return null;
  }
  return [status.emoji, status.text].filter((part) => part !== null).join(" ") || null;
}

export function activityLabel(activity: UserActivity): string {
  const verb = VERBS[activity.kind];
  return verb === "" ? activity.name : `${verb} ${activity.name}`;
}

export function presenceLine(rich: RichPresence | undefined, nowSecs: number): string | null {
  const first = rich?.activities[0];
  if (first !== undefined) {
    return activityLabel(first);
  }
  return statusLine(activeStatus(rich?.customStatus, nowSecs));
}
