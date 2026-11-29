import { VoiceLimits, isBotOpusPacket, voiceUrlOf } from "./constants.ts";
import type { Logger, Snowflake, VoiceServerUpdate } from "./types.ts";

export type VoiceSocketFactory = (url: string) => WebSocket;

export interface VoiceSessionOptions {
  baseUrl: string;
  token: string;
  update: VoiceServerUpdate;
  logger: Logger;
  createSocket?: VoiceSocketFactory;
  timeoutMs?: number;
}

function sleep(ms: number): Promise<void> {
  return new Promise((done) => setTimeout(done, ms));
}

export class VoiceSession {
  readonly guildId: Snowflake;
  readonly channelId: Snowflake;
  readonly mode: "sfu" | "p2p";
  #socket: WebSocket;
  #listeners = 0;
  #closed = false;
  #onClose: Array<(reason: string) => void> = [];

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
          socket.close();
          reject(new Error("the voice endpoint did not answer the hello in time"));
        }
      }, options.timeoutMs ?? 10_000);
      socket.addEventListener("open", () => {
        socket.send(JSON.stringify({ op: "hello", token: `Bot ${options.token}`, ticket: options.update.ticket }));
      });
      socket.addEventListener("message", (event: MessageEvent) => {
        if (typeof event.data !== "string") {
          return;
        }
        const message = JSON.parse(event.data) as { op?: string; count?: number; message?: string };
        if (message.op === "ready" && !settled) {
          settled = true;
          clearTimeout(timer);
          resolve(session);
        } else if (message.op === "listeners" && typeof message.count === "number") {
          session.#listeners = message.count;
        } else if (message.op === "error") {
          options.logger.warn(`voice endpoint refused: ${message.message ?? "unknown reason"}`);
          if (!settled) {
            settled = true;
            clearTimeout(timer);
            reject(new Error(message.message ?? "voice endpoint refused the session"));
          }
        }
      });
      socket.addEventListener("close", () => {
        session.#closed = true;
        clearTimeout(timer);
        if (!settled) {
          settled = true;
          reject(new Error("the voice endpoint closed before it was ready"));
        }
        for (const listener of session.#onClose) {
          listener("closed");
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

  onClose(listener: (reason: string) => void): this {
    this.#onClose.push(listener);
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
    this.#closed = true;
    this.#socket.close();
  }
}
