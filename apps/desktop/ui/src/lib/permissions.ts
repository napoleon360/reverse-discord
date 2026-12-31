import type { Role } from "./api";

export const VIEW_CHANNEL = 1 << 0;
export const SEND_MESSAGES = 1 << 1;
export const MANAGE_MESSAGES = 1 << 2;
export const CONNECT = 1 << 3;
export const SPEAK = 1 << 4;
export const MUTE_MEMBERS = 1 << 5;
export const MOVE_MEMBERS = 1 << 6;
export const MANAGE_CHANNELS = 1 << 7;
export const MANAGE_GUILD = 1 << 8;
export const KICK_MEMBERS = 1 << 9;
export const BAN_MEMBERS = 1 << 10;
export const ADMINISTRATOR = 1 << 11;
export const ATTACH_FILES = 1 << 12;
export const ADD_REACTIONS = 1 << 13;
export const STREAM = 1 << 14;
export const MENTION_EVERYONE = 1 << 15;
export const DEAFEN_MEMBERS = 1 << 16;
export const MODERATE_MEMBERS = 1 << 17;
export const VIEW_AUDIT_LOG = 1 << 18;
export const PRIORITY_SPEAKER = 1 << 19;
export const MANAGE_WEBHOOKS = 1 << 20;
export const MANAGE_NICKNAMES = 1 << 21;
export const MANAGE_ROLES = 1 << 22;
export const USE_SOUNDBOARD = 1 << 23;
export const USE_EXTERNAL_APPS = 1 << 24;

export const ALL_PERMISSIONS = (1 << 25) - 1;

export const MODERATION_PERMISSIONS =
  MANAGE_MESSAGES | KICK_MEMBERS | BAN_MEMBERS | MODERATE_MEMBERS | ADMINISTRATOR;

export const AUDITED_PERMISSIONS =
  MANAGE_GUILD |
  MANAGE_CHANNELS |
  MANAGE_MESSAGES |
  KICK_MEMBERS |
  BAN_MEMBERS |
  MODERATE_MEMBERS |
  MUTE_MEMBERS |
  DEAFEN_MEMBERS |
  MOVE_MEMBERS |
  MANAGE_NICKNAMES |
  MANAGE_ROLES |
  ADMINISTRATOR;

export const CHANNEL_PERMISSIONS =
  VIEW_CHANNEL |
  SEND_MESSAGES |
  MANAGE_MESSAGES |
  CONNECT |
  SPEAK |
  MUTE_MEMBERS |
  DEAFEN_MEMBERS |
  MOVE_MEMBERS |
  ATTACH_FILES |
  ADD_REACTIONS |
  STREAM |
  MENTION_EVERYONE |
  PRIORITY_SPEAKER |
  MANAGE_ROLES |
  USE_SOUNDBOARD |
  USE_EXTERNAL_APPS;

export function grants(mask: number, required: number): boolean {
  return (mask & ADMINISTRATOR) !== 0 || (mask & required) === required;
}

export function grantsAny(mask: number, candidates: number): boolean {
  return (mask & ADMINISTRATOR) !== 0 || (mask & candidates) !== 0;
}

export function withFlag(mask: number, bit: number, enabled: boolean): number {
  return enabled ? mask | bit : mask & ~bit;
}

export function colorToHex(color: number): string {
  const bounded = Math.min(Math.max(Math.trunc(color), 0), 0xffffff);
  return `#${bounded.toString(16).padStart(6, "0")}`;
}

export function roleColor(color: number): string | null {
  return color > 0 ? colorToHex(color) : null;
}

export function rolePaint(role: Pick<Role, "color" | "color_secondary" | "style">): string | null {
  const color = roleColor(role.color);
  if (color === null || (role.style ?? "solid") === "solid") {
    return color;
  }
  return `${color} ${role.style === "gradient" ? colorToHex(role.color_secondary ?? role.color) : "sheen"}`;
}
