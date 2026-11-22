export const SILENT_PREFIX = "@silent";

export type EphemeralChoice = { secs: number; label: string; short: string };

export const EPHEMERAL_CHOICES: readonly EphemeralChoice[] = [
  { secs: 300, label: "5 minutes", short: "5 min" },
  { secs: 3600, label: "1 heure", short: "1 h" },
  { secs: 86400, label: "24 heures", short: "24 h" },
];

export const INBOX_SEEN_KEY = "rcord.inbox.seen";

export type ReminderLike = { fired: boolean; remind_at: number };

export type InboxMark = { mentionCount: number; unreadCount: number };

export function stripSilentPrefix(raw: string): { text: string; silent: boolean } {
  const trimmed = raw.trimStart();
  const head = trimmed.slice(0, SILENT_PREFIX.length);
  if (head.toLowerCase() !== SILENT_PREFIX) {
    return { text: raw, silent: false };
  }
  const rest = trimmed.slice(SILENT_PREFIX.length);
  if (rest !== "" && !/^\s/u.test(rest)) {
    return { text: raw, silent: false };
  }
  return { text: rest.trimStart(), silent: true };
}

export function isEphemeralTtl(value: unknown): value is number {
  return typeof value === "number" && EPHEMERAL_CHOICES.some((choice) => choice.secs === value);
}

export function remainingLabel(expiresAt: number, nowSecs: number): string {
  const left = Math.max(expiresAt - nowSecs, 0);
  if (left < 60) {
    return "moins d'une minute";
  }
  if (left < 3600) {
    return `${Math.ceil(left / 60)} min`;
  }
  const hours = Math.floor(left / 3600);
  const minutes = Math.ceil((left - hours * 3600) / 60);
  if (minutes === 0 || hours >= 10) {
    return `${hours} h`;
  }
  if (minutes === 60) {
    return `${hours + 1} h`;
  }
  return `${hours} h ${String(minutes).padStart(2, "0")}`;
}

export function remainingTitle(expiresAt: number, nowSecs: number): string {
  return `Message éphémère : disparaît dans ${remainingLabel(expiresAt, nowSecs)}`;
}

export function unseenReminders(listed: readonly ReminderLike[], seenAt: number): number {
  return listed.filter((reminder) => reminder.fired && reminder.remind_at > seenAt).length;
}

export function inboxCount(
  marks: Readonly<Record<string, InboxMark>>,
  dmIds: ReadonlySet<string>,
  listed: readonly ReminderLike[],
  seenAt: number,
): number {
  let mentions = 0;
  for (const [id, mark] of Object.entries(marks)) {
    mentions += dmIds.has(id) ? mark.unreadCount : mark.mentionCount;
  }
  return mentions + unseenReminders(listed, seenAt);
}

export function badgeLabel(count: number): string {
  return count > 99 ? "99+" : String(count);
}
