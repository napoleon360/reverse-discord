import type { Id, VideoSource } from "../api";
import {
  AUDIO_MAX_BYTES,
  KIND_AUDIO,
  KIND_SCREEN_AUDIO,
  VIDEO_MAX_BYTES,
  encodeUplink,
  helloMessage,
  keyframeMessage,
  parseDownlink,
  parseServerMessage,
  statusMessage,
  watchMessage,
} from "./protocol";
import type { RelayDemand, RelayFrame, RelayLimits, RelayStream } from "./protocol";

export type RelayLinkHandlers = {
  onReady: () => void;
  onDown: () => void;
  onPeers: (present: Id[], relayOnly: Id[]) => void;
  onDemand: (demand: RelayDemand) => void;
  onFrame: (frame: RelayFrame) => void;
};

const RECONNECT_BASE_MS = 1_000;
const RECONNECT_MAX_MS = 10_000;
const HANDSHAKE_TIMEOUT_MS = 8_000;

function sameIds(left: Id[], right: Id[]): boolean {
  return left.length === right.length && left.every((id, index) => id === right[index]);
}

export class RelayLink {
  private readonly url: string;
  private readonly token: () => string;
  private readonly handlers: RelayLinkHandlers;
  private socket: WebSocket | null = null;
  private reconnectTimer: ReturnType<typeof setTimeout> | null = null;
  private handshakeTimer: ReturnType<typeof setTimeout> | null = null;
  private attempts = 0;
  private eager = false;
  private stopped = false;
  private live = false;
  private webrtc = true;
  private unreachable: Id[] = [];
  private streams: RelayStream[] = [];
  private limits: RelayLimits = { audioMaxBytes: AUDIO_MAX_BYTES, videoMaxBytes: VIDEO_MAX_BYTES };

  constructor(url: string, token: () => string, handlers: RelayLinkHandlers) {
    this.url = url;
    this.token = token;
    this.handlers = handlers;
  }

  get ready(): boolean {
    return this.live;
  }

  get backlog(): number {
    return this.socket?.bufferedAmount ?? 0;
  }

  get open(): boolean {
    return true;
  }

  connect(): void {
    if (this.stopped || this.socket !== null) {
      return;
    }
    this.clearReconnect();
    let socket: WebSocket;
    try {
      socket = new WebSocket(this.url);
    } catch {
      this.scheduleReconnect();
      return;
    }
    socket.binaryType = "arraybuffer";
    this.socket = socket;
    this.handshakeTimer = setTimeout(() => {
      this.handshakeTimer = null;
      if (this.socket === socket && !this.live) {
        socket.close();
      }
    }, HANDSHAKE_TIMEOUT_MS);
    socket.onopen = () => {
      if (this.socket === socket) {
        socket.send(helloMessage(this.token(), this.webrtc, this.unreachable));
      }
    };
    socket.onmessage = (event: MessageEvent) => {
      if (this.socket !== socket) {
        return;
      }
      if (typeof event.data === "string") {
        this.control(socket, event.data);
      } else if (event.data instanceof ArrayBuffer && this.live) {
        const frame = parseDownlink(event.data);
        if (frame !== null) {
          this.handlers.onFrame(frame);
        }
      }
    };
    socket.onclose = () => this.dropped(socket);
  }

  wake(): void {
    if (this.stopped || this.live) {
      return;
    }
    this.attempts = 0;
    if (this.socket === null) {
      this.connect();
    } else {
      this.eager = true;
    }
  }

  close(): void {
    this.stopped = true;
    this.clearReconnect();
    this.clearHandshake();
    const socket = this.socket;
    this.socket = null;
    this.live = false;
    if (socket !== null) {
      socket.onopen = null;
      socket.onmessage = null;
      socket.onclose = null;
      socket.close();
    }
  }

  setStatus(webrtc: boolean, unreachable: Id[]): void {
    if (webrtc === this.webrtc && sameIds(unreachable, this.unreachable)) {
      return;
    }
    this.webrtc = webrtc;
    this.unreachable = unreachable;
    this.say(statusMessage(webrtc, unreachable));
  }

  setWatch(streams: RelayStream[]): void {
    this.streams = streams;
    this.say(watchMessage(streams));
  }

  requestKeyframe(userId: Id, source: VideoSource): void {
    this.say(keyframeMessage(userId, source));
  }

  sendMedia(kind: number, keyframe: boolean, timestampUs: number, payload: Uint8Array): boolean {
    const socket = this.socket;
    const audio = kind === KIND_AUDIO || kind === KIND_SCREEN_AUDIO;
    const ceiling = audio ? this.limits.audioMaxBytes : this.limits.videoMaxBytes;
    if (socket === null || !this.live || payload.byteLength === 0 || payload.byteLength > ceiling) {
      return false;
    }
    try {
      socket.send(encodeUplink(kind, keyframe, timestampUs, payload));
    } catch {
      return false;
    }
    return true;
  }

  private say(message: string): void {
    const socket = this.socket;
    if (socket === null || !this.live) {
      return;
    }
    try {
      socket.send(message);
    } catch {
      return;
    }
  }

  private control(socket: WebSocket, text: string): void {
    const message = parseServerMessage(text);
    if (message === null) {
      return;
    }
    if (message.op === "error") {
      socket.close();
      return;
    }
    if (message.op === "ready") {
      this.live = true;
      this.attempts = 0;
      this.eager = false;
      this.limits = message.limits;
      this.clearHandshake();
      this.say(statusMessage(this.webrtc, this.unreachable));
      this.say(watchMessage(this.streams));
      this.handlers.onReady();
      return;
    }
    if (!this.live) {
      return;
    }
    if (message.op === "peers") {
      this.handlers.onPeers(message.present, message.relayOnly);
    } else {
      this.handlers.onDemand(message.demand);
    }
  }

  private dropped(socket: WebSocket): void {
    if (this.socket !== socket) {
      return;
    }
    this.socket = null;
    this.clearHandshake();
    const wasLive = this.live;
    this.live = false;
    if (wasLive) {
      this.handlers.onDown();
    }
    this.scheduleReconnect();
  }

  private scheduleReconnect(): void {
    if (this.stopped || this.reconnectTimer !== null) {
      return;
    }
    const delay = this.eager ? 0 : Math.min(RECONNECT_BASE_MS * 2 ** this.attempts, RECONNECT_MAX_MS);
    this.eager = false;
    this.attempts += 1;
    this.reconnectTimer = setTimeout(() => {
      this.reconnectTimer = null;
      this.connect();
    }, delay);
  }

  private clearReconnect(): void {
    if (this.reconnectTimer !== null) {
      clearTimeout(this.reconnectTimer);
      this.reconnectTimer = null;
    }
  }

  private clearHandshake(): void {
    if (this.handshakeTimer !== null) {
      clearTimeout(this.handshakeTimer);
      this.handshakeTimer = null;
    }
  }
}
