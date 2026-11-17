import type { Id, VideoSource } from "../api";

export const KIND_AUDIO = 1;
export const KIND_SCREEN_AUDIO = 4;
export const AUDIO_MAX_BYTES = 1_500;
export const VIDEO_MAX_BYTES = 512 * 1024;
export const WATCH_MAX = 8;

const KIND_SCREEN = 2;
const KIND_CAMERA = 3;
const UNREACHABLE_MAX = 64;
const FLAG_KEYFRAME = 1;
const UPLINK_HEADER_BYTES = 10;
const DOWNLINK_HEADER_BYTES = 18;
const DECIMAL_ID = /^\d{1,20}$/;

export type RelayStream = { user_id: Id; source: VideoSource };

export type RelayDemand = {
  audio: boolean;
  screen: boolean;
  camera: boolean;
  keyframe: VideoSource[];
};

export type RelayLimits = { audioMaxBytes: number; videoMaxBytes: number };

export type RelayServerMessage =
  | { op: "ready"; limits: RelayLimits }
  | { op: "peers"; present: Id[]; relayOnly: Id[] }
  | { op: "demand"; demand: RelayDemand }
  | { op: "error" };

export type RelayFrame = {
  kind: number;
  keyframe: boolean;
  sender: Id;
  timestampUs: number;
  payload: Uint8Array;
};

export const NO_DEMAND: RelayDemand = { audio: false, screen: false, camera: false, keyframe: [] };

export function kindOf(source: VideoSource): number {
  return source === "screen" ? KIND_SCREEN : KIND_CAMERA;
}

export function sourceOf(kind: number): VideoSource | null {
  if (kind === KIND_SCREEN) {
    return "screen";
  }
  return kind === KIND_CAMERA ? "camera" : null;
}

export function streamKey(userId: Id, source: VideoSource): string {
  return `${userId}:${source}`;
}

export function encodeUplink(
  kind: number,
  keyframe: boolean,
  timestampUs: number,
  payload: Uint8Array,
): ArrayBuffer {
  const frame = new ArrayBuffer(UPLINK_HEADER_BYTES + payload.byteLength);
  const view = new DataView(frame);
  const stamp = Number.isFinite(timestampUs) ? Math.max(0, Math.round(timestampUs)) : 0;
  view.setUint8(0, kind);
  view.setUint8(1, keyframe ? FLAG_KEYFRAME : 0);
  view.setBigUint64(2, BigInt(stamp));
  new Uint8Array(frame, UPLINK_HEADER_BYTES).set(payload);
  return frame;
}

export function parseDownlink(data: ArrayBuffer): RelayFrame | null {
  if (data.byteLength <= DOWNLINK_HEADER_BYTES) {
    return null;
  }
  const view = new DataView(data);
  const kind = view.getUint8(0);
  if (kind !== KIND_AUDIO && kind !== KIND_SCREEN && kind !== KIND_CAMERA && kind !== KIND_SCREEN_AUDIO) {
    return null;
  }
  return {
    kind,
    keyframe: (view.getUint8(1) & FLAG_KEYFRAME) !== 0,
    sender: view.getBigUint64(2).toString(10),
    timestampUs: Number(view.getBigUint64(10)),
    payload: new Uint8Array(data, DOWNLINK_HEADER_BYTES),
  };
}

function idList(value: unknown): Id[] {
  if (!Array.isArray(value)) {
    return [];
  }
  return value.filter((entry): entry is Id => typeof entry === "string" && DECIMAL_ID.test(entry));
}

function sourceList(value: unknown): VideoSource[] {
  if (!Array.isArray(value)) {
    return [];
  }
  return value.filter((entry): entry is VideoSource => entry === "screen" || entry === "camera");
}

function limit(value: unknown, fallback: number): number {
  return typeof value === "number" && Number.isFinite(value) && value > 0 ? Math.min(value, fallback) : fallback;
}

export function parseServerMessage(text: string): RelayServerMessage | null {
  let parsed: unknown;
  try {
    parsed = JSON.parse(text);
  } catch {
    return null;
  }
  if (typeof parsed !== "object" || parsed === null) {
    return null;
  }
  const message = parsed as Record<string, unknown>;
  if (message.op === "ready") {
    return {
      op: "ready",
      limits: {
        audioMaxBytes: limit(message.audio_max_bytes, AUDIO_MAX_BYTES),
        videoMaxBytes: limit(message.video_max_bytes, VIDEO_MAX_BYTES),
      },
    };
  }
  if (message.op === "peers") {
    return { op: "peers", present: idList(message.present), relayOnly: idList(message.relay_only) };
  }
  if (message.op === "demand") {
    return {
      op: "demand",
      demand: {
        audio: message.audio === true,
        screen: message.screen === true,
        camera: message.camera === true,
        keyframe: sourceList(message.keyframe),
      },
    };
  }
  return message.op === "error" ? { op: "error" } : null;
}

export function helloMessage(token: string, webrtc: boolean, unreachable: Id[]): string {
  return JSON.stringify({ op: "hello", token, webrtc, unreachable: unreachable.slice(0, UNREACHABLE_MAX) });
}

export function statusMessage(webrtc: boolean, unreachable: Id[]): string {
  return JSON.stringify({ op: "status", webrtc, unreachable: unreachable.slice(0, UNREACHABLE_MAX) });
}

export function watchMessage(streams: RelayStream[]): string {
  return JSON.stringify({ op: "watch", streams: streams.slice(0, WATCH_MAX) });
}

export function keyframeMessage(userId: Id, source: VideoSource): string {
  return JSON.stringify({ op: "keyframe", user_id: userId, source });
}
