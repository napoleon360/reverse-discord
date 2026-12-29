import type { Id, User } from "./api";

export type SummaryState = "active" | "unavailable" | "guild_off" | "channel_off" | "spoiler" | "unsupported";

export type LeaveFailureReason = "not_found" | "not_group" | "failed";

export type SummaryTuning = {
  summary_window_minutes: number;
  summary_burst_messages: number;
  summary_retention_days: number;
};

export type GroupLike = { name: string | null; recipients: ReadonlyArray<User> };

export type FriendAlert = { title: string; body: string };

export const ONLINE_ALERTS_MAX = 100;

export const LEAVE_GROUPS_MAX = 100;

export const INACTIVE_DAY_CHOICES = [30, 60, 90] as const;

export const DAY_MS = 86_400_000;

export const STATE_NOTES: Readonly<Record<Exclude<SummaryState, "active">, string>> = {
  unavailable:
    "L'IA de l'instance n'est pas configurée : un administrateur de l'instance doit l'activer pour que les sujets soient résumés.",
  guild_off: "Les résumés de conversations sont désactivés sur ce serveur.",
  channel_off: "Les résumés de conversations sont désactivés pour ce salon.",
  spoiler: "Ce salon masque ses messages par défaut : il n'est jamais résumé.",
  unsupported: "Ce type de conversation n'est pas résumé.",
};

export type AiPause = "awaiting_admin" | "unverified";

export const PAUSE_NOTES: Readonly<Record<AiPause, string>> = {
  awaiting_admin:
    "En pause : l'IA de l'instance transmettrait à un service extérieur, et l'administrateur de l'instance ne l'a pas encore accepté. Aucune conversation ne lui est envoyée en attendant.",
  unverified: "En pause : le moteur d'IA ne répond pas. Aucune conversation ne lui est envoyée en attendant.",
};

export const LEAVE_REASONS: Readonly<Record<LeaveFailureReason, string>> = {
  not_found: "groupe introuvable ou déjà quitté",
  not_group: "ce n'est pas un groupe",
  failed: "échec, réessayez",
};

export const SUMMARY_TUNING_BOUNDS: Readonly<Record<keyof SummaryTuning, readonly [number, number]>> = {
  summary_window_minutes: [10, 1440],
  summary_burst_messages: [10, 500],
  summary_retention_days: [1, 365],
};

export function tuningValid(tuning: SummaryTuning): boolean {
  return (Object.keys(SUMMARY_TUNING_BOUNDS) as (keyof SummaryTuning)[]).every((key) => {
    const [low, high] = SUMMARY_TUNING_BOUNDS[key];
    const value = tuning[key];
    return Number.isInteger(value) && value >= low && value <= high;
  });
}

export function onlineAlertsFull(watched: ReadonlyArray<Id>, userId: Id): boolean {
  return !watched.includes(userId) && watched.length >= ONLINE_ALERTS_MAX;
}

export function alertText(names: ReadonlyArray<string>): FriendAlert {
  const [first, second, third] = names;
  if (names.length <= 1) {
    return { title: `${first ?? "Un ami"} est en ligne`, body: "Vous avez demandé à être averti de sa connexion." };
  }
  if (names.length === 2) {
    return { title: `${first} et ${second} sont en ligne`, body: "Deux amis que vous suivez viennent de se connecter." };
  }
  const listed = names.length === 3 ? `${first}, ${second} et ${third}` : `${first}, ${second} et ${names.length - 2} autres`;
  return { title: `${names.length} amis viennent de se connecter`, body: `${listed} sont en ligne.` };
}

export function countLabel(count: number, one: string, many: string, tag = "fr-FR"): string {
  return `${count.toLocaleString(tag)} ${count > 1 ? many : one}`;
}

function sameDay(left: Date, right: Date): boolean {
  return (
    left.getFullYear() === right.getFullYear() &&
    left.getMonth() === right.getMonth() &&
    left.getDate() === right.getDate()
  );
}

export function periodLabel(startMs: number, endMs: number, tag = "fr-FR", now: Date = new Date()): string {
  const start = new Date(startMs);
  const end = new Date(endMs);
  const time = (date: Date): string => date.toLocaleTimeString(tag, { hour: "2-digit", minute: "2-digit" });
  const day = (date: Date): string =>
    date.toLocaleDateString(tag, {
      day: "numeric",
      month: "short",
      ...(date.getFullYear() === now.getFullYear() ? {} : { year: "numeric" }),
    });
  const startDay = sameDay(start, now) ? "Aujourd'hui" : day(start);
  if (sameDay(start, end)) {
    return `${startDay}, ${time(start)} – ${time(end)}`;
  }
  return `${startDay}, ${time(start)} – ${sameDay(end, now) ? "aujourd'hui" : day(end)}, ${time(end)}`;
}

export function inactivityLabel(lastActivityMs: number, nowMs: number = Date.now()): string {
  const days = Math.max(0, Math.floor((nowMs - lastActivityMs) / DAY_MS));
  if (days >= 365) {
    const years = Math.floor(days / 365);
    return `il y a ${years > 1 ? `${years} ans` : "1 an"}`;
  }
  if (days >= 60) {
    return `il y a ${Math.floor(days / 30)} mois`;
  }
  if (days === 0) {
    return "aujourd'hui";
  }
  return `il y a ${days > 1 ? `${days} jours` : "1 jour"}`;
}

export function groupTitle(group: GroupLike, selfId: Id | null): string {
  if (group.name !== null && group.name.trim() !== "") {
    return group.name;
  }
  const names = group.recipients
    .filter((user) => user.id !== selfId)
    .map((user) => user.display_name ?? user.username);
  return names.length === 0 ? "Groupe sans autre membre" : names.join(", ");
}

export function batches<T>(items: ReadonlyArray<T>, size: number): T[][] {
  const out: T[][] = [];
  for (let start = 0; start < items.length; start += size) {
    out.push(items.slice(start, start + size));
  }
  return out;
}

export function remainingGroups(total: number, leaving: number): number {
  return Math.max(0, total - leaving);
}
