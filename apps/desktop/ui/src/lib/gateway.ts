import type { Id } from "./api";
import type { VoiceSignal } from "./webrtc";

export type GatewayStatus = "offline" | "connecting" | "online";

export type GatewayHandlers = {
  onStatus: (status: GatewayStatus) => void;
  onDispatch: (event: string, data: unknown, seq: number) => void;
  onSessionReplaced: () => void;
  onFatal: (reason: string) => void;
};

type Frame = {
  op: number;
  d?: unknown;
  s?: number | null;
  t?: string | null;
};

const OP_DISPATCH = 0;
const OP_HEARTBEAT = 1;
const OP_IDENTIFY = 2;
const OP_PRESENCE_UPDATE = 3;
const OP_VOICE_STATE_UPDATE = 4;
const OP_RESUME = 6;
const OP_RECONNECT = 7;
const OP_INVALID_SESSION = 9;
const OP_HELLO = 10;
const OP_HEARTBEAT_ACK = 11;
const OP_VOICE_SIGNAL = 12;
const OP_VOICE_SPEAKING = 13;

const DEFAULT_HEARTBEAT_MS = 45_000;
const MIN_HEARTBEAT_MS = 1_000;
const RECONNECT_BASE_MS = 1_000;
const RECONNECT_MAX_MS = 15_000;
const CLOSE_TOO_MANY_SESSIONS = 4014;
const CROWDED_RETRY_MS = 60_000;

function field(data: unknown, key: string): unknown {
  if (typeof data !== "object" || data === null) {
    return undefined;
  }
  return (data as Record<string, unknown>)[key];
}

export class GatewayConnection {
  private readonly url: string;
  private token: string;
  private readonly handlers: GatewayHandlers;
  private socket: WebSocket | null = null;
  private heartbeatTimer: ReturnType<typeof setInterval> | null = null;
  private reconnectTimer: ReturnType<typeof setTimeout> | null = null;
  private acknowledged = true;
  private pings: Array<() => void> = [];
  private sessionId: string | null = null;
  private lastSeq = 0;
  private ready = false;
  private resuming = false;
  private identified = false;
  private attempts = 0;
  private stopped = false;

  constructor(url: string, token: string, handlers: GatewayHandlers) {
    this.url = url;
    this.token = token;
    this.handlers = handlers;
  }

  renew(token: string): void {
    this.token = token;
  }

  connect(): void {
    if (this.stopped) {
      return;
    }
    this.clearTimers();
    this.handlers.onStatus("connecting");
    let socket: WebSocket;
    try {
      socket = new WebSocket(this.url);
    } catch {
      this.stopped = true;
      this.handlers.onStatus("offline");
      this.handlers.onFatal("Adresse de la connexion temps réel invalide");
      return;
    }
    this.socket = socket;
    socket.onmessage = (event: MessageEvent) => {
      if (this.socket === socket && typeof event.data === "string") {
        this.receive(event.data);
      }
    };
    socket.onclose = (event: CloseEvent) => {
      if (this.socket === socket) {
        this.handleClose(event.code);
      }
    };
    socket.onerror = () => {
      socket.close();
    };
  }

  sendVoiceState(
    guildId: Id | null,
    channelId: Id,
    flags: { muted: boolean; deafened: boolean; streaming: boolean; video: boolean },
  ): boolean {
    const target = guildId === null ? { dm_id: channelId } : { guild_id: guildId, channel_id: channelId };
    return this.sendWhenReady({
      op: OP_VOICE_STATE_UPDATE,
      d: {
        ...target,
        self_mute: flags.muted,
        self_deaf: flags.deafened,
        self_stream: flags.streaming,
        self_video: flags.video,
      },
    });
  }

  sendSpeaking(speaking: boolean): boolean {
    return this.sendWhenReady({ op: OP_VOICE_SPEAKING, d: { speaking } });
  }

  sendPresence(status: "online" | "idle" | "dnd" | "offline"): boolean {
    return this.sendPresenceUpdate({ status });
  }

  sendPresenceUpdate(update: Record<string, unknown>): boolean {
    return this.sendWhenReady({ op: OP_PRESENCE_UPDATE, d: update });
  }

  sendOp(op: number, d: unknown): boolean {
    return this.sendWhenReady({ op, d });
  }

  sendVoiceSignal(userId: Id, signal: VoiceSignal): boolean {
    return this.sendWhenReady({ op: OP_VOICE_SIGNAL, d: { user_id: userId, ...signal } });
  }

  close(): void {
    this.stopped = true;
    this.ready = false;
    this.clearTimers();
    const socket = this.socket;
    this.socket = null;
    if (socket) {
      socket.onclose = null;
      socket.close();
    }
    this.handlers.onStatus("offline");
  }

  private clearTimers(): void {
    if (this.heartbeatTimer !== null) {
      clearInterval(this.heartbeatTimer);
      this.heartbeatTimer = null;
    }
    if (this.reconnectTimer !== null) {
      clearTimeout(this.reconnectTimer);
      this.reconnectTimer = null;
    }
  }

  private send(frame: Frame): boolean {
    if (this.socket && this.socket.readyState === WebSocket.OPEN) {
      this.socket.send(JSON.stringify(frame));
      return true;
    }
    return false;
  }

  private sendWhenReady(frame: Frame): boolean {
    return this.ready && this.send(frame);
  }

  private sendHeartbeat(): void {
    this.send({ op: OP_HEARTBEAT, d: this.lastSeq > 0 ? this.lastSeq : null });
  }

  private identify(): void {
    this.resuming = false;
    this.send({ op: OP_IDENTIFY, d: { token: this.token, compress: false } });
  }

  private handshake(): void {
    if (this.sessionId === null) {
      this.identify();
      return;
    }
    this.resuming = true;
    this.send({
      op: OP_RESUME,
      d: { token: this.token, session_id: this.sessionId, seq: this.lastSeq },
    });
  }

  ping(timeoutMs = 5_000): Promise<number | null> {
    if (this.socket === null || this.socket.readyState !== WebSocket.OPEN) {
      return Promise.resolve(null);
    }
    return new Promise((resolve) => {
      const started = performance.now();
      const settle = (): void => {
        clearTimeout(timer);
        resolve(performance.now() - started);
      };
      const timer = setTimeout(() => {
        this.pings = this.pings.filter((entry) => entry !== settle);
        resolve(null);
      }, timeoutMs);
      this.pings.push(settle);
      this.sendHeartbeat();
    });
  }

  private startHeartbeat(hello: unknown): void {
    const requested = field(hello, "heartbeat_interval");
    const interval = typeof requested === "number" ? requested : DEFAULT_HEARTBEAT_MS;
    if (this.heartbeatTimer !== null) {
      clearInterval(this.heartbeatTimer);
    }
    this.acknowledged = true;
    this.heartbeatTimer = setInterval(
      () => {
        if (!this.acknowledged) {
          this.socket?.close();
          return;
        }
        this.acknowledged = false;
        this.sendHeartbeat();
      },
      Math.max(interval, MIN_HEARTBEAT_MS),
    );
  }

  private receive(text: string): void {
    let frame: Frame;
    try {
      const parsed: unknown = JSON.parse(text);
      if (typeof parsed !== "object" || parsed === null || typeof field(parsed, "op") !== "number") {
        return;
      }
      frame = parsed as Frame;
    } catch {
      return;
    }
    switch (frame.op) {
      case OP_HELLO:
        this.startHeartbeat(frame.d);
        this.handshake();
        break;
      case OP_HEARTBEAT:
        this.sendHeartbeat();
        break;
      case OP_HEARTBEAT_ACK: {
        this.acknowledged = true;
        const waiting = this.pings;
        this.pings = [];
        for (const settle of waiting) {
          settle();
        }
        break;
      }
      case OP_DISPATCH:
        this.dispatch(frame);
        break;
      case OP_INVALID_SESSION:
        this.handleInvalidSession();
        break;
      case OP_RECONNECT:
        this.socket?.close();
        break;
      default:
        break;
    }
  }

  private dispatch(frame: Frame): void {
    if (typeof frame.s === "number") {
      this.lastSeq = frame.s;
    }
    const event = frame.t ?? "";
    let replaced = false;
    if (event === "READY") {
      const sessionId = field(frame.d, "session_id");
      this.sessionId = typeof sessionId === "string" ? sessionId : null;
      replaced = this.identified;
      this.identified = true;
    }
    if (event === "READY" || event === "RESUMED") {
      this.resuming = false;
      this.ready = true;
      this.attempts = 0;
      this.handlers.onStatus("online");
    }
    this.handlers.onDispatch(event, frame.d, this.lastSeq);
    if (replaced) {
      this.handlers.onSessionReplaced();
    }
  }

  private handleInvalidSession(): void {
    if (this.resuming) {
      this.sessionId = null;
      this.lastSeq = 0;
      this.identify();
      return;
    }
    this.stopped = true;
    this.clearTimers();
    this.socket?.close();
    this.handlers.onFatal("Session refusée par le serveur");
  }

  private handleClose(code = 1000): void {
    this.socket = null;
    this.ready = false;
    this.clearTimers();
    this.handlers.onStatus("offline");
    if (this.stopped) {
      return;
    }
    const delay =
      code === CLOSE_TOO_MANY_SESSIONS
        ? CROWDED_RETRY_MS
        : Math.min(RECONNECT_BASE_MS * 2 ** this.attempts, RECONNECT_MAX_MS);
    this.attempts += 1;
    this.reconnectTimer = setTimeout(() => {
      this.reconnectTimer = null;
      this.connect();
    }, delay);
  }
}
