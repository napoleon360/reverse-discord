import { absoluteUrl } from "./api";
import type { Id, User } from "./api";
import { pickPicture } from "./avatarPick";
import type { PictureMotion } from "./avatarPick";
import { safeHttpUrl } from "./markdown";
import { displayNow } from "./displayPrefs";
import type { ClockFormat, Locale } from "./displayPrefs";

const RCORD_EPOCH_MS = 1_767_225_600_000n;
const CODE_SEPARATORS = /[\s\u2010-\u2014\u2212-]+/g;
const AVATAR_TONES: ReadonlyArray<readonly [number, number]> = [
  [210, 45],
  [265, 45],
  [330, 45],
  [15, 45],
  [45, 34],
  [150, 32],
  [185, 33],
  [290, 45],
];

export function compactCode(code: string): string {
  return code.replace(CODE_SEPARATORS, "");
}

export function snowflakeDate(id: Id): Date | null {
  if (!/^\d+$/.test(id)) {
    return null;
  }
  const milliseconds = (BigInt(id) >> 22n) + RCORD_EPOCH_MS;
  return new Date(Number(milliseconds));
}

export function localeTag(locale: Locale = displayNow().locale): string {
  return locale === "en" ? "en-GB" : "fr-FR";
}

export function formatTime(
  id: Id,
  clock: ClockFormat = displayNow().chat.clock,
  locale: Locale = displayNow().locale,
): string {
  const date = snowflakeDate(id);
  if (date === null) {
    return "";
  }
  const today = new Date();
  const sameDay =
    date.getFullYear() === today.getFullYear() &&
    date.getMonth() === today.getMonth() &&
    date.getDate() === today.getDate();
  const tag = localeTag(locale);
  const time = date.toLocaleTimeString(tag, { hour: "2-digit", minute: "2-digit", hour12: clock === "12h" });
  return sameDay ? time : `${date.toLocaleDateString(tag)} ${time}`;
}

export function displayName(user: User | null | undefined, fallbackId: Id | null = null): string {
  if (user) {
    return user.display_name ?? user.username;
  }
  return fallbackId === null ? "Utilisateur inconnu" : `Utilisateur ${fallbackId}`;
}

export function handleOf(user: User | null | undefined): string {
  return user && user.display_name && user.display_name !== user.username ? `@${user.username}` : "";
}

export function initials(name: string): string {
  const letters = name
    .split(/\s+/)
    .filter((word) => word !== "")
    .slice(0, 2)
    .map((word) => Array.from(word)[0]?.toUpperCase() ?? "")
    .join("");
  return letters === "" ? "?" : letters;
}

export function accentColor(id: Id): string {
  let hash = 0;
  for (const character of id) {
    hash = (hash * 31 + character.charCodeAt(0)) % 9973;
  }
  const [hue, lightness] = AVATAR_TONES[hash % AVATAR_TONES.length];
  return `hsl(${hue} 55% ${lightness}%)`;
}

export function compareIds(left: Id, right: Id): number {
  if (left.length !== right.length) {
    return left.length - right.length;
  }
  return left < right ? -1 : left > right ? 1 : 0;
}

export function latestId(left: Id | null, right: Id | null): Id | null {
  if (left === null) {
    return right;
  }
  if (right === null) {
    return left;
  }
  return compareIds(left, right) >= 0 ? left : right;
}

export function formatBytes(size: number): string {
  if (!Number.isFinite(size) || size < 0) {
    return "";
  }
  if (size < 1024) {
    return `${Math.round(size)} o`;
  }
  const units = ["Kio", "Mio", "Gio"];
  let value = size / 1024;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  const digits = value >= 100 ? 0 : 1;
  return `${value.toLocaleString("fr-FR", { maximumFractionDigits: digits })} ${units[unit]}`;
}

export const OFFICIAL_AVATAR = "/brand/rcord-official.svg";

export function avatarSource(url: string | null | undefined): string | null {
  return safeHttpUrl(absoluteUrl(url));
}

export function avatarPicture(url: string | null | undefined, options: PictureMotion): string | null {
  return pickPicture(avatarSource(url), options);
}

export function formatDate(seconds: number | null | undefined): string {
  if (typeof seconds !== "number" || !Number.isFinite(seconds)) {
    return "";
  }
  return new Date(seconds * 1000).toLocaleString(localeTag());
}

export function formatDuration(totalSeconds: number): string {
  const seconds = Math.max(Math.floor(totalSeconds), 0);
  const days = Math.floor(seconds / 86_400);
  const hours = Math.floor((seconds % 86_400) / 3_600);
  const minutes = Math.floor((seconds % 3_600) / 60);
  if (days > 0) {
    return `${days} j ${hours} h`;
  }
  if (hours > 0) {
    return `${hours} h ${minutes} min`;
  }
  return minutes > 0 ? `${minutes} min` : `${seconds} s`;
}
