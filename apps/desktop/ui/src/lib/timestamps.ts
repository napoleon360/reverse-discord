export type TimestampStyle = "t" | "T" | "d" | "D" | "f" | "F" | "R";

export type TimestampOptions = { locale: string; timeZone?: string; hour12?: boolean };

export const TIMESTAMP_STYLES: readonly TimestampStyle[] = ["t", "T", "d", "D", "f", "F", "R"];
export const MAX_UNIX_SECONDS = 8_640_000_000_000;

const UNITS: ReadonlyArray<readonly [Intl.RelativeTimeFormatUnit, number, number]> = [
  ["second", 1, 45],
  ["minute", 60, 45 * 60],
  ["hour", 3_600, 22 * 3_600],
  ["day", 86_400, 26 * 86_400],
  ["month", 2_629_800, 320 * 86_400],
  ["year", 31_557_600, Number.POSITIVE_INFINITY],
];

const PATTERNS: Readonly<Record<Exclude<TimestampStyle, "R">, Intl.DateTimeFormatOptions>> = {
  t: { hour: "2-digit", minute: "2-digit" },
  T: { hour: "2-digit", minute: "2-digit", second: "2-digit" },
  d: { day: "2-digit", month: "2-digit", year: "numeric" },
  D: { day: "numeric", month: "long", year: "numeric" },
  f: { day: "numeric", month: "long", year: "numeric", hour: "2-digit", minute: "2-digit" },
  F: { weekday: "long", day: "numeric", month: "long", year: "numeric", hour: "2-digit", minute: "2-digit" },
};

export function isTimestampStyle(value: string): value is TimestampStyle {
  return (TIMESTAMP_STYLES as readonly string[]).includes(value);
}

export function validUnix(seconds: number): boolean {
  return Number.isSafeInteger(seconds) && Math.abs(seconds) <= MAX_UNIX_SECONDS;
}

function dateOptions(style: Exclude<TimestampStyle, "R">, options: TimestampOptions): Intl.DateTimeFormatOptions {
  const base: Intl.DateTimeFormatOptions = { ...PATTERNS[style], timeZone: options.timeZone };
  return options.hour12 === undefined || style === "d" || style === "D" ? base : { ...base, hour12: options.hour12 };
}

export function relativeTimestamp(seconds: number, now: number, locale: string): string {
  const delta = seconds - Math.round(now / 1000);
  const span = Math.abs(delta);
  const [unit, size] = UNITS.find(([, , below]) => span < below) ?? UNITS[UNITS.length - 1];
  const amount = Math.sign(delta) * Math.round(span / size);
  if (amount === 0) {
    return new Intl.RelativeTimeFormat(locale, { numeric: "auto" }).format(0, "second");
  }
  return new Intl.RelativeTimeFormat(locale, { numeric: "always" }).format(amount, unit);
}

export function formatTimestamp(seconds: number, style: TimestampStyle, now: number, options: TimestampOptions): string {
  if (!validUnix(seconds)) {
    return "date invalide";
  }
  try {
    if (style === "R") {
      return relativeTimestamp(seconds, now, options.locale);
    }
    return new Intl.DateTimeFormat(options.locale, dateOptions(style, options)).format(new Date(seconds * 1000));
  } catch {
    return new Date(seconds * 1000).toISOString();
  }
}

export function fullTimestamp(seconds: number, options: TimestampOptions): string {
  if (!validUnix(seconds)) {
    return "date invalide";
  }
  try {
    return new Intl.DateTimeFormat(options.locale, {
      weekday: "long",
      day: "numeric",
      month: "long",
      year: "numeric",
      hour: "2-digit",
      minute: "2-digit",
      second: "2-digit",
      timeZoneName: "long",
      timeZone: options.timeZone,
      hour12: options.hour12,
    }).format(new Date(seconds * 1000));
  } catch {
    return new Date(seconds * 1000).toISOString();
  }
}

export function isoTimestamp(seconds: number): string {
  return validUnix(seconds) ? new Date(seconds * 1000).toISOString() : "";
}

export function timestampToken(seconds: number, style: TimestampStyle = "f"): string {
  return style === "f" ? `<t:${seconds}>` : `<t:${seconds}:${style}>`;
}

export function readTimestampToken(token: string): { seconds: number; style: TimestampStyle } | null {
  const found = /^<t:(-?\d{1,13})(?::([tTdDfFR]))?>$/.exec(token);
  if (found === null) {
    return null;
  }
  const seconds = Number(found[1]);
  return validUnix(seconds) ? { seconds, style: (found[2] as TimestampStyle | undefined) ?? "f" } : null;
}
