export const BRIDGE_VERSION = 1;
export const BRIDGE_TOKEN_BYTES = 32;
export const BRIDGE_TOKEN_PARAM = "rcord_token";
export const BRIDGE_TOKEN_PATTERN = /^[0-9a-f]{64}$/;
export const FRAME_SANDBOX = "allow-scripts allow-forms allow-pointer-lock";
export const FRAME_ALLOW = "autoplay";
export const FRAME_REFERRER_POLICY = "no-referrer";
export const FORBIDDEN_SANDBOX_FLAGS = [
  "allow-same-origin",
  "allow-top-navigation",
  "allow-top-navigation-by-user-activation",
  "allow-top-navigation-to-custom-protocols",
  "allow-popups",
  "allow-popups-to-escape-sandbox",
  "allow-modals",
  "allow-downloads",
] as const;
export const BRIDGE_RATE_LIMIT = 60;
export const BRIDGE_RATE_WINDOW_MS = 1_000;
export const BRIDGE_ACTION_MAX_BYTES = 16 * 1024;
export const BRIDGE_MESSAGE_MAX_BYTES = 32 * 1024;

export const BRIDGE_REQUESTS = ["ready", "getContext", "sendAction", "setReady", "requestLeave", "authorize"] as const;

const REQUEST_KEYS: readonly string[] = ["rcord", "token", "id", "type", "payload"];

export type BridgeRequestType = (typeof BRIDGE_REQUESTS)[number];

export type BridgeRequest = {
  id: number;
  type: BridgeRequestType;
  payload: unknown;
};

export type BridgeEventName = "context" | "action" | "state" | "rejected" | "layout" | "closed";

export type BridgeIncoming = { source: unknown; data: unknown };

export type CatalogEntry = {
  activity_id: string;
  name: string;
  description?: string;
  kind: "game" | "collaborative" | "application";
  launch: "session" | "panel";
  min_players: number;
  max_players: number;
  duration_minutes?: number | null;
  voice_only?: boolean;
  spectators?: boolean;
  single_per_channel?: boolean;
  application_id?: string | null;
  entry_url?: string | null;
  origin?: string | null;
  icon_url?: string | null;
};

export type ApprovedEntry = { url: string; origin: string };

type RandomSource = (bytes: Uint8Array) => Uint8Array;

export function createBridgeToken(random: RandomSource = (bytes) => crypto.getRandomValues(bytes)): string {
  const bytes = random(new Uint8Array(BRIDGE_TOKEN_BYTES));
  let token = "";
  for (const byte of bytes) {
    token += byte.toString(16).padStart(2, "0");
  }
  return token;
}

export function tokensMatch(given: unknown, expected: string): boolean {
  if (typeof given !== "string" || given.length !== expected.length || !BRIDGE_TOKEN_PATTERN.test(expected)) {
    return false;
  }
  let difference = 0;
  for (let index = 0; index < expected.length; index += 1) {
    difference |= given.charCodeAt(index) ^ expected.charCodeAt(index);
  }
  return difference === 0;
}

function publicHttpsOrigin(address: string): string | null {
  let url: URL;
  try {
    url = new URL(address);
  } catch {
    return null;
  }
  const hostname = url.hostname;
  const named = /^[a-z0-9-]+(\.[a-z0-9-]+)+$/.test(hostname) && /[a-z]/.test(hostname.split(".").at(-1) ?? "");
  if (url.protocol !== "https:" || url.username !== "" || url.password !== "" || url.port !== "" || !named) {
    return null;
  }
  return address.includes("#") ? null : url.origin;
}

export function approvedEntry(catalog: readonly CatalogEntry[], activityId: string): ApprovedEntry | null {
  const entry = catalog.find((candidate) => candidate.activity_id === activityId);
  if (
    entry === undefined ||
    entry.kind !== "application" ||
    !activityId.startsWith("app:") ||
    typeof entry.entry_url !== "string" ||
    typeof entry.origin !== "string"
  ) {
    return null;
  }
  const origin = publicHttpsOrigin(entry.entry_url);
  return origin !== null && origin === entry.origin ? { url: entry.entry_url, origin } : null;
}

export function frameUrl(entry: ApprovedEntry, token: string): string | null {
  if (!BRIDGE_TOKEN_PATTERN.test(token) || publicHttpsOrigin(entry.url) !== entry.origin) {
    return null;
  }
  return `${entry.url}#${BRIDGE_TOKEN_PARAM}=${token}`;
}

export function publicAddress(path: string | null, origin: string): string | null {
  if (path === null || path === "") {
    return null;
  }
  try {
    const resolved = new URL(path, origin);
    return resolved.protocol === "https:" || resolved.protocol === "http:" ? resolved.href : null;
  } catch {
    return null;
  }
}

export function sandboxIsStrict(sandbox: string): boolean {
  const flags = sandbox.split(/\s+/).filter((flag) => flag !== "");
  return (
    flags.length === 3 &&
    FRAME_SANDBOX.split(" ").every((flag) => flags.includes(flag)) &&
    !FORBIDDEN_SANDBOX_FLAGS.some((flag) => flags.includes(flag))
  );
}

export function jsonBytes(value: unknown): number {
  let text: string | undefined;
  try {
    text = JSON.stringify(value);
  } catch {
    return Number.POSITIVE_INFINITY;
  }
  return text === undefined ? Number.POSITIVE_INFINITY : new TextEncoder().encode(text).length;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

export function parseBridgeRequest(data: unknown): BridgeRequest | null {
  if (!isRecord(data) || data.rcord !== BRIDGE_VERSION) {
    return null;
  }
  const { id, type } = data;
  if (typeof id !== "number" || !Number.isSafeInteger(id) || id < 1) {
    return null;
  }
  const known = BRIDGE_REQUESTS.find((candidate) => candidate === type);
  if (known === undefined) {
    return null;
  }
  if (Object.keys(data).some((key) => !REQUEST_KEYS.includes(key))) {
    return null;
  }
  const payload = data.payload;
  if (known === "sendAction") {
    if (payload === undefined || jsonBytes(payload) > BRIDGE_ACTION_MAX_BYTES) {
      return null;
    }
  } else if (known === "setReady") {
    if (!isRecord(payload) || typeof payload.ready !== "boolean" || Object.keys(payload).length !== 1) {
      return null;
    }
  } else if (payload !== undefined) {
    return null;
  }
  return { id, type: known, payload };
}

export class BridgeGate {
  readonly token: string;
  private readonly limit: number;
  private readonly windowMs: number;
  private windowStart = Number.NEGATIVE_INFINITY;
  private hits = 0;
  dropped = 0;

  constructor(token: string, limit = BRIDGE_RATE_LIMIT, windowMs = BRIDGE_RATE_WINDOW_MS) {
    if (!BRIDGE_TOKEN_PATTERN.test(token)) {
      throw new Error("a bridge token is 256 bits of lowercase hexadecimal");
    }
    this.token = token;
    this.limit = limit;
    this.windowMs = windowMs;
  }

  admit(event: BridgeIncoming, frame: unknown, now: number): BridgeRequest | null {
    if (frame === null || frame === undefined || event.source !== frame) {
      return null;
    }
    const data = event.data;
    if (!isRecord(data) || !tokensMatch(data.token, this.token) || jsonBytes(data) > BRIDGE_MESSAGE_MAX_BYTES) {
      this.dropped += 1;
      return null;
    }
    if (now - this.windowStart >= this.windowMs) {
      this.windowStart = now;
      this.hits = 0;
    }
    if (this.hits >= this.limit) {
      this.dropped += 1;
      return null;
    }
    this.hits += 1;
    const request = parseBridgeRequest(data);
    if (request === null) {
      this.dropped += 1;
    }
    return request;
  }
}

export type BridgeLayout = "focused" | "pip" | "fullscreen";

export type ContextUser = {
  id: string;
  username: string;
  display_name: string | null;
  avatar_url: string | null;
};

export type ContextChannel = {
  id: string;
  name: string;
  kind: "text" | "voice" | "dm" | "group";
  guild_id: string | null;
  guild_name: string | null;
};

export type ContextSession = {
  session_id: string;
  activity_id: string;
  host_id: string;
  state: string;
  participants: ReadonlyArray<{ user_id: string; role: string; ready?: boolean; connected?: boolean }>;
  max_players: number;
  settings?: unknown;
  shared_state?: unknown;
};

export type ContextInput = {
  session: ContextSession;
  selfId: string;
  user: (id: string) => ContextUser | null;
  channel: ContextChannel;
  locale: string;
  theme: string;
  layout: BridgeLayout;
};

function plainRecord(value: unknown): Record<string, unknown> {
  if (!isRecord(value)) {
    return {};
  }
  try {
    const copy: unknown = JSON.parse(JSON.stringify(value));
    return isRecord(copy) ? copy : {};
  } catch {
    return {};
  }
}

export function buildContext(input: ContextInput): Record<string, unknown> | null {
  const { session, selfId } = input;
  const participants = session.participants.map((seat) => {
    const known = input.user(seat.user_id);
    return {
      id: seat.user_id,
      username: known?.username ?? "",
      display_name: known?.display_name ?? null,
      avatar_url: known?.avatar_url ?? null,
      role: seat.role === "player" ? "player" : "spectator",
      ready: seat.ready === true,
      connected: seat.connected === true,
      host: seat.user_id === session.host_id,
    };
  });
  const self = participants.find((entry) => entry.id === selfId);
  if (self === undefined) {
    return null;
  }
  return {
    version: BRIDGE_VERSION,
    session_id: session.session_id,
    activity_id: session.activity_id,
    channel: {
      id: input.channel.id,
      name: input.channel.name,
      kind: input.channel.kind,
      guild_id: input.channel.guild_id,
      guild_name: input.channel.guild_name,
    },
    user: self,
    participants,
    state: session.state,
    max_players: session.max_players,
    settings: plainRecord(session.settings),
    shared_state: plainRecord(session.shared_state),
    locale: input.locale,
    theme: input.theme,
    layout: input.layout,
  };
}

export class BridgeRefusal extends Error {
  readonly code: string;

  constructor(code: string, message: string) {
    super(message);
    this.name = "BridgeRefusal";
    this.code = code;
  }
}

export type BridgeHandlers = {
  context: () => Record<string, unknown> | null;
  action: (payload: unknown) => boolean;
  setReady: (ready: boolean) => Promise<void>;
  leave: () => void;
  authorize: () => Promise<{ code: string; expires_in: number }>;
};

export class BridgeHost {
  readonly gate: BridgeGate;
  private readonly post: (message: Record<string, unknown>) => void;
  private readonly handlers: BridgeHandlers;
  private greeted = false;
  private epoch = 0;

  constructor(token: string, post: (message: Record<string, unknown>) => void, handlers: BridgeHandlers) {
    this.gate = new BridgeGate(token);
    this.post = post;
    this.handlers = handlers;
  }

  get ready(): boolean {
    return this.greeted;
  }

  reset(): void {
    this.greeted = false;
    this.epoch += 1;
  }

  emit(event: BridgeEventName, data: Record<string, unknown>): boolean {
    if (!this.greeted) {
      return false;
    }
    this.post(bridgeEvent(event, data));
    return true;
  }

  receive(event: BridgeIncoming, frame: unknown, now: number): boolean {
    const request = this.gate.admit(event, frame, now);
    if (request === null) {
      return false;
    }
    if (request.type === "ready") {
      const context = this.handlers.context();
      if (context === null) {
        this.post(bridgeFailure(request.id, "unavailable", "the session is over"));
        return true;
      }
      this.greeted = true;
      this.post(bridgeResponse(request.id, context));
      return true;
    }
    if (!this.greeted) {
      this.post(bridgeFailure(request.id, "not_ready", "call ready() first"));
      return true;
    }
    if (request.type === "getContext") {
      const context = this.handlers.context();
      this.post(
        context === null
          ? bridgeFailure(request.id, "unavailable", "the session is over")
          : bridgeResponse(request.id, context),
      );
    } else if (request.type === "sendAction") {
      this.post(
        this.handlers.action(request.payload)
          ? bridgeResponse(request.id, null)
          : bridgeFailure(request.id, "unavailable", "the host is offline"),
      );
    } else if (request.type === "requestLeave") {
      this.post(bridgeResponse(request.id, null));
      this.handlers.leave();
    } else if (request.type === "setReady") {
      const wanted = isRecord(request.payload) && request.payload.ready === true;
      this.settle(request.id, this.handlers.setReady(wanted));
    } else {
      this.settle(request.id, this.handlers.authorize());
    }
    return true;
  }

  private settle(id: number, work: Promise<unknown>): void {
    const epoch = this.epoch;
    work.then(
      (result) => {
        if (epoch === this.epoch) {
          this.post(bridgeResponse(id, result));
        }
      },
      (failure: unknown) => {
        if (epoch === this.epoch) {
          const refusal = failure instanceof BridgeRefusal ? failure : new BridgeRefusal("refused", "the request was refused");
          this.post(bridgeFailure(id, refusal.code, refusal.message));
        }
      },
    );
  }
}

export function bridgeResponse(id: number, result: unknown): Record<string, unknown> {
  return { rcord: BRIDGE_VERSION, type: "response", id, ok: true, result: result ?? null };
}

export function bridgeFailure(id: number, code: string, message: string): Record<string, unknown> {
  return { rcord: BRIDGE_VERSION, type: "response", id, ok: false, error: { code, message } };
}

export function bridgeEvent(event: BridgeEventName, data: Record<string, unknown>): Record<string, unknown> {
  return { rcord: BRIDGE_VERSION, type: "event", event, data };
}
