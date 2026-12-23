import { assertBotPacket } from "./audio.ts";
import { ErrorCodes, TERMINAL_VOICE_CODES, VoiceLimits, isBotOpusPacket, voiceUrlOf } from "./constants.ts";
import { VoiceError } from "./errors.ts";
import { sleep } from "./rest.ts";
import type { Logger, Snowflake, VoiceMode, VoiceServerUpdate, VoiceStateRefused } from "./types.ts";

export type VoiceSocketFactory = (url: string) => WebSocket;

export interface VoiceSessionOptions {
  baseUrl: string;
  token: string;
  update: VoiceServerUpdate;
  logger: Logger;
  createSocket?: VoiceSocketFactory;
  timeoutMs?: number;
}

export class VoiceSession {
  readonly guildId: Snowflake;
  readonly channelId: Snowflake;
  readonly mode: VoiceMode;
  #socket: WebSocket;
  #listeners = 0;
  #closed = false;
  #closedByClient = false;
  #onClose: Array<(byClient: boolean) => void> = [];
  #onListeners: Array<(count: number) => void> = [];

  private constructor(socket: WebSocket, update: VoiceServerUpdate) {
    this.#socket = socket;
    this.guildId = update.guild_id;
    this.channelId = update.channel_id;
    this.mode = update.mode;
  }

  static open(options: VoiceSessionOptions): Promise<VoiceSession> {
    const create = options.createSocket ?? ((url: string) => new WebSocket(url));
    const socket = create(voiceUrlOf(options.baseUrl, options.update.endpoint));
    socket.binaryType = "arraybuffer";
    const session = new VoiceSession(socket, options.update);
    return new Promise((resolve, reject) => {
      let settled = false;
      const timer = setTimeout(() => {
        if (!settled) {
          settled = true;
          session.#closedByClient = true;
          socket.close();
          reject(new VoiceError("the voice endpoint did not answer the hello in time"));
        }
      }, options.timeoutMs ?? 10_000);
      socket.addEventListener("open", () => {
        socket.send(JSON.stringify({ op: "hello", token: `Bot ${options.token}`, ticket: options.update.ticket }));
      });
      socket.addEventListener("message", (event: MessageEvent) => {
        if (typeof event.data !== "string") {
          return;
        }
        let message: { op?: string; count?: number; message?: string };
        try {
          message = JSON.parse(event.data) as { op?: string; count?: number; message?: string };
        } catch {
          return;
        }
        if (message.op === "ready" && !settled) {
          settled = true;
          clearTimeout(timer);
          resolve(session);
        } else if (message.op === "listeners" && typeof message.count === "number") {
          session.#listeners = message.count;
          for (const listener of session.#onListeners) {
            listener(message.count);
          }
        } else if (message.op === "error") {
          options.logger.warn(`voice endpoint refused: ${message.message ?? "unknown reason"}`);
          if (!settled) {
            settled = true;
            clearTimeout(timer);
            reject(new VoiceError(message.message ?? "voice endpoint refused the session"));
          }
        }
      });
      socket.addEventListener("close", () => {
        session.#closed = true;
        clearTimeout(timer);
        if (!settled) {
          settled = true;
          reject(new VoiceError("the voice endpoint closed before it was ready"));
        }
        for (const listener of session.#onClose) {
          listener(session.#closedByClient);
        }
      });
    });
  }

  get listeners(): number {
    return this.#listeners;
  }

  get open(): boolean {
    return !this.#closed && this.#socket.readyState === 1;
  }

  onClose(listener: (byClient: boolean) => void): this {
    this.#onClose.push(listener);
    return this;
  }

  onListeners(listener: (count: number) => void): this {
    this.#onListeners.push(listener);
    return this;
  }

  send(packet: Uint8Array): boolean {
    if (!this.open || !isBotOpusPacket(packet)) {
      return false;
    }
    this.#socket.send(packet);
    return true;
  }

  async play(packets: Iterable<Uint8Array> | AsyncIterable<Uint8Array>, signal?: AbortSignal): Promise<number> {
    let sent = 0;
    let index = 0;
    const started = performance.now();
    for await (const packet of packets) {
      if (signal?.aborted === true || !this.open) {
        break;
      }
      if (this.send(packet)) {
        sent += 1;
      }
      index += 1;
      const due = started + index * VoiceLimits.FRAME_MS - performance.now();
      if (due > 0) {
        await sleep(due);
      }
    }
    return sent;
  }

  close(): void {
    this.#closedByClient = true;
    this.#closed = true;
    this.#socket.close();
  }
}

export type VoiceStatus = "connecting" | "ready" | "reconnecting" | "disconnected" | "destroyed";

export type DisconnectReason = "left" | "removed" | "refused" | "gave_up" | "stopped" | "guild_left";

export interface PlaybackResult {
  frames: number;
  sent: number;
  dropped: number;
  aborted: boolean;
  interruptions: number;
}

export interface PlayOptions {
  signal?: AbortSignal;
  strict?: boolean;
  whileReconnecting?: "pause" | "drop";
}

type PacketSource = Iterable<Uint8Array> | AsyncIterable<Uint8Array>;

function iteratorOf(source: PacketSource): AsyncIterator<Uint8Array> | Iterator<Uint8Array> {
  if (Symbol.asyncIterator in source) {
    return (source as AsyncIterable<Uint8Array>)[Symbol.asyncIterator]();
  }
  return (source as Iterable<Uint8Array>)[Symbol.iterator]();
}

function abortion(signal: AbortSignal): Promise<"aborted"> {
  return new Promise((resolve) => {
    if (signal.aborted) {
      resolve("aborted");
      return;
    }
    signal.addEventListener("abort", () => resolve("aborted"), { once: true });
  });
}

export interface VoiceDriver {
  sendState(guildId: Snowflake, channelId: Snowflake | null, selfMute: boolean, selfDeaf: boolean): boolean;
  open(update: VoiceServerUpdate): Promise<VoiceSession>;
  gatewayConnected(): boolean;
  forget(connection: VoiceConnection): void;
  logger: Logger;
}

export interface VoiceConnectionOptions {
  selfMute?: boolean;
  selfDeaf?: boolean;
  timeoutMs?: number;
  autoReconnect?: boolean;
  maxReconnects?: number;
  moveGraceMs?: number;
  unreadRetryMs?: number;
}

type VoiceEvents = {
  ready: VoiceConnection;
  reconnecting: VoiceConnection;
  move: { from: Snowflake; to: Snowflake };
  listeners: number;
  disconnect: { reason: DisconnectReason; code: number | null; message: string };
};

type Waiter = { resolve: (connection: VoiceConnection) => void; reject: (error: Error) => void; timer: ReturnType<typeof setTimeout> };

const RECONNECT_WINDOW_MS = 60_000;

export class VoiceConnection {
  readonly guildId: Snowflake;
  #channelId: Snowflake;
  #status: VoiceStatus = "connecting";
  #session: VoiceSession | null = null;
  #driver: VoiceDriver;
  #selfMute: boolean;
  #selfDeaf: boolean;
  #autoReconnect: boolean;
  #maxReconnects: number;
  #moveGraceMs: number;
  #unreadRetryMs: number;
  #timeoutMs: number;
  #removed = false;
  #gatewayLost = false;
  #attempts: number[] = [];
  #grace: ReturnType<typeof setTimeout> | null = null;
  #pendingTicket: ReturnType<typeof setTimeout> | null = null;
  #waiters: Waiter[] = [];
  #listeners: { [K in keyof VoiceEvents]: Array<(value: VoiceEvents[K]) => void> } = {
    ready: [],
    reconnecting: [],
    move: [],
    listeners: [],
    disconnect: [],
  };
  #playback: AbortController | null = null;
  #generation = 0;

  constructor(guildId: Snowflake, channelId: Snowflake, driver: VoiceDriver, options: VoiceConnectionOptions = {}) {
    this.guildId = guildId;
    this.#channelId = channelId;
    this.#driver = driver;
    this.#selfMute = options.selfMute === true;
    this.#selfDeaf = options.selfDeaf === true;
    this.#autoReconnect = options.autoReconnect !== false;
    this.#maxReconnects = options.maxReconnects ?? 3;
    this.#moveGraceMs = options.moveGraceMs ?? 1_500;
    this.#unreadRetryMs = options.unreadRetryMs ?? 10_000;
    this.#timeoutMs = options.timeoutMs ?? 10_000;
  }

  get channelId(): Snowflake {
    return this.#channelId;
  }

  #isClosed(): boolean {
    return this.#status === "destroyed" || this.#status === "disconnected";
  }

  get status(): VoiceStatus {
    return this.#status;
  }

  get ready(): boolean {
    return this.#status === "ready" && this.#session?.open === true;
  }

  get mode(): VoiceMode | null {
    return this.#session?.mode ?? null;
  }

  get listenerCount(): number {
    return this.#session?.listeners ?? 0;
  }

  get selfMute(): boolean {
    return this.#selfMute;
  }

  get selfDeaf(): boolean {
    return this.#selfDeaf;
  }

  get playing(): boolean {
    return this.#playback !== null;
  }

  on<K extends keyof VoiceEvents>(event: K, listener: (value: VoiceEvents[K]) => void): this {
    this.#listeners[event].push(listener);
    return this;
  }

  #emit<K extends keyof VoiceEvents>(event: K, value: VoiceEvents[K]): void {
    for (const listener of this.#listeners[event]) {
      try {
        listener(value);
      } catch (error) {
        this.#driver.logger.error(`voice ${event} listener failed: ${String(error)}`);
      }
    }
  }

  waitUntilReady(timeoutMs = this.#timeoutMs): Promise<VoiceConnection> {
    if (this.ready) {
      return Promise.resolve(this);
    }
    if (this.#status === "destroyed" || this.#status === "disconnected") {
      return Promise.reject(new VoiceError("the voice connection is closed", null, true));
    }
    return new Promise((resolve, reject) => {
      const waiter: Waiter = {
        resolve,
        reject,
        timer: setTimeout(() => {
          this.#waiters = this.#waiters.filter((entry) => entry !== waiter);
          reject(new VoiceError("the server did not answer the voice join in time"));
        }, timeoutMs),
      };
      this.#waiters.push(waiter);
    });
  }

  #settleWaiters(error: Error | null): void {
    const waiters = this.#waiters;
    this.#waiters = [];
    for (const waiter of waiters) {
      clearTimeout(waiter.timer);
      if (error === null) {
        waiter.resolve(this);
      } else {
        waiter.reject(error);
      }
    }
  }

  #clearTimers(): void {
    if (this.#grace !== null) {
      clearTimeout(this.#grace);
      this.#grace = null;
    }
    if (this.#pendingTicket !== null) {
      clearTimeout(this.#pendingTicket);
      this.#pendingTicket = null;
    }
  }

  request(): boolean {
    this.#armTicketTimeout();
    return this.#driver.sendState(this.guildId, this.#channelId, this.#selfMute, this.#selfDeaf);
  }

  #armTicketTimeout(): void {
    if (this.#pendingTicket !== null) {
      clearTimeout(this.#pendingTicket);
    }
    this.#pendingTicket = setTimeout(() => {
      this.#pendingTicket = null;
      if (this.#status === "connecting") {
        this.#finish("gave_up", null, "the server did not answer the voice join in time");
      } else if (this.#status === "reconnecting") {
        this.#rejoin();
      }
    }, this.#timeoutMs);
  }

  async accept(update: VoiceServerUpdate): Promise<void> {
    if (this.#status === "destroyed" || this.#status === "disconnected") {
      return;
    }
    this.#clearTimers();
    if (update.channel_id !== this.#channelId) {
      const from = this.#channelId;
      this.#channelId = update.channel_id;
      this.#emit("move", { from, to: update.channel_id });
    }
    this.#removed = false;
    this.#gatewayLost = false;
    this.#generation += 1;
    const generation = this.#generation;
    const previous = this.#session;
    this.#session = null;
    previous?.close();
    let session: VoiceSession;
    try {
      session = await this.#driver.open(update);
    } catch (error) {
      if (generation !== this.#generation) {
        return;
      }
      this.#driver.logger.warn(`voice ticket refused: ${String(error)}`);
      if (this.#status === "connecting" && this.#waiters.length > 0) {
        this.#finish("refused", null, error instanceof Error ? error.message : String(error));
        return;
      }
      this.#lost();
      return;
    }
    if (generation !== this.#generation || this.#isClosed()) {
      session.close();
      return;
    }
    this.#session = session;
    session.onListeners((count) => this.#emit("listeners", count));
    session.onClose((byClient) => {
      if (!byClient && this.#session === session) {
        this.#session = null;
        this.#lost();
      }
    });
    this.#status = "ready";
    this.#settleWaiters(null);
    this.#emit("ready", this);
  }

  refuse(refusal: VoiceStateRefused): void {
    if (this.#status === "destroyed" || this.#status === "disconnected") {
      return;
    }
    this.#clearTimers();
    const terminal = TERMINAL_VOICE_CODES.has(refusal.code);
    if (terminal || this.#status === "connecting") {
      this.#finish("refused", refusal.code, refusal.message);
      return;
    }
    if (refusal.code === ErrorCodes.RATE_LIMITED) {
      this.#status = "reconnecting";
      this.#grace = setTimeout(() => {
        this.#grace = null;
        this.#rejoin();
      }, 3_000);
      return;
    }
    if (refusal.code === ErrorCodes.VOICE_RIGHTS_UNREADABLE) {
      this.#status = "reconnecting";
      this.#attempts.pop();
      this.#grace = setTimeout(() => {
        this.#grace = null;
        this.#rejoin();
      }, this.#unreadRetryMs);
      return;
    }
    this.#finish("refused", refusal.code, refusal.message);
  }

  observeRemoval(): void {
    if (this.#status === "destroyed" || this.#status === "disconnected") {
      return;
    }
    if (!this.#gatewayLost) {
      this.#removed = true;
    }
  }

  gatewayLost(): void {
    this.#gatewayLost = true;
  }

  gatewayRestored(): void {
    if (this.#status === "destroyed" || this.#status === "disconnected" || !this.#gatewayLost) {
      return;
    }
    this.#gatewayLost = false;
    this.#removed = false;
    if (!this.#autoReconnect) {
      this.#finish("gave_up", null, "the gateway reconnected and automatic voice reconnection is off");
      return;
    }
    this.#status = "reconnecting";
    this.#emit("reconnecting", this);
    this.#rejoin();
  }

  #lost(): void {
    if (this.#status === "destroyed" || this.#status === "disconnected") {
      return;
    }
    this.#status = "reconnecting";
    this.#emit("reconnecting", this);
    if (this.#grace !== null) {
      clearTimeout(this.#grace);
    }
    this.#grace = setTimeout(() => {
      this.#grace = null;
      if (this.#status !== "reconnecting") {
        return;
      }
      if (this.#removed) {
        this.#finish("removed", null, "the bot was removed from the voice channel");
        return;
      }
      if (!this.#driver.gatewayConnected() || this.#gatewayLost) {
        this.#gatewayLost = true;
        return;
      }
      if (!this.#autoReconnect) {
        this.#finish("gave_up", null, "the voice connection closed and automatic reconnection is off");
        return;
      }
      this.#rejoin();
    }, this.#moveGraceMs);
  }

  #rejoin(): void {
    const now = Date.now();
    this.#attempts = this.#attempts.filter((at) => now - at < RECONNECT_WINDOW_MS);
    if (this.#attempts.length >= this.#maxReconnects) {
      this.#finish("gave_up", null, `the voice connection failed ${this.#maxReconnects} times within a minute`);
      return;
    }
    this.#attempts.push(now);
    this.#status = "reconnecting";
    if (!this.request()) {
      this.#gatewayLost = true;
    }
  }

  #finish(reason: DisconnectReason, code: number | null, message: string): void {
    this.#clearTimers();
    this.#status = reason === "left" || reason === "stopped" ? "destroyed" : "disconnected";
    const session = this.#session;
    this.#session = null;
    session?.close();
    this.#playback?.abort();
    this.#settleWaiters(new VoiceError(message, code, true));
    this.#driver.forget(this);
    this.#emit("disconnect", { reason, code, message });
  }

  send(packet: Uint8Array): boolean {
    return this.#session?.send(packet) ?? false;
  }

  setMute(selfMute: boolean): boolean {
    this.#selfMute = selfMute;
    return this.#driver.sendState(this.guildId, this.#channelId, this.#selfMute, this.#selfDeaf);
  }

  setDeaf(selfDeaf: boolean): boolean {
    this.#selfDeaf = selfDeaf;
    return this.#driver.sendState(this.guildId, this.#channelId, this.#selfMute, this.#selfDeaf);
  }

  move(channelId: Snowflake): Promise<VoiceConnection> {
    if (channelId === this.#channelId && this.ready) {
      return Promise.resolve(this);
    }
    this.#channelId = channelId;
    this.#status = "connecting";
    const waiting = this.waitUntilReady();
    if (!this.request()) {
      this.#finish("gave_up", null, "the gateway is not connected");
    }
    return waiting;
  }

  stop(): void {
    this.#playback?.abort();
  }

  #resumed(signal: AbortSignal): Promise<"ready" | "closed" | "aborted"> {
    if (this.ready) {
      return Promise.resolve("ready");
    }
    if (this.#isClosed()) {
      return Promise.resolve("closed");
    }
    return new Promise((resolve) => {
      const settle = (outcome: "ready" | "closed" | "aborted"): void => {
        this.#listeners.ready = this.#listeners.ready.filter((entry) => entry !== onReady);
        this.#listeners.disconnect = this.#listeners.disconnect.filter((entry) => entry !== onClosed);
        signal.removeEventListener("abort", onAbort);
        resolve(outcome);
      };
      const onReady = (): void => settle("ready");
      const onClosed = (): void => settle("closed");
      const onAbort = (): void => settle("aborted");
      this.#listeners.ready.push(onReady);
      this.#listeners.disconnect.push(onClosed);
      signal.addEventListener("abort", onAbort, { once: true });
      if (signal.aborted) {
        settle("aborted");
      }
    });
  }

  async play(source: PacketSource, options: PlayOptions = {}): Promise<PlaybackResult> {
    this.#playback?.abort();
    const controller = new AbortController();
    this.#playback = controller;
    const signal = options.signal === undefined ? controller.signal : AbortSignal.any([options.signal, controller.signal]);
    const strict = options.strict !== false;
    const pause = options.whileReconnecting !== "drop";
    const result: PlaybackResult = { frames: 0, sent: 0, dropped: 0, aborted: false, interruptions: 0 };
    const iterator = iteratorOf(source);
    const aborted = abortion(signal);
    let finished = false;
    let started = performance.now();
    let scheduled = 0;
    try {
      for (;;) {
        if (this.#isClosed()) {
          result.aborted = true;
          break;
        }
        const next = Promise.resolve(iterator.next());
        next.catch(() => undefined);
        const step = await Promise.race([next, aborted]);
        if (step === "aborted") {
          result.aborted = true;
          break;
        }
        if (step.done === true) {
          finished = true;
          break;
        }
        const packet = step.value;
        if (strict) {
          assertBotPacket(packet, result.frames);
        }
        if (pause && !this.ready) {
          const outcome = await this.#resumed(signal);
          if (outcome !== "ready") {
            result.aborted = true;
            break;
          }
          result.interruptions += 1;
          started = performance.now();
          scheduled = 0;
        }
        if (this.send(packet)) {
          result.sent += 1;
        } else {
          result.dropped += 1;
        }
        result.frames += 1;
        scheduled += 1;
        const due = started + scheduled * VoiceLimits.FRAME_MS - performance.now();
        if (due > 0) {
          try {
            await sleep(due, signal);
          } catch {
            result.aborted = true;
            break;
          }
        }
      }
    } finally {
      if (this.#playback === controller) {
        this.#playback = null;
      }
      if (!finished) {
        Promise.resolve(iterator.return?.(undefined)).catch(() => undefined);
      }
    }
    return result;
  }

  disconnect(): boolean {
    if (this.#status === "destroyed") {
      return false;
    }
    const sent = this.#driver.sendState(this.guildId, null, false, false);
    this.#finish("left", null, "the bot left the voice channel");
    return sent;
  }

  destroy(): void {
    if (this.#status !== "destroyed") {
      this.#finish("stopped", null, "the voice connection was destroyed");
    }
  }

  guildLeft(): void {
    if (!this.#isClosed()) {
      this.#finish("guild_left", null, "the bot left the server or was removed from it");
    }
  }
}
