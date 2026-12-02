import { TIMEOUT_MAX_SECONDS, TIMEOUT_MIN_SECONDS } from "./constants.ts";
import { BuilderError } from "./errors.ts";

const UNIT_SECONDS: Readonly<Record<string, number>> = { s: 1, m: 60, h: 3_600, d: 86_400, w: 604_800 };
const DURATION = /^(?:\s*\d+\s*[smhdw])+\s*$/i;
const PART = /(\d+)\s*([smhdw])/gi;

export type DurationInput = number | string;

export function parseDuration(input: DurationInput): number {
  if (typeof input === "number") {
    if (!Number.isInteger(input) || input < 0) {
      throw new BuilderError(`a duration in seconds is a non-negative integer, got ${input}`);
    }
    return input;
  }
  const text = input.trim();
  if (/^\d+$/.test(text)) {
    return Number(text);
  }
  if (!DURATION.test(text)) {
    throw new BuilderError(`${JSON.stringify(input)} is not a duration: write 10s, 5m, 2h, 7d or a mix such as 1h30m`);
  }
  let total = 0;
  for (const [, amount, unit] of text.matchAll(PART)) {
    total += Number(amount ?? "0") * (UNIT_SECONDS[(unit ?? "s").toLowerCase()] ?? 1);
  }
  if (!Number.isSafeInteger(total)) {
    throw new BuilderError(`${JSON.stringify(input)} is too long`);
  }
  return total;
}

export function timeoutSeconds(input: DurationInput): number {
  const seconds = parseDuration(input);
  if (seconds < TIMEOUT_MIN_SECONDS || seconds > TIMEOUT_MAX_SECONDS) {
    throw new BuilderError(`a timeout lasts from ${TIMEOUT_MIN_SECONDS} seconds to 28 days (${TIMEOUT_MAX_SECONDS} s), got ${seconds} s`);
  }
  return seconds;
}

const FRENCH_UNITS: ReadonlyArray<[number, string]> = [
  [86_400, "j"],
  [3_600, "h"],
  [60, "min"],
  [1, "s"],
];

export function formatDuration(seconds: number): string {
  if (!Number.isInteger(seconds) || seconds < 0) {
    throw new BuilderError(`a duration in seconds is a non-negative integer, got ${seconds}`);
  }
  if (seconds === 0) {
    return "0 s";
  }
  const parts: string[] = [];
  let left = seconds;
  for (const [size, unit] of FRENCH_UNITS) {
    const amount = Math.floor(left / size);
    if (amount > 0) {
      parts.push(`${amount} ${unit}`);
      left -= amount * size;
    }
  }
  return parts.join(" ");
}

export type TimestampStyle = "t" | "T" | "d" | "D" | "f" | "F" | "R";

const STYLES: ReadonlySet<string> = new Set(["t", "T", "d", "D", "f", "F", "R"]);

export function formatTimestamp(at: Date | number, style?: TimestampStyle): string {
  const milliseconds = at instanceof Date ? at.getTime() : at;
  if (!Number.isFinite(milliseconds)) {
    throw new BuilderError("a timestamp needs a valid date");
  }
  if (style !== undefined && !STYLES.has(style)) {
    throw new BuilderError(`timestamp styles are t, T, d, D, f, F and R, got ${String(style)}`);
  }
  const seconds = Math.floor(milliseconds / 1000);
  return style === undefined ? `<t:${seconds}>` : `<t:${seconds}:${style}>`;
}
