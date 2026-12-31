import { CloseCode, Opcode } from "./constants.ts";
import { BuilderError, GatewayFatalError } from "./errors.ts";
import type { GatewayBot, GatewayFrame, Logger, ReadyPayload, ShardId, Snowflake } from "./types.ts";

export type SocketFactory = (url: string) => WebSocket;

export interface BackoffOptions {
  baseMs?: number;
  maxMs?: number;
}

export interface GatewayOptions {
  url: string;
  token: string;
  intents: number;
  logger: Logger;
  createSocket?: SocketFactory;
  backoff?: BackoffOptions;
  onDispatch: (event: string, data: unknown) => void;
  onFatal: (error: GatewayFatalError) => void;
  onDisconnect?: (code: number, reason: string) => void;
  shard?: ShardId;
  gate?: IdentifyGate;
}

export type LinkOptions = Omit<GatewayOptions, "onDispatch" | "onFatal" | "onDisconnect" | "shard" | "gate">;

export type GuildFilter = (guildId: Snowflake) => boolean;

export interface GatewayHooks {
  advice(): Promise<GatewayBot>;
  dispatch(event: string, data: unknown): void;
  shardReady(ready: ReadyPayload): void;
  restored(covers: GuildFilter): void;
  restorePresence(): void;
  lost(covers: GuildFilter): void;
  emit(event: string, data: unknown): void;
  ready(ready: ReadyPayload): void;
  refused(error: Error): void;
  fatal(error: GatewayFatalError): void;
}

export type LinkFactory = (options: LinkOptions, hooks: GatewayHooks) => GatewayLink;

export interface GatewayLink {
  readonly sessionId: string | null;
  readonly latencyMs: number | null;
  readonly connected: boolean;
  connect(): void;
  stop(): void;
  send(op: number, data: unknown, guildId?: Snowflake): boolean;
  connectedFor(guildId: Snowflake): boolean;
}

export class IdentifyGate {
  readonly lanes: number;
  readonly intervalMs: number;
  #tails = new Map<number, Promise<void>>();
  #last = new Map<number, number>();

  constructor(lanes: number, intervalMs: number) {
    this.lanes = Math.max(1, Math.trunc(lanes));
    this.intervalMs = intervalMs;
  }

  async acquire(shardId: number): Promise<(sent: boolean) => void> {
    const lane = shardId % this.lanes;
    const before = this.#tails.get(lane) ?? Promise.resolve();
    let open: () => void = () => undefined;
    this.#tails.set(
      lane,
      new Promise((resolve) => {
        open = resolve;
      }),
    );
    await before;
    const last = this.#last.get(lane);
    if (last !== undefined) {
      const wait = last + this.intervalMs - performance.now();
      if (wait > 0) {
        await new Promise((resolve) => setTimeout(resolve, wait));
      }
    }
    return (sent) => {
      if (sent) {
        this.#last.set(lane, performance.now());
      }
      open();
    };
  }
}

export type CloseDecision =
  | { kind: "resume" }
  | { kind: "identify"; waitMs: number | null }
  | { kind: "fatal"; reason: string };

const CLIENT_RESTART = 4000;
const NORMAL_CLOSURE = 1000;
const SHARD_BITS = 22n;

export function shardIndex(guildId: Snowflake, shardCount: number): number {
  if (!Number.isInteger(shardCount) || shardCount < 1) {
    throw new BuilderError("the number of shards is a whole number, 1 or more");
  }
  return Number((BigInt(guildId) >> SHARD_BITS) % BigInt(shardCount));
}

export function backoffDelay(attempt: number, options: BackoffOptions = {}, random: () => number = Math.random): number {
  const base = options.baseMs ?? 1_000;
  const max = options.maxMs ?? 60_000;
  const ceiling = Math.min(max, base * 2 ** Math.min(attempt, 30));
  return Math.round(ceiling / 2 + (random() * ceiling) / 2);
}

export function closeDecision(code: number, reason: string): CloseDecision {
  if (code === CloseCode.TOO_MANY_SESSIONS) {
    return {
      kind: "fatal",
      reason: reason.includes("shard") ? `${reason} (close 4014)` : "two gateway sessions are already open for this bot (close 4014)",
    };
  }
  if (code === CloseCode.SHARD_REFUSED || code === CloseCode.SHARD_REPLACED) {
    return { kind: "fatal", reason: `${reason === "" ? "the gateway refused this shard" : reason} (close ${code})` };
  }
  if (code === CloseCode.RECONNECT_BACKOFF || code === CloseCode.SHARD_CONFLICT) {
    const matched = /retry_after=(\d+)/.exec(reason);
    return { kind: "identify", waitMs: matched?.[1] === undefined ? null : Number(matched[1]) * 1000 };
  }
  return { kind: "resume" };
}

export class GatewayConnection implements GatewayLink {
  #options: GatewayOptions;
  #socket: WebSocket | null = null;
  #sessionId: string | null = null;
  #sequence: number | null = null;
  #lastAuth: "identify" | "resume" | null = null;
  #acknowledged = true;
  #attempt = 0;
  #stopped = true;
  #beat: ReturnType<typeof setInterval> | null = null;
  #firstBeat: ReturnType<typeof setTimeout> | null = null;
  #pending: ReturnType<typeof setTimeout> | null = null;
  #beatSentAt: number | null = null;
  #latencyMs: number | null = null;
  #release: ((sent: boolean) => void) | null = null;
  #entry = 0;

  constructor(options: GatewayOptions) {
    this.#options = options;
  }

  get sessionId(): string | null {
    return this.#sessionId;
  }

  get sequence(): number | null {
    return this.#sequence;
  }

  get connected(): boolean {
    return this.#socket !== null && this.#socket.readyState === 1;
  }

  get latencyMs(): number | null {
    return this.#latencyMs;
  }

  get stopped(): boolean {
    return this.#stopped;
  }

  connect(): void {
    if (!this.#stopped) {
      return;
    }
    this.#stopped = false;
    this.#enter();
  }

  connectedFor(_guildId: Snowflake): boolean {
    return this.connected;
  }

  stop(): void {
    this.#stopped = true;
    this.#entry += 1;
    this.#leaveGate(false);
    this.#clearTimers();
    if (this.#pending !== null) {
      clearTimeout(this.#pending);
      this.#pending = null;
    }
    const socket = this.#socket;
    this.#socket = null;
    socket?.close(NORMAL_CLOSURE, "bot stopped");
  }

  #enter(): void {
    const { gate, shard } = this.#options;
    if (gate === undefined || shard === undefined || (this.#sessionId !== null && this.#sequence !== null)) {
      this.#open();
      return;
    }
    const entry = this.#entry;
    void gate.acquire(shard[0]).then((release) => {
      if (this.#entry !== entry) {
        release(false);
        return;
      }
      this.#release = release;
      this.#open();
    });
  }

  #leaveGate(sent: boolean): void {
    const release = this.#release;
    this.#release = null;
    release?.(sent);
  }

  #open(): void {
    const create = this.#options.createSocket ?? ((url: string) => new WebSocket(url));
    const socket = create(this.#options.url);
    this.#socket = socket;
    socket.addEventListener("message", (event: MessageEvent) => {
      this.#receive(socket, event.data);
    });
    socket.addEventListener("close", (event: CloseEvent) => {
      this.#closed(socket, event.code, event.reason);
    });
    socket.addEventListener("error", () => {
      this.#options.logger.warn("gateway socket error, a reconnection follows");
    });
  }

  #send(frame: GatewayFrame): void {
    if (this.#socket !== null && this.#socket.readyState === 1) {
      this.#socket.send(JSON.stringify(frame));
    }
  }

  send(op: number, data: unknown): boolean {
    if (this.#socket === null || this.#socket.readyState !== 1) {
      return false;
    }
    this.#send({ op, d: data });
    return true;
  }

  #clearTimers(): void {
    if (this.#beat !== null) {
      clearInterval(this.#beat);
      this.#beat = null;
    }
    if (this.#firstBeat !== null) {
      clearTimeout(this.#firstBeat);
      this.#firstBeat = null;
    }
  }

  #heartbeat(socket: WebSocket): void {
    if (socket !== this.#socket) {
      return;
    }
    if (!this.#acknowledged) {
      this.#options.logger.warn("heartbeat not acknowledged, reconnecting");
      socket.close(CLIENT_RESTART, "zombie connection");
      return;
    }
    this.#acknowledged = false;
    this.#beatSentAt = performance.now();
    this.#send({ op: Opcode.HEARTBEAT, d: this.#sequence });
  }

  #startHeartbeat(socket: WebSocket, interval: number): void {
    this.#clearTimers();
    this.#acknowledged = true;
    this.#firstBeat = setTimeout(() => {
      this.#heartbeat(socket);
      this.#beat = setInterval(() => this.#heartbeat(socket), interval);
    }, Math.round(interval * Math.random()));
  }

  #identify(): void {
    this.#lastAuth = "identify";
    this.#send({
      op: Opcode.IDENTIFY,
      d: {
        token: `Bot ${this.#options.token}`,
        intents: this.#options.intents,
        ...(this.#options.shard === undefined ? {} : { shard: this.#options.shard }),
      },
    });
    this.#leaveGate(true);
  }

  #authenticate(): void {
    if (this.#sessionId !== null && this.#sequence !== null) {
      this.#lastAuth = "resume";
      this.#send({
        op: Opcode.RESUME,
        d: { token: `Bot ${this.#options.token}`, session_id: this.#sessionId, seq: this.#sequence },
      });
      return;
    }
    this.#identify();
  }

  #fatal(message: string, code: number | null): void {
    this.stop();
    this.#options.onFatal(new GatewayFatalError(message, code));
  }

  #receive(socket: WebSocket, raw: unknown): void {
    if (socket !== this.#socket) {
      return;
    }
    let frame: GatewayFrame;
    try {
      frame = JSON.parse(String(raw)) as GatewayFrame;
    } catch {
      this.#options.logger.warn("ignored a gateway frame that is not JSON");
      return;
    }
    switch (frame.op) {
      case Opcode.HELLO: {
        const interval = (frame.d as { heartbeat_interval?: number } | undefined)?.heartbeat_interval ?? 45_000;
        this.#startHeartbeat(socket, interval);
        this.#authenticate();
        return;
      }
      case Opcode.HEARTBEAT:
        this.#send({ op: Opcode.HEARTBEAT, d: this.#sequence });
        return;
      case Opcode.HEARTBEAT_ACK:
        this.#acknowledged = true;
        if (this.#beatSentAt !== null) {
          this.#latencyMs = Math.round(performance.now() - this.#beatSentAt);
          this.#beatSentAt = null;
        }
        return;
      case Opcode.RECONNECT:
        socket.close(CLIENT_RESTART, "server asked to reconnect");
        return;
      case Opcode.INVALID_SESSION:
        if (this.#lastAuth === "resume") {
          this.#sessionId = null;
          this.#sequence = null;
          if (this.#options.gate !== undefined) {
            socket.close(CLIENT_RESTART, "session expired");
            return;
          }
          this.#pending = setTimeout(() => {
            this.#pending = null;
            if (socket === this.#socket) {
              this.#identify();
            }
          }, 1_000 + Math.round(Math.random() * 2_000));
          return;
        }
        this.#fatal("the gateway refused the bot token (invalid session)", null);
        return;
      case Opcode.DISPATCH:
        this.#dispatch(frame);
        return;
      default:
        return;
    }
  }

  #dispatch(frame: GatewayFrame): void {
    if (typeof frame.s === "number") {
      this.#sequence = frame.s;
    }
    const event = frame.t ?? "";
    if (event === "READY") {
      const ready = frame.d as { session_id?: string };
      this.#sessionId = ready.session_id ?? null;
      this.#attempt = 0;
    }
    if (event === "RESUMED") {
      this.#attempt = 0;
    }
    try {
      this.#options.onDispatch(event, frame.d);
    } catch (error) {
      this.#options.logger.error(`listener for ${event} failed: ${String(error)}`);
    }
  }

  #closed(socket: WebSocket, code: number, reason: string): void {
    if (socket !== this.#socket) {
      return;
    }
    this.#clearTimers();
    this.#leaveGate(false);
    this.#socket = null;
    if (this.#stopped) {
      return;
    }
    try {
      this.#options.onDisconnect?.(code, reason);
    } catch (error) {
      this.#options.logger.error(`disconnect listener failed: ${String(error)}`);
    }
    const decision = closeDecision(code, reason);
    if (decision.kind === "fatal") {
      this.#fatal(decision.reason, code);
      return;
    }
    if (decision.kind === "identify") {
      this.#sessionId = null;
      this.#sequence = null;
    }
    const delay =
      decision.kind === "identify" && decision.waitMs !== null
        ? decision.waitMs
        : backoffDelay(this.#attempt, this.#options.backoff);
    this.#attempt += 1;
    this.#options.logger.warn(`gateway closed (${code}${reason === "" ? "" : ` ${reason}`}), retrying in ${delay} ms`);
    this.#pending = setTimeout(() => {
      this.#pending = null;
      if (!this.#stopped) {
        this.#enter();
      }
    }, delay);
  }
}
