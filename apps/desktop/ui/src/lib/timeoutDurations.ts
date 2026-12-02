export const TIMEOUT_MIN_SECONDS = 10;
export const TIMEOUT_MAX_SECONDS = 28 * 24 * 60 * 60;
export const CUSTOM_DURATION = -1;

export type TimeoutPreset = { id: string; label: string; seconds: number };

export const TIMEOUT_PRESETS: readonly TimeoutPreset[] = [
  { id: "60s", label: "60 secondes", seconds: 60 },
  { id: "5m", label: "5 minutes", seconds: 5 * 60 },
  { id: "10m", label: "10 minutes", seconds: 10 * 60 },
  { id: "1h", label: "1 heure", seconds: 60 * 60 },
  { id: "1d", label: "1 jour", seconds: 24 * 60 * 60 },
  { id: "1w", label: "1 semaine", seconds: 7 * 24 * 60 * 60 },
];

export type DurationUnit = "seconds" | "minutes" | "hours" | "days";

export const DURATION_UNITS: readonly { value: DurationUnit; label: string; seconds: number }[] = [
  { value: "seconds", label: "secondes", seconds: 1 },
  { value: "minutes", label: "minutes", seconds: 60 },
  { value: "hours", label: "heures", seconds: 60 * 60 },
  { value: "days", label: "jours", seconds: 24 * 60 * 60 },
];

export type DurationCheck = { ok: true; seconds: number } | { ok: false; error: string };

const RANGE_ERROR = "La durée doit être comprise entre 10 secondes et 28 jours.";

export function customDuration(amount: string, unit: DurationUnit): DurationCheck {
  const trimmed = amount.trim();
  if (!/^\d{1,7}$/.test(trimmed)) {
    return { ok: false, error: "Saisissez un nombre entier." };
  }
  const factor = DURATION_UNITS.find((entry) => entry.value === unit)?.seconds ?? 1;
  const seconds = Number(trimmed) * factor;
  if (!Number.isSafeInteger(seconds) || seconds < TIMEOUT_MIN_SECONDS || seconds > TIMEOUT_MAX_SECONDS) {
    return { ok: false, error: RANGE_ERROR };
  }
  return { ok: true, seconds };
}

export function durationLabel(seconds: number): string {
  const preset = TIMEOUT_PRESETS.find((entry) => entry.seconds === seconds);
  if (preset !== undefined) {
    return preset.label;
  }
  const unit = [...DURATION_UNITS].reverse().find((entry) => seconds % entry.seconds === 0) ?? DURATION_UNITS[0];
  const amount = seconds / unit.seconds;
  const label = amount === 1 ? unit.label.replace(/s$/, "") : unit.label;
  return `${amount} ${label}`;
}
