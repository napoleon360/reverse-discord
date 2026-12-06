export const BRIDGE_VERSION = 1;
export const TOKEN_PARAM = "rcord_token";
export const TOKEN_BYTES = 32;
export const TOKEN_PATTERN = /^[0-9a-f]{64}$/;
export const ACTION_MAX_BYTES = 16 * 1024;
export const DEFAULT_TIMEOUT_MS = 10_000;

export type ActivityRole = "player" | "spectator";
export type ActivityPhase = "lobby" | "playing" | "finished";
export type ActivityLayout = "focused" | "pip" | "fullscreen";
export type ChannelKind = "text" | "voice" | "dm" | "group";

export interface ActivityParticipant {
  id: string;
  username: string;
  display_name: string | null;
  avatar_url: string | null;
  role: ActivityRole;
  ready: boolean;
  connected: boolean;
  host: boolean;
}

export interface ActivityChannel {
  id: string;
  name: string;
  kind: ChannelKind;
  guild_id: string | null;
  guild_name: string | null;
}

export interface ActivityContext {
  version: number;
  session_id: string;
  activity_id: string;
  channel: ActivityChannel;
  user: ActivityParticipant;
  participants: ActivityParticipant[];
  state: ActivityPhase;
  max_players: number;
  settings: Record<string, unknown>;
  shared_state: Record<string, unknown>;
  locale: string;
  theme: string;
  layout: ActivityLayout;
}

export interface ActivityCode {
  code: string;
  expires_in: number;
}

export type ActivityEvent =
  | { type: "context"; data: ActivityContext }
  | { type: "action"; data: { user_id: string; seq: number; payload: unknown } }
  | { type: "state"; data: { user_id: string; seq: number; set: Record<string, unknown>; unset: string[] } }
  | { type: "rejected"; data: { reason: string } }
  | { type: "layout"; data: { layout: ActivityLayout } }
  | { type: "closed"; data: { reason: string } };

export type ActivityEventType = ActivityEvent["type"];

export type BridgeRequestType =
  | "ready"
  | "getContext"
  | "sendAction"
  | "setReady"
  | "requestLeave"
  | "authorize";

export interface BridgeRequest {
  rcord: number;
  token: string;
  id: number;
  type: BridgeRequestType;
  payload?: unknown;
}

export type BridgeErrorCode =
  | "missing_token"
  | "timeout"
  | "closed"
  | "payload_too_large"
  | "invalid_payload"
  | "refused"
  | "unavailable"
  | "rate_limited";

export class BridgeError extends Error {
  readonly code: string;

  constructor(code: string, message?: string) {
    super(message ?? code);
    this.name = "BridgeError";
    this.code = code;
  }
}

export interface BridgeMessageEvent {
  source: unknown;
  data: unknown;
}

export interface BridgeTarget {
  postMessage(message: unknown, targetOrigin: string): void;
}

export interface BridgeWindow {
  parent: BridgeTarget;
  location: { hash: string; pathname: string; search: string; ancestorOrigins?: ArrayLike<string> };
  history?: { replaceState(data: unknown, unused: string, url?: string): void };
  addEventListener(type: "message", listener: (event: BridgeMessageEvent) => void): void;
  removeEventListener(type: "message", listener: (event: BridgeMessageEvent) => void): void;
  setTimeout(handler: () => void, timeout: number): unknown;
  clearTimeout(handle: never): void;
}

export interface EmbeddedAppOptions {
  window?: BridgeWindow;
  timeoutMs?: number;
  hostOrigin?: string;
}

const EVENT_TYPES: readonly ActivityEventType[] = ["context", "action", "state", "rejected", "layout", "closed"];

export function tokenFromFragment(hash: string): string | null {
  const fragment = hash.startsWith("#") ? hash.slice(1) : hash;
  for (const pair of fragment.split("&")) {
    const cut = pair.indexOf("=");
    if (cut < 0 || pair.slice(0, cut) !== TOKEN_PARAM) {
      continue;
    }
    const token = pair.slice(cut + 1);
    return TOKEN_PATTERN.test(token) ? token : null;
  }
  return null;
}

export function encodedBytes(value: unknown): number {
  let text: string | undefined;
  try {
    text = JSON.stringify(value);
  } catch {
    return Number.POSITIVE_INFINITY;
  }
  if (text === undefined) {
    return Number.POSITIVE_INFINITY;
  }
  let bytes = 0;
  for (const character of text) {
    const point = character.codePointAt(0) ?? 0;
    bytes += point < 0x80 ? 1 : point < 0x800 ? 2 : point < 0x10000 ? 3 : 4;
  }
  return bytes;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function clearFragment(host: BridgeWindow): boolean {
  if (!host.history) {
    return false;
  }
  try {
    host.history.replaceState(null, "", `${host.location.pathname}${host.location.search}`);
    return true;
  } catch {
    return false;
  }
}

interface Pending {
  resolve(result: unknown): void;
  reject(error: BridgeError): void;
  timer: unknown;
}

export class EmbeddedApp {
  readonly fragmentCleared: boolean;
  readonly #host: BridgeWindow;
  readonly #token: string;
  readonly #timeoutMs: number;
  readonly #targetOrigin: string;
  readonly #pending = new Map<number, Pending>();
  readonly #listeners = new Set<(event: ActivityEvent) => void>();
  readonly #receive: (event: BridgeMessageEvent) => void;
  #nextId = 1;
  #closed = false;
  #context: ActivityContext | null = null;

  constructor(options: EmbeddedAppOptions = {}) {
    const host = options.window ?? (globalThis as unknown as { window?: BridgeWindow }).window;
    if (!host) {
      throw new BridgeError("unavailable", "the embedded app sdk runs in a browser frame");
    }
    const token = tokenFromFragment(host.location.hash);
    if (!token) {
      throw new BridgeError("missing_token", "no bridge token in the url fragment");
    }
    this.#host = host;
    this.#token = token;
    this.#timeoutMs = options.timeoutMs ?? DEFAULT_TIMEOUT_MS;
    this.#targetOrigin = options.hostOrigin ?? host.location.ancestorOrigins?.[0] ?? "*";
    this.fragmentCleared = clearFragment(host);
    this.#receive = (event) => this.#accept(event);
    host.addEventListener("message", this.#receive);
  }

  get context(): ActivityContext | null {
    return this.#context;
  }

  async ready(): Promise<ActivityContext> {
    return this.#remember(await this.#call("ready"));
  }

  async getContext(): Promise<ActivityContext> {
    return this.#remember(await this.#call("getContext"));
  }

  async sendAction(payload: unknown): Promise<void> {
    if (encodedBytes(payload) > ACTION_MAX_BYTES) {
      throw new BridgeError("payload_too_large", `an action holds at most ${ACTION_MAX_BYTES} bytes of json`);
    }
    await this.#call("sendAction", payload);
  }

  async setReady(ready = true): Promise<void> {
    await this.#call("setReady", { ready });
  }

  async requestLeave(): Promise<void> {
    await this.#call("requestLeave");
  }

  async authorize(): Promise<ActivityCode> {
    const result = await this.#call("authorize");
    if (!isRecord(result) || typeof result.code !== "string" || typeof result.expires_in !== "number") {
      throw new BridgeError("refused", "the host returned no code");
    }
    return { code: result.code, expires_in: result.expires_in };
  }

  onEvent(listener: (event: ActivityEvent) => void): () => void {
    this.#listeners.add(listener);
    return () => {
      this.#listeners.delete(listener);
    };
  }

  close(): void {
    if (this.#closed) {
      return;
    }
    this.#closed = true;
    this.#host.removeEventListener("message", this.#receive);
    this.#listeners.clear();
    for (const [id, pending] of this.#pending) {
      this.#host.clearTimeout(pending.timer as never);
      pending.reject(new BridgeError("closed", "the bridge was closed"));
      this.#pending.delete(id);
    }
  }

  #remember(result: unknown): ActivityContext {
    if (!isRecord(result) || typeof result.session_id !== "string") {
      throw new BridgeError("refused", "the host returned no context");
    }
    const context = result as unknown as ActivityContext;
    this.#context = context;
    return context;
  }

  #call(type: BridgeRequestType, payload?: unknown): Promise<unknown> {
    if (this.#closed) {
      return Promise.reject(new BridgeError("closed", "the bridge was closed"));
    }
    const id = this.#nextId;
    this.#nextId += 1;
    const request: BridgeRequest = { rcord: BRIDGE_VERSION, token: this.#token, id, type };
    if (payload !== undefined) {
      request.payload = payload;
    }
    return new Promise<unknown>((resolve, reject) => {
      const timer = this.#host.setTimeout(() => {
        this.#pending.delete(id);
        reject(new BridgeError("timeout", `the host did not answer ${type}`));
      }, this.#timeoutMs);
      this.#pending.set(id, { resolve, reject, timer });
      try {
        this.#host.parent.postMessage(request, this.#targetOrigin);
      } catch {
        this.#host.clearTimeout(timer as never);
        this.#pending.delete(id);
        reject(new BridgeError("invalid_payload", "the payload cannot be sent to the host"));
      }
    });
  }

  #accept(event: BridgeMessageEvent): void {
    if (this.#closed || event.source !== this.#host.parent) {
      return;
    }
    const message = event.data;
    if (!isRecord(message) || message.rcord !== BRIDGE_VERSION) {
      return;
    }
    if (message.type === "response" && typeof message.id === "number") {
      const pending = this.#pending.get(message.id);
      if (!pending) {
        return;
      }
      this.#pending.delete(message.id);
      this.#host.clearTimeout(pending.timer as never);
      if (message.ok === true) {
        pending.resolve(message.result);
        return;
      }
      const error = isRecord(message.error) ? message.error : {};
      pending.reject(
        new BridgeError(
          typeof error.code === "string" ? error.code : "refused",
          typeof error.message === "string" ? error.message : undefined,
        ),
      );
      return;
    }
    if (message.type !== "event" || typeof message.event !== "string") {
      return;
    }
    const type = EVENT_TYPES.find((known) => known === message.event);
    if (!type || !isRecord(message.data)) {
      return;
    }
    if (type === "context") {
      this.#context = message.data as unknown as ActivityContext;
    }
    const delivered = { type, data: message.data } as unknown as ActivityEvent;
    for (const listener of [...this.#listeners]) {
      listener(delivered);
    }
  }
}

export function connect(options: EmbeddedAppOptions = {}): EmbeddedApp {
  return new EmbeddedApp(options);
}
