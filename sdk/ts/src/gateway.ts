import { CloseCode, Opcode } from "./constants.ts";
import { GatewayFatalError } from "./errors.ts";
import type { GatewayFrame, Logger } from "./types.ts";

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
}

export type CloseDecision =
  | { kind: "resume" }
  | { kind: "identify"; waitMs: number | null }
  | { kind: "fatal"; reason: string };

const CLIENT_RESTART = 4000;
const NORMAL_CLOSURE = 1000;

export function backoffDelay(attempt: number, options: BackoffOptions = {}, random: () => number = Math.random): number {
  const base = options.baseMs ?? 1_000;
  const max = options.maxMs ?? 60_000;
  const ceiling = Math.min(max, base * 2 ** Math.min(attempt, 30));
  return Math.round(ceiling / 2 + (random() * ceiling) / 2);
}

export function closeDecision(code: number, reason: string): CloseDecision {
  if (code === CloseCode.TOO_MANY_SESSIONS) {
    return { kind: "fatal", reason: "two gateway sessions are already open for this bot (close 4014)" };
  }
  if (code === CloseCode.RECONNECT_BACKOFF) {
    const matched = /retry_after=(\d+)/.exec(reason);
    return { kind: "identify", waitMs: matched?.[1] === undefined ? null : Number(matched[1]) * 1000 };
  }
  return { kind: "resume" };
}

export class GatewayConnection {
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
    this.#open();
  }

  stop(): void {
    this.#stopped = true;
    this.#clearTimers();
    if (this.#pending !== null) {
      clearTimeout(this.#pending);
      this.#pending = null;
    }
    const socket = this.#socket;
    this.#socket = null;
    socket?.close(NORMAL_CLOSURE, "bot stopped");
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
      d: { token: `Bot ${this.#options.token}`, intents: this.#options.intents },
    });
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
        this.#open();
      }
    }, delay);
  }
}
