export type Id = string;

export type User = {
  id: Id;
  username: string;
  display_name: string | null;
  avatar_url: string | null;
};

export type Session = { token: string; user: User };

export type Guild = { id: Id; name: string; owner_id: Id };

export type ChannelKind = "text" | "voice" | "category";

export type Channel = {
  id: Id;
  guild_id: Id;
  name: string;
  kind: ChannelKind;
  parent_id: Id | null;
  position: number;
};

export type Message = {
  id: Id;
  channel_id: Id;
  author_id: Id;
  content: string;
  edited: boolean;
  reply_to: Id | null;
};

export type Invite = { code: string; guild_id: Id };

export type VoiceServer = {
  guild_id: Id;
  channel_id: Id;
  endpoint: string | null;
  token: string | null;
  ssrc: number;
  participants: Id[];
  ice_servers: string[];
};

export class ApiError extends Error {
  status: number;
  code: number | null;

  constructor(status: number, code: number | null, message: string) {
    super(message);
    this.name = "ApiError";
    this.status = status;
    this.code = code;
  }
}

export const DEFAULT_BASE_URL = "http://127.0.0.1:8080";

const ID_KEY = /^(id|\w+_id|reply_to)$/;
const ID_FIELD = /"(guild_id|channel_id|parent_id|reply_to|message_id|user_id)":"(\d+)"/g;
const LARGE_INTEGER = /^\d{16,}$/;
const NUMBER_CHARACTER = /[0-9.eE+-]/;

let baseUrl = DEFAULT_BASE_URL;
let token: string | null = null;

export function normalizeBaseUrl(raw: string): string {
  const trimmed = raw.trim().replace(/\/+$/, "");
  if (!/^https?:\/\/[^\s/]+/.test(trimmed)) {
    throw new Error("L'adresse du serveur doit commencer par http:// ou https://");
  }
  return trimmed;
}

export function configure(options: { baseUrl?: string; token?: string | null }): void {
  if (options.baseUrl !== undefined) {
    baseUrl = normalizeBaseUrl(options.baseUrl);
  }
  if (options.token !== undefined) {
    token = options.token;
  }
}

export function getBaseUrl(): string {
  return baseUrl;
}

export function getToken(): string | null {
  return token;
}

export function gatewayUrl(): string {
  return `${baseUrl.replace(/^http/, "ws")}/gateway`;
}

function quoteLargeIntegers(text: string): string {
  const parts: string[] = [];
  const length = text.length;
  let start = 0;
  let index = 0;
  while (index < length) {
    const character = text[index];
    if (character === '"') {
      index += 1;
      while (index < length && text[index] !== '"') {
        index += text[index] === "\\" ? 2 : 1;
      }
      index += 1;
    } else if (character === "-" || (character >= "0" && character <= "9")) {
      let end = index + 1;
      while (end < length && NUMBER_CHARACTER.test(text[end])) {
        end += 1;
      }
      const literal = text.slice(index, end);
      if (LARGE_INTEGER.test(literal)) {
        parts.push(text.slice(start, index), `"${literal}"`);
        start = end;
      }
      index = end;
    } else {
      index += 1;
    }
  }
  parts.push(text.slice(start));
  return parts.join("");
}

export function parseJson<T>(text: string): T {
  return JSON.parse(quoteLargeIntegers(text), (key: string, value: unknown) =>
    typeof value === "number" && ID_KEY.test(key) ? String(value) : value,
  ) as T;
}

export function encodeBody(body: unknown): string {
  return JSON.stringify(body).replace(ID_FIELD, '"$1":$2');
}

function idSegment(id: Id): string {
  if (!/^\d+$/.test(id)) {
    throw new Error("Identifiant invalide");
  }
  return id;
}

function toApiError(status: number, text: string): ApiError {
  try {
    const parsed = JSON.parse(text) as { code?: unknown; message?: unknown };
    if (typeof parsed.message === "string") {
      const code = typeof parsed.code === "number" ? parsed.code : null;
      return new ApiError(status, code, parsed.message);
    }
  } catch {
    return new ApiError(status, null, text.trim() || `Erreur HTTP ${status}`);
  }
  return new ApiError(status, null, text.trim() || `Erreur HTTP ${status}`);
}

async function request<T>(
  method: string,
  path: string,
  body?: unknown,
  authenticated = true,
): Promise<T> {
  const headers: Record<string, string> = {};
  if (body !== undefined) {
    headers["content-type"] = "application/json";
  }
  if (authenticated && token) {
    headers["authorization"] = `Bearer ${token}`;
  }
  const response = await fetch(`${baseUrl}/api/v1${path}`, {
    method,
    headers,
    body: body === undefined ? undefined : encodeBody(body),
  });
  const text = await response.text();
  if (!response.ok) {
    throw toApiError(response.status, text);
  }
  const contentType = response.headers.get("content-type") ?? "";
  if (!contentType.includes("application/json")) {
    return undefined as unknown as T;
  }
  return parseJson<T>(text);
}

export async function register(username: string, password: string): Promise<Session> {
  const session = await request<Session>("POST", "/auth/register", { username, password }, false);
  token = session.token;
  return session;
}

export async function login(username: string, password: string): Promise<Session> {
  const session = await request<Session>("POST", "/auth/login", { username, password }, false);
  token = session.token;
  return session;
}

export async function logout(): Promise<void> {
  try {
    await request<void>("POST", "/auth/logout");
  } finally {
    token = null;
  }
}

export function me(): Promise<User> {
  return request<User>("GET", "/users/me");
}

export function listGuilds(): Promise<Guild[]> {
  return request<Guild[]>("GET", "/guilds");
}

export function createGuild(name: string): Promise<Guild> {
  return request<Guild>("POST", "/guilds", { name });
}

export function listMembers(guildId: Id): Promise<User[]> {
  return request<User[]>("GET", `/guilds/${idSegment(guildId)}/members`);
}

export function listChannels(guildId: Id): Promise<Channel[]> {
  return request<Channel[]>("GET", `/guilds/${idSegment(guildId)}/channels`);
}

export function createChannel(
  guildId: Id,
  name: string,
  kind: ChannelKind,
  parentId: Id | null = null,
): Promise<Channel> {
  return request<Channel>("POST", `/guilds/${idSegment(guildId)}/channels`, {
    name,
    kind,
    parent_id: parentId,
  });
}

export function createInvite(
  guildId: Id,
  options: { maxUses?: number; ttlSecs?: number } = {},
): Promise<Invite> {
  return request<Invite>("POST", `/guilds/${idSegment(guildId)}/invites`, {
    max_uses: options.maxUses ?? null,
    ttl_secs: options.ttlSecs ?? null,
  });
}

export function joinInvite(code: string): Promise<Invite> {
  return request<Invite>("POST", `/invites/${encodeURIComponent(code.trim())}`);
}

export function listMessages(channelId: Id, before: Id | null = null, limit = 50): Promise<Message[]> {
  const query = new URLSearchParams({ limit: String(limit) });
  if (before !== null) {
    query.set("before", idSegment(before));
  }
  return request<Message[]>("GET", `/channels/${idSegment(channelId)}/messages?${query}`);
}

export function sendMessage(
  channelId: Id,
  content: string,
  replyTo: Id | null = null,
): Promise<Message> {
  return request<Message>("POST", `/channels/${idSegment(channelId)}/messages`, {
    content,
    reply_to: replyTo,
  });
}

export function editMessage(channelId: Id, messageId: Id, content: string): Promise<void> {
  const path = `/channels/${idSegment(channelId)}/messages/${idSegment(messageId)}`;
  return request<void>("PATCH", path, { content, reply_to: null });
}

export function deleteMessage(channelId: Id, messageId: Id): Promise<void> {
  const path = `/channels/${idSegment(channelId)}/messages/${idSegment(messageId)}`;
  return request<void>("DELETE", path);
}

export async function joinVoice(guildId: Id, channelId: Id): Promise<VoiceServer> {
  const server = await request<VoiceServer>("POST", "/voice/join", {
    guild_id: idSegment(guildId),
    channel_id: idSegment(channelId),
  });
  const participants: unknown[] = Array.isArray(server.participants) ? server.participants : [];
  const iceServers: unknown[] = Array.isArray(server.ice_servers) ? server.ice_servers : [];
  return {
    ...server,
    endpoint: server.endpoint ?? null,
    token: server.token ?? null,
    participants: participants.map(String).filter((id) => /^\d+$/.test(id)),
    ice_servers: iceServers.filter((url): url is string => typeof url === "string"),
  };
}

export function leaveVoice(): Promise<void> {
  return request<void>("POST", "/voice/leave");
}
