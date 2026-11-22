export const TOPIC_MAX = 1024;
export const SLOWMODE_MAX = 21_600;
export const USER_LIMIT_MAX = 99;

export type SlowmodeChoice = { seconds: number; label: string };

export const SLOWMODE_CHOICES: readonly SlowmodeChoice[] = [
  { seconds: 0, label: "Désactivé" },
  { seconds: 5, label: "5 secondes" },
  { seconds: 10, label: "10 secondes" },
  { seconds: 15, label: "15 secondes" },
  { seconds: 30, label: "30 secondes" },
  { seconds: 60, label: "1 minute" },
  { seconds: 120, label: "2 minutes" },
  { seconds: 300, label: "5 minutes" },
  { seconds: 600, label: "10 minutes" },
  { seconds: 900, label: "15 minutes" },
  { seconds: 1_800, label: "30 minutes" },
  { seconds: 3_600, label: "1 heure" },
  { seconds: 7_200, label: "2 heures" },
  { seconds: 21_600, label: "6 heures" },
];

export function formatSlowmode(seconds: number): string {
  if (seconds <= 0) {
    return "désactivé";
  }
  const hours = Math.floor(seconds / 3_600);
  const minutes = Math.floor((seconds % 3_600) / 60);
  const rest = seconds % 60;
  const parts: string[] = [];
  if (hours > 0) {
    parts.push(`${hours} h`);
  }
  if (minutes > 0) {
    parts.push(`${minutes} min`);
  }
  if (rest > 0) {
    parts.push(`${rest} s`);
  }
  return parts.join(" ");
}

export function slowmodeLeft(until: number | undefined, now: number): number {
  if (until === undefined || until <= now) {
    return 0;
  }
  return Math.ceil((until - now) / 1000);
}

export function formatCountdown(seconds: number): string {
  const bounded = Math.max(0, Math.trunc(seconds));
  const hours = Math.floor(bounded / 3_600);
  const minutes = Math.floor((bounded % 3_600) / 60);
  const rest = String(bounded % 60).padStart(2, "0");
  return hours > 0 ? `${hours}:${String(minutes).padStart(2, "0")}:${rest}` : `${minutes}:${rest}`;
}

export function boundedSetting(raw: number, max: number): number {
  return Number.isFinite(raw) ? Math.min(max, Math.max(0, Math.trunc(raw))) : 0;
}
