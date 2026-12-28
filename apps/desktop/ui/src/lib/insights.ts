import { asked } from "./admission";
import type { Outcome } from "./admission";
import { ApiError, idSegment, request } from "./api";
import type { ChannelKind, Id } from "./api";
import { localeTag } from "./format";

export type InsightsRange = "7d" | "30d" | "90d";

export type InsightsSettings = {
  guild_id: Id;
  enabled: boolean;
  keep_days: number;
  started_at?: number | null;
  updated_at: number;
};

export type InsightsNotice = { enabled: boolean; keep_days?: number | null };

export type InsightsDay = {
  day: string;
  members: number;
  arrivals: number;
  departures: number;
  messages: number;
  active_authors: number | null;
  voice_minutes: number;
  voice_users: number | null;
};

export type InsightsChannel = { channel_id: Id; name: string; kind: ChannelKind; messages: number; voice_minutes: number };

export type InsightsInvite = { vanity: boolean; code?: string | null; arrivals: number | null; kept_week_percent: number | null };

export type GuildInsights = {
  settings: InsightsSettings;
  manages: boolean;
  range: InsightsRange;
  from: string;
  to: string;
  smallest: number;
  hour_step: number;
  counted_at: number | null;
  members: number;
  days: InsightsDay[];
  retention: { first_day_percent: number | null; week_percent: number | null };
  channels: InsightsChannel[];
  others: { messages: number; voice_minutes: number };
  invites: InsightsInvite[];
  hours: number[];
};

export type Reading = { ok: true; value: GuildInsights } | { ok: false; error: string; closed: boolean };

export type Slot = { day: string; counted: InsightsDay | null };

const DAY_MS = 86_400_000;
const CLOSED = "Vous n'avez plus accès aux statistiques de ce serveur.";
const REFUSALS: Readonly<Record<number, string>> = {
  40035: "Vous êtes en exclusion temporaire : les statistiques vous sont fermées jusqu'à la fin.",
  40183:
    "Quelqu'un d'autre a modifié ces réglages depuis que vous les avez ouverts. Rien n'a été changé : les chiffres viennent d'être relus, recommencez si c'est toujours utile.",
  403: CLOSED,
  404: CLOSED,
};

export const WEEKDAYS = ["Lundi", "Mardi", "Mercredi", "Jeudi", "Vendredi", "Samedi", "Dimanche"] as const;
export const KEEP_DAYS = [30, 90, 180, 365] as const;

function offsetAt(at: number): number {
  return -new Date(at).getTimezoneOffset();
}

function firstMoment(from: number, to: number, offset: number, read: (at: number) => number): number {
  let before = from;
  let after = to;
  while (after - before > 60_000) {
    const middle = Math.floor((before + after) / 120_000) * 60_000;
    if (middle <= before) {
      break;
    }
    if (read(middle) === offset) {
      after = middle;
    } else {
      before = middle;
    }
  }
  return Math.ceil(after / 60_000) * 60;
}

export function readerOffsets(range: InsightsRange, now: number = Date.now(), read: (at: number) => number = offsetAt): string {
  const days = Number.parseInt(range, 10) + 1;
  let at = now - days * DAY_MS;
  let offset = read(at);
  const parts = [String(offset)];
  while (at < now) {
    const next = Math.min(at + DAY_MS, now);
    const later = read(next);
    if (later !== offset) {
      parts.push(`${firstMoment(at, next, later, read)}:${later}`);
      offset = later;
    }
    at = next;
  }
  return parts.join(",");
}

function pathOf(guildId: Id, range: InsightsRange, file: string): string {
  return `/guilds/${idSegment(guildId)}/insights${file}?range=${range}&offsets=${encodeURIComponent(readerOffsets(range))}`;
}

export async function readInsights(guildId: Id, range: InsightsRange): Promise<Reading> {
  let closed = false;
  const read = await asked(async () => {
    try {
      return await request<GuildInsights>("GET", pathOf(guildId, range, ""));
    } catch (failure) {
      closed = failure instanceof ApiError && (failure.status === 403 || failure.status === 404);
      throw failure;
    }
  }, REFUSALS);
  return read.ok ? read : { ...read, closed };
}

export function readNotice(guildId: Id): Promise<Outcome<InsightsNotice>> {
  return asked(() => request<InsightsNotice>("GET", `/guilds/${idSegment(guildId)}/insights/notice`));
}

export function noticeWords(read: Outcome<InsightsNotice>): string | null {
  if (!read.ok) {
    return "Impossible de savoir pour l'instant si ce serveur compte son activité : rouvrez cette page dans un moment.";
  }
  return read.value.enabled
    ? `Ce serveur compte son activité : des nombres, jamais de noms. Ils sont gardés ${figure(read.value.keep_days ?? 0)} jours.`
    : null;
}

export function saveInsights(known: InsightsSettings, enabled: boolean, keepDays: number): Promise<Outcome<InsightsSettings>> {
  return asked(
    () =>
      request<InsightsSettings>("PUT", `/guilds/${idSegment(known.guild_id)}/insights`, {
        enabled,
        keep_days: keepDays,
        updated_at: known.updated_at,
      }),
    REFUSALS,
  );
}

export async function downloadInsights(guildId: Id, range: InsightsRange, day: string): Promise<Outcome<string>> {
  const read = await asked(() => request<string>("GET", pathOf(guildId, range, "/export.csv")), REFUSALS);
  if (!read.ok) {
    return read;
  }
  const text = read.value.startsWith("\ufeff") ? read.value : `\ufeff${read.value}`;
  const link = document.createElement("a");
  const name = `statistiques-${range.replace("d", "j")}-${day}.csv`;
  link.href = URL.createObjectURL(new Blob([text], { type: "text/csv;charset=utf-8" }));
  link.download = name;
  link.rel = "noopener";
  document.body.append(link);
  link.click();
  link.remove();
  window.setTimeout(() => URL.revokeObjectURL(link.href), 1_000);
  return { ok: true, value: name };
}

export function slotsOf(insights: Pick<GuildInsights, "from" | "to" | "days">): Slot[] {
  const counted = new Map(insights.days.map((day) => [day.day, day]));
  const last = Date.parse(insights.to);
  const slots: Slot[] = [];
  for (let at = Date.parse(insights.from); at <= last; at += DAY_MS) {
    const day = new Date(at).toISOString().slice(0, 10);
    slots.push({ day, counted: counted.get(day) ?? null });
  }
  return slots;
}

export function dayName(day: string, long = false): string {
  const at = new Date(day);
  return Number.isNaN(at.getTime())
    ? ""
    : at.toLocaleDateString(localeTag(), { timeZone: "UTC", day: "numeric", month: long ? "long" : "short", ...(long ? { weekday: "long" } : {}) });
}

export function perFinishedDay(insights: Pick<GuildInsights, "days" | "to">, field: "messages" | "voice_minutes"): number | null {
  const finished = insights.days.filter((day) => day.day !== insights.to);
  return finished.length === 0 ? null : finished.reduce((sum, day) => sum + day[field], 0) / finished.length;
}

export function sumOf(days: readonly InsightsDay[], field: "arrivals" | "departures" | "messages" | "voice_minutes"): number {
  return days.reduce((sum, day) => sum + day[field], 0);
}

export function figure(value: number, digits = 0): string {
  return value.toLocaleString(localeTag(), { maximumFractionDigits: digits });
}

export function plural(value: number, one: string, many: string): string {
  return `${figure(value)} ${Math.abs(value) >= 2 ? many : one}`;
}

export function signed(value: number): string {
  return value > 0 ? `+${figure(value)}` : value < 0 ? `−${figure(-value)}` : "0";
}

export function voiceTime(minutes: number): string {
  return minutes < 60 ? `${figure(minutes)} min` : `${figure(minutes / 60, 1)} h`;
}

export function fewer(value: number | null, smallest: number): string {
  return value === null ? `moins de ${smallest}` : figure(value);
}

export function people(value: number | null, smallest: number, one: string, many: string): string {
  return value === null ? `${fewer(value, smallest)} ${many}` : plural(value, one, many);
}

export function atLeast(value: number | null, smallest: number): string {
  return value ? `${figure(value)} ou plus` : fewer(value, smallest);
}

export function crowd(value: number | null, smallest: number, one: string, many: string): string {
  return value ? `${plural(value, one, many)} ou plus` : people(value, smallest, one, many);
}

export function missingDays(insights: Pick<GuildInsights, "from" | "to" | "days">): number {
  const first = insights.days[0]?.day;
  return first === undefined
    ? 0
    : slotsOf(insights).filter((slot) => slot.counted === null && slot.day > first && slot.day < insights.to).length;
}

export function niceTop(value: number): number {
  if (value <= 5) {
    return Math.max(Math.ceil(value), 1);
  }
  const unit = 10 ** Math.floor(Math.log10(value));
  return ([1, 2, 2.5, 5, 10].find((step) => step * unit >= value && Number.isInteger(step * unit)) ?? 10) * unit;
}

export function hourName(cell: number): string {
  const hour = cell % 24;
  return `${WEEKDAYS[Math.floor(cell / 24)]}, ${hour} h à ${(hour + 1) % 24} h`;
}

export function hourCount(messages: number, step: number): string {
  return messages === 0 ? `moins de ${step} messages` : `${figure(messages)} à ${figure(messages + step - 1)} messages`;
}

export function heat(messages: number, highest: number): number {
  return messages <= 0 || highest <= 0 ? 0 : Math.min(Math.ceil((messages / highest) * 4), 4);
}

export function cellAfter(cell: number, key: string): number | null {
  const day = Math.floor(cell / 24);
  const hour = cell % 24;
  switch (key) {
    case "ArrowRight":
      return day * 24 + Math.min(hour + 1, 23);
    case "ArrowLeft":
      return day * 24 + Math.max(hour - 1, 0);
    case "ArrowDown":
      return Math.min(day + 1, 6) * 24 + hour;
    case "ArrowUp":
      return Math.max(day - 1, 0) * 24 + hour;
    case "Home":
      return day * 24;
    case "End":
      return day * 24 + 23;
    default:
      return null;
  }
}

export function inviteNames(invites: readonly InsightsInvite[]): { name: string; code: string | null }[] {
  let unnamed = 0;
  return invites.map((invite) => {
    if (invite.code) {
      return { name: invite.vanity ? "Adresse personnalisée" : "Invitation", code: invite.code };
    }
    if (invite.vanity) {
      return { name: "Adresse personnalisée", code: null };
    }
    unnamed += 1;
    return { name: `Invitation ${unnamed}`, code: null };
  });
}
