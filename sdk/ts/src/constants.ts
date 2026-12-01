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
  VOICE_STATE_UPDATE: 4,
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
  MUTE_MEMBERS: 1 << 5,
  MOVE_MEMBERS: 1 << 6,
  MANAGE_CHANNELS: 1 << 7,
  MANAGE_GUILD: 1 << 8,
  KICK_MEMBERS: 1 << 9,
  BAN_MEMBERS: 1 << 10,
  ADMINISTRATOR: 1 << 11,
  ATTACH_FILES: 1 << 12,
  ADD_REACTIONS: 1 << 13,
  STREAM: 1 << 14,
  MENTION_EVERYONE: 1 << 15,
  DEAFEN_MEMBERS: 1 << 16,
  MODERATE_MEMBERS: 1 << 17,
  VIEW_AUDIT_LOG: 1 << 18,
  PRIORITY_SPEAKER: 1 << 19,
  MANAGE_WEBHOOKS: 1 << 20,
  MANAGE_NICKNAMES: 1 << 21,
} as const;

export const RateLimits = {
  BOT_REST_REQUESTS: 20,
  BOT_REST_WINDOW_MS: 10_000,
  GATEWAY_FRAMES_PER_MINUTE: 120,
  GATEWAY_SESSIONS_MAX: 2,
  IDENTIFY_BURST: 3,
  IDENTIFY_WINDOW_MS: 30_000,
  INTERACTION_DEADLINE_MS: 5_000,
  INTERACTION_TOKEN_TTL_MS: 900_000,
  AUTOCOMPLETE_WAIT_MS: 3_000,
  FOLLOWUPS_MAX: 10,
  MODAL_TTL_MS: 600_000,
} as const;

export const ErrorCodes = {
  FORBIDDEN: 40003,
  NOT_FOUND: 40004,
  RATE_LIMITED: 40029,
  SLOWMODE: 40031,
  VOICE_CHANNEL_FULL: 40032,
  TIMED_OUT: 40035,
  APPLICATION_LIMIT: 40040,
  APPLICATION_OFFLINE: 40041,
  APP_ONLY: 40044,
  APP_CHANNEL_REFUSED: 40045,
  MEDIA_URL_REFUSED: 40046,
  COMMAND_LIMIT: 40047,
  BOT_PEER_REFUSED: 40048,
  INTERACTION_ANSWERED: 40049,
  BOT_VOICE_REFUSED: 40087,
  BOT_VOICE_CROWDED: 40088,
  FOLLOWUP_LIMIT: 40089,
  MODAL_INVALID: 40090,
  MANAGED_ROLE: 40097,
  ANIMATION_TOO_LARGE: 40098,
  IMAGE_TOO_LARGE: 40099,
  IMAGE_UNREADABLE: 40100,
} as const;

export const TERMINAL_VOICE_CODES: ReadonlySet<number> = new Set([
  ErrorCodes.BOT_VOICE_REFUSED,
  ErrorCodes.BOT_VOICE_CROWDED,
  ErrorCodes.VOICE_CHANNEL_FULL,
  ErrorCodes.TIMED_OUT,
  ErrorCodes.NOT_FOUND,
]);

export const TIMEOUT_DURATIONS = [60, 600, 3_600, 86_400] as const;

export type TimeoutDuration = (typeof TIMEOUT_DURATIONS)[number];

export function isTimeoutDuration(seconds: number): seconds is TimeoutDuration {
  return (TIMEOUT_DURATIONS as readonly number[]).includes(seconds);
}

export const ALL_PERMISSIONS: number = Object.values(Permissions).reduce((all, bit) => all | bit, 0);

export function hasPermission(granted: number, wanted: number): boolean {
  if ((granted & Permissions.ADMINISTRATOR) !== 0) {
    return true;
  }
  return (granted & wanted) === wanted;
}

export const VoiceLimits = {
  FRAME_MS: 20,
  PACKET_MAX_BYTES: 1_276,
  FRAMES_PER_SECOND: 50,
  BURST: 10,
} as const;

export const OPUS_SILENCE = new Uint8Array([0xf8, 0xff, 0xfe]);

function frameDurationUs(config: number): number {
  if (config <= 11) {
    return [10_000, 20_000, 40_000, 60_000][config % 4] as number;
  }
  if (config <= 15) {
    return [10_000, 20_000][config % 2] as number;
  }
  return [2_500, 5_000, 10_000, 20_000][config % 4] as number;
}

export function opusPacketDurationUs(packet: Uint8Array): number | null {
  const toc = packet[0];
  if (toc === undefined) {
    return null;
  }
  const frame = frameDurationUs(toc >> 3);
  const code = toc & 0b11;
  let frames = 1;
  if (code === 1) {
    if (packet.length % 2 === 0) {
      return null;
    }
    frames = 2;
  } else if (code === 2) {
    const first = packet[1];
    if (first === undefined) {
      return null;
    }
    const length = first >= 252 ? first + 4 * (packet[2] ?? 0) : first;
    if (length > 1_275 || (first >= 252 ? 3 : 2) + length > packet.length) {
      return null;
    }
    frames = 2;
  } else if (code === 3) {
    frames = (packet[1] ?? 0) & 0b0011_1111;
    if (frames === 0) {
      return null;
    }
  }
  const total = frame * frames;
  return total <= 120_000 ? total : null;
}

export function isBotOpusPacket(packet: Uint8Array): boolean {
  return packet.length >= 1 && packet.length <= VoiceLimits.PACKET_MAX_BYTES && opusPacketDurationUs(packet) === 20_000;
}

export function voiceUrlOf(baseUrl: string, endpoint: string): string {
  const url = new URL(normalizeBaseUrl(baseUrl));
  url.protocol = url.protocol === "https:" ? "wss:" : "ws:";
  url.pathname = endpoint.startsWith("/") ? endpoint : `/${endpoint}`;
  url.search = "";
  return url.toString();
}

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

export function isLoopbackHost(hostname: string): boolean {
  const host = hostname.toLowerCase();
  return host === "localhost" || host.endsWith(".localhost") || host === "[::1]" || host === "::1" || /^127(\.\d{1,3}){3}$/.test(host);
}

export function isCleartextRemote(raw: string): boolean {
  const url = new URL(raw);
  return (url.protocol === "http:" || url.protocol === "ws:") && !isLoopbackHost(url.hostname);
}

export function requireSecureTransport(raw: string, allowInsecure: boolean): void {
  if (!allowInsecure && isCleartextRemote(raw)) {
    throw new TypeError(
      `${new URL(raw).host} is not loopback: a bot token only travels over https:// and wss://, pass allowInsecure: true only on a trusted test network`,
    );
  }
}

const WEBHOOK_TOKEN_PATH = /^(\/?webhooks\/[^/?#]+\/)([^/?#]+)/;

export function webhookSecretOf(path: string): string | null {
  return WEBHOOK_TOKEN_PATH.exec(path)?.[2] ?? null;
}

export function redactPath(path: string): string {
  return path.replace(WEBHOOK_TOKEN_PATH, "$1***");
}

export function hasDotSegment(path: string): boolean {
  const route = path.split(/[?#]/, 1)[0] ?? "";
  return route.split("/").some((part) => {
    const plain = part.replace(/%2e/gi, ".");
    return plain === "." || plain === "..";
  });
}

export function gatewayUrlOf(baseUrl: string): string {
  const url = new URL(normalizeBaseUrl(baseUrl));
  url.protocol = url.protocol === "https:" ? "wss:" : "ws:";
  url.pathname = `${url.pathname.replace(/\/+$/, "")}/gateway`;
  url.search = "";
  return url.toString();
}
