import type { CustomStatus } from "./richPresence";

export const STATUS_TEXT_LIMIT = 128;
export const STATUS_EMOJI_LIMIT = 32;

export type StatusDuration = "never" | "30m" | "1h" | "4h" | "today";

export const STATUS_DURATIONS: readonly { value: StatusDuration; label: string }[] = [
  { value: "never", label: "Ne pas effacer" },
  { value: "30m", label: "30 minutes" },
  { value: "1h", label: "1 heure" },
  { value: "4h", label: "4 heures" },
  { value: "today", label: "Aujourd'hui" },
];

export const QUICK_EMOJIS: readonly string[] = ["🎮", "🎧", "💼", "📚", "🍕", "😴", "🏖️", "🔥"];

const SPANS: Record<Exclude<StatusDuration, "never" | "today">, number> = {
  "30m": 1_800,
  "1h": 3_600,
  "4h": 14_400,
};

export function statusExpiry(choice: StatusDuration, now: Date): number | null {
  const seconds = Math.floor(now.getTime() / 1000);
  if (choice === "never") {
    return null;
  }
  if (choice === "today") {
    const midnight = new Date(now.getFullYear(), now.getMonth(), now.getDate() + 1, 0, 0, 0, 0);
    return Math.max(seconds + 60, Math.floor(midnight.getTime() / 1000));
  }
  return seconds + SPANS[choice];
}

export function statusDraftIssue(text: string, emoji: string): string | null {
  const cleanText = text.trim();
  const cleanEmoji = emoji.trim();
  if (cleanText === "" && cleanEmoji === "") {
    return "Écrivez un statut ou choisissez un emoji.";
  }
  if ([...cleanText].length > STATUS_TEXT_LIMIT) {
    return `${STATUS_TEXT_LIMIT} caractères au plus.`;
  }
  if ([...cleanEmoji].length > STATUS_EMOJI_LIMIT || /\s/.test(cleanEmoji)) {
    return "Un seul emoji, sans espace.";
  }
  if (/[\u0000-\u001f\u007f]/.test(cleanText + cleanEmoji)) {
    return "Caractères non autorisés.";
  }
  return null;
}

export function draftStatus(text: string, emoji: string, choice: StatusDuration, now: Date): CustomStatus {
  const cleanText = text.trim();
  const cleanEmoji = emoji.trim();
  return {
    text: cleanText === "" ? null : cleanText,
    emoji: cleanEmoji === "" ? null : cleanEmoji,
    expires_at: statusExpiry(choice, now),
  };
}

export function expiryLabel(expiresAt: number | null, now: Date): string {
  if (expiresAt === null) {
    return "Sans limite";
  }
  const end = new Date(expiresAt * 1000);
  const time = end.toLocaleTimeString("fr-FR", { hour: "2-digit", minute: "2-digit" });
  const dayOf = (date: Date): number => new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime();
  const days = Math.round((dayOf(end) - dayOf(now)) / 86_400_000);
  if (days === 0) {
    return `Jusqu'à ${time}`;
  }
  if (days === 1 && end.getHours() === 0 && end.getMinutes() === 0) {
    return "Jusqu'à minuit";
  }
  if (days === 1) {
    return `Jusqu'à demain ${time}`;
  }
  return `Jusqu'au ${end.toLocaleDateString("fr-FR", { day: "2-digit", month: "2-digit" })} ${time}`;
}
