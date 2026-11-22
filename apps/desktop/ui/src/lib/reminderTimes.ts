import type { ReminderLike } from "./signature";

export type ReminderPresetKey = "15m" | "1h" | "3h" | "tomorrow";

export type ReminderPreset = { key: ReminderPresetKey; label: string; at: number };

export const REMINDER_NOTE_MAX = 256;
export const REMINDER_HORIZON_SECS = 366 * 86400;

export function tomorrowAtNine(nowMs: number): number {
  const date = new Date(nowMs);
  date.setDate(date.getDate() + 1);
  date.setHours(9, 0, 0, 0);
  return Math.floor(date.getTime() / 1000);
}

export function reminderPresets(nowMs: number): ReminderPreset[] {
  const now = Math.floor(nowMs / 1000);
  return [
    { key: "15m", label: "Dans 15 minutes", at: now + 15 * 60 },
    { key: "1h", label: "Dans 1 heure", at: now + 3600 },
    { key: "3h", label: "Dans 3 heures", at: now + 3 * 3600 },
    { key: "tomorrow", label: "Demain à 9 h", at: tomorrowAtNine(nowMs) },
  ];
}

export function reminderTimeIssue(remindAt: number, nowSecs: number): string | null {
  if (!Number.isFinite(remindAt) || remindAt <= nowSecs) {
    return "Choisissez un moment dans le futur.";
  }
  if (remindAt > nowSecs + REMINDER_HORIZON_SECS) {
    return "Un rappel ne peut pas dépasser un an.";
  }
  return null;
}

export function localInputValue(epochSecs: number): string {
  const date = new Date(epochSecs * 1000);
  const pad = (value: number): string => String(value).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}T${pad(date.getHours())}:${pad(date.getMinutes())}`;
}

export function parseLocalInput(value: string): number | null {
  const match = /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2})$/u.exec(value);
  if (match === null) {
    return null;
  }
  const [, year, month, day, hours, minutes] = match.map(Number);
  const date = new Date(year, month - 1, day, hours, minutes, 0, 0);
  return Number.isNaN(date.getTime()) ? null : Math.floor(date.getTime() / 1000);
}

export function whenLabel(epochSecs: number, nowMs: number): string {
  const date = new Date(epochSecs * 1000);
  const today = new Date(nowMs);
  const time = date.toLocaleTimeString("fr-FR", { hour: "2-digit", minute: "2-digit" });
  const sameDay = (left: Date, right: Date): boolean =>
    left.getFullYear() === right.getFullYear() &&
    left.getMonth() === right.getMonth() &&
    left.getDate() === right.getDate();
  if (sameDay(date, today)) {
    return `aujourd'hui à ${time}`;
  }
  const tomorrow = new Date(nowMs);
  tomorrow.setDate(tomorrow.getDate() + 1);
  if (sameDay(date, tomorrow)) {
    return `demain à ${time}`;
  }
  const yesterday = new Date(nowMs);
  yesterday.setDate(yesterday.getDate() - 1);
  if (sameDay(date, yesterday)) {
    return `hier à ${time}`;
  }
  const day = date.toLocaleDateString("fr-FR", { day: "numeric", month: "long" });
  return `le ${day} à ${time}`;
}

export function sortReminders<T extends ReminderLike & { id: string }>(listed: readonly T[]): T[] {
  return [...listed].sort((left, right) => {
    if (left.fired !== right.fired) {
      return left.fired ? -1 : 1;
    }
    const order = left.fired ? right.remind_at - left.remind_at : left.remind_at - right.remind_at;
    return order !== 0 ? order : left.id.localeCompare(right.id);
  });
}
