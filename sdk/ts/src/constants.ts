export const Intents = {
  GUILDS: 1 << 0,
  GUILD_MEMBERS: 1 << 1,
  GUILD_VOICE_STATES: 1 << 7,
  GUILD_MESSAGES: 1 << 9,
  GUILD_REACTIONS: 1 << 10,
  DIRECT_MESSAGES: 1 << 12,
  MESSAGE_CONTENT: 1 << 15,
} as const;

export const DEFAULT_INTENTS = Intents.GUILDS | Intents.GUILD_MESSAGES;

export const Opcode = {
  DISPATCH: 0,
  HEARTBEAT: 1,
  IDENTIFY: 2,
  PRESENCE_UPDATE: 3,
  RESUME: 6,
  RECONNECT: 7,
  INVALID_SESSION: 9,
  HELLO: 10,
  HEARTBEAT_ACK: 11,
} as const;

export const CloseCode = {
  HEARTBEAT_TIMEOUT: 4009,
  SESSION_REPLACED: 4010,
  RATE_LIMITED: 4008,
  RECONNECT_BACKOFF: 4013,
  TOO_MANY_SESSIONS: 4014,
} as const;

export const Permissions = {
  VIEW_CHANNEL: 1 << 0,
  SEND_MESSAGES: 1 << 1,
  MANAGE_MESSAGES: 1 << 2,
  CONNECT: 1 << 3,
  SPEAK: 1 << 4,
  MANAGE_CHANNELS: 1 << 7,
  MANAGE_GUILD: 1 << 8,
  KICK_MEMBERS: 1 << 9,
  BAN_MEMBERS: 1 << 10,
  ADMINISTRATOR: 1 << 11,
  ATTACH_FILES: 1 << 12,
  ADD_REACTIONS: 1 << 13,
  MENTION_EVERYONE: 1 << 15,
  MANAGE_WEBHOOKS: 1 << 20,
} as const;

export const RCORD_EPOCH_MS = 1_767_225_600_000n;

export const API_PREFIX = "/api/v1";

export function snowflakeTime(id: string): number {
  return Number((BigInt(id) >> 22n) + RCORD_EPOCH_MS);
}

export function normalizeBaseUrl(raw: string): string {
  const trimmed = raw.trim().replace(/\/+$/, "");
  const url = new URL(trimmed);
  if (url.protocol !== "http:" && url.protocol !== "https:") {
    throw new TypeError(`baseUrl must start with http:// or https://, got ${raw}`);
  }
  return trimmed.replace(/\/api\/v1$/, "");
}

export function isCleartextRemote(raw: string): boolean {
  const url = new URL(raw);
  return (url.protocol === "http:" || url.protocol === "ws:") && !["localhost", "127.0.0.1", "[::1]"].includes(url.hostname);
}

export function gatewayUrlOf(baseUrl: string): string {
  const url = new URL(normalizeBaseUrl(baseUrl));
  url.protocol = url.protocol === "https:" ? "wss:" : "ws:";
  url.pathname = `${url.pathname.replace(/\/+$/, "")}/gateway`;
  url.search = "";
  return url.toString();
}
