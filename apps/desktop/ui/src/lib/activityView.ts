import type { UserActivity } from "./richPresence";

export type ActivityIcon = "gamepad" | "music" | "play" | "radio" | "activity";

export type Progress = { elapsedMs: number; totalMs: number; ratio: number };

export function activityHeading(activity: UserActivity): string {
  switch (activity.kind) {
    case "playing":
      return "Joue à";
    case "listening":
      return `Écoute ${activity.name}`;
    case "watching":
      return `Regarde sur ${activity.name}`;
    case "streaming":
      return "En direct";
    default:
      return "Activité";
  }
}

export function activityTitle(activity: UserActivity): string {
  return activity.kind === "listening" || activity.kind === "watching" ? (activity.details ?? activity.name) : activity.name;
}

export function activitySubtitle(activity: UserActivity): string | null {
  if (activity.kind === "listening" || activity.kind === "watching") {
    return activity.state === null ? null : `par ${activity.state}`;
  }
  return [activity.details, activity.state].filter((part) => part !== null).join(" · ") || null;
}

export function activityIcon(activity: UserActivity): ActivityIcon {
  if (activity.kind === "playing") {
    return "gamepad";
  }
  if (activity.kind === "listening") {
    return "music";
  }
  if (activity.kind === "streaming") {
    return "radio";
  }
  return activity.kind === "watching" ? "play" : "activity";
}

export function progressOf(activity: UserActivity, nowMs: number): Progress | null {
  if (activity.started_at === null || activity.ends_at === null) {
    return null;
  }
  const totalMs = activity.ends_at - activity.started_at;
  if (totalMs <= 0) {
    return null;
  }
  const elapsedMs = Math.min(totalMs, Math.max(0, nowMs - activity.started_at));
  return { elapsedMs, totalMs, ratio: elapsedMs / totalMs };
}

export function formatClock(ms: number): string {
  const total = Math.max(0, Math.floor(ms / 1000));
  const hours = Math.floor(total / 3600);
  const minutes = Math.floor((total % 3600) / 60);
  const seconds = String(total % 60).padStart(2, "0");
  return hours > 0 ? `${hours}:${String(minutes).padStart(2, "0")}:${seconds}` : `${minutes}:${seconds}`;
}

export function elapsedLabel(activity: UserActivity, nowMs: number): string | null {
  if (activity.started_at === null || activity.ends_at !== null) {
    return null;
  }
  return `${formatClock(nowMs - activity.started_at)} écoulées`;
}
