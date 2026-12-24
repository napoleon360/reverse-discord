import type { ClipQuality } from "../activityPrefs";
import type { VideoChunk } from "./ring";
import { CLIP_SAMPLE_RATE } from "./mix";
import type { Mixed } from "./mix";

export type Picture = { width: number; height: number; fps: number; bitrate: number };

export type OpusTrack = { channels: number; sampleRate: number; preSkip: number; packets: { at: number; data: Uint8Array }[] };

const BOXES: Readonly<Record<ClipQuality, Picture>> = {
  "720p30": { width: 1280, height: 720, fps: 30, bitrate: 3_000_000 },
  "1080p30": { width: 1920, height: 1080, fps: 30, bitrate: 5_000_000 },
  "1080p60": { width: 1920, height: 1080, fps: 60, bitrate: 7_000_000 },
};
const OPUS_BITRATE = 128_000;
const OPUS_BLOCK = 960;
const DEFAULT_PRE_SKIP = 312;
const QUEUE_MAX = 24;
const DECODER: VideoDecoderConfig = { codec: "vp8" };

export function pictureOf(quality: ClipQuality, width: number, height: number, enlarge: boolean): Picture {
  const box = BOXES[quality];
  const scale = Math.min(box.width / width, box.height / height, enlarge ? Infinity : 1);
  const even = (value: number): number => Math.max(2, Math.round((value * scale) / 2) * 2);
  return { ...box, width: even(width), height: even(height) };
}

export function encoderConfig(picture: Picture): VideoEncoderConfig {
  return {
    codec: "vp8",
    width: picture.width,
    height: picture.height,
    bitrate: picture.bitrate,
    framerate: picture.fps,
    latencyMode: "realtime",
  };
}

let known: Promise<boolean> | null = null;

export function clipsSupported(): Promise<boolean> {
  known ??= (async () => {
    const present =
      typeof VideoEncoder === "function" &&
      typeof VideoDecoder === "function" &&
      typeof AudioEncoder === "function" &&
      typeof AudioData === "function" &&
      typeof OffscreenCanvas === "function" &&
      typeof AudioWorkletNode === "function";
    if (!present) {
      return false;
    }
    try {
      const [encodes, decodes, sounds] = await Promise.all([
        VideoEncoder.isConfigSupported(encoderConfig(BOXES["720p30"])),
        VideoDecoder.isConfigSupported(DECODER),
        AudioEncoder.isConfigSupported(opusConfig()),
      ]);
      return encodes.supported === true && decodes.supported === true && sounds.supported === true;
    } catch {
      return false;
    }
  })();
  return known;
}

function opusConfig(): AudioEncoderConfig {
  return { codec: "opus", sampleRate: CLIP_SAMPLE_RATE, numberOfChannels: 2, bitrate: OPUS_BITRATE };
}

function drained(codec: { encodeQueueSize?: number; decodeQueueSize?: number }): Promise<void> {
  const size = codec.encodeQueueSize ?? codec.decodeQueueSize ?? 0;
  return size <= QUEUE_MAX ? Promise.resolve() : new Promise((resolve) => setTimeout(resolve, 8)).then(() => drained(codec));
}

export function toChunk(chunk: EncodedVideoChunk): VideoChunk {
  const data = new Uint8Array(chunk.byteLength);
  chunk.copyTo(data);
  return { key: chunk.type === "key", at: chunk.timestamp / 1_000, data };
}

export async function decodeFrames(
  chunks: readonly VideoChunk[],
  onFrame: (frame: VideoFrame, at: number) => void,
  alive: () => boolean,
): Promise<void> {
  let failure: unknown = null;
  const decoder = new VideoDecoder({
    output: (frame) => {
      try {
        if (alive()) {
          onFrame(frame, frame.timestamp / 1_000);
        }
      } catch (caught) {
        failure = caught;
      } finally {
        frame.close();
      }
    },
    error: (caught) => {
      failure = caught;
    },
  });
  try {
    decoder.configure(DECODER);
    for (const chunk of chunks) {
      if (!alive() || failure !== null) {
        break;
      }
      decoder.decode(
        new EncodedVideoChunk({ type: chunk.key ? "key" : "delta", timestamp: Math.round(chunk.at * 1_000), data: chunk.data }),
      );
      await drained(decoder);
    }
    if (failure === null && alive()) {
      await decoder.flush();
    }
  } finally {
    if (decoder.state !== "closed") {
      decoder.close();
    }
  }
  if (failure !== null) {
    throw failure;
  }
}

export async function encodeAgain(
  chunks: readonly VideoChunk[],
  from: number,
  to: number,
  picture: Picture,
  alive: () => boolean,
): Promise<VideoChunk[]> {
  const out: VideoChunk[] = [];
  let failure: unknown = null;
  let first = true;
  const encoder = new VideoEncoder({
    output: (chunk) => out.push(toChunk(chunk)),
    error: (caught) => {
      failure = caught;
    },
  });
  let lead: VideoFrame | null = null;
  const encode = (frame: VideoFrame, at: number): void => {
    const stamped = new VideoFrame(frame, { timestamp: Math.round(at * 1_000) });
    encoder.encode(stamped, { keyFrame: first });
    stamped.close();
    first = false;
  };
  try {
    encoder.configure(encoderConfig(picture));
    await decodeFrames(
      chunks,
      (frame, at) => {
        if (at <= from) {
          lead?.close();
          lead = frame.clone();
          return;
        }
        if (lead !== null) {
          encode(lead, from);
          lead.close();
          lead = null;
        }
        if (at < to) {
          encode(frame, at);
        }
      },
      alive,
    );
    const remaining = lead as VideoFrame | null;
    if (remaining !== null) {
      encode(remaining, from);
      remaining.close();
      lead = null;
    }
    if (alive()) {
      await encoder.flush();
    }
  } finally {
    (lead as VideoFrame | null)?.close();
    if (encoder.state !== "closed") {
      encoder.close();
    }
  }
  if (failure !== null) {
    throw failure;
  }
  return out;
}

function preSkipOf(description: AllowSharedBufferSource | undefined): number {
  if (description === undefined) {
    return DEFAULT_PRE_SKIP;
  }
  const bytes = ArrayBuffer.isView(description)
    ? new Uint8Array(description.buffer, description.byteOffset, description.byteLength)
    : new Uint8Array(description);
  return bytes.byteLength >= 12 ? (bytes[10] ?? 0) + (bytes[11] ?? 0) * 256 : DEFAULT_PRE_SKIP;
}

export async function encodeOpus(mixed: Mixed, alive: () => boolean): Promise<OpusTrack> {
  const track: OpusTrack = { channels: 2, sampleRate: CLIP_SAMPLE_RATE, preSkip: DEFAULT_PRE_SKIP, packets: [] };
  let failure: unknown = null;
  const encoder = new AudioEncoder({
    output: (chunk, metadata) => {
      if (metadata?.decoderConfig?.description !== undefined) {
        track.preSkip = preSkipOf(metadata.decoderConfig.description);
      }
      const data = new Uint8Array(chunk.byteLength);
      chunk.copyTo(data);
      track.packets.push({ at: Math.max(0, chunk.timestamp / 1_000), data });
    },
    error: (caught) => {
      failure = caught;
    },
  });
  try {
    encoder.configure(opusConfig());
    const length = mixed.left.length;
    for (let offset = 0; offset < length && alive() && failure === null; offset += OPUS_BLOCK) {
      const planes = new Float32Array(OPUS_BLOCK * 2);
      planes.set(mixed.left.subarray(offset, Math.min(length, offset + OPUS_BLOCK)), 0);
      planes.set(mixed.right.subarray(offset, Math.min(length, offset + OPUS_BLOCK)), OPUS_BLOCK);
      const data = new AudioData({
        format: "f32-planar",
        sampleRate: CLIP_SAMPLE_RATE,
        numberOfFrames: OPUS_BLOCK,
        numberOfChannels: 2,
        timestamp: Math.round((offset * 1_000_000) / CLIP_SAMPLE_RATE),
        data: planes,
      });
      encoder.encode(data);
      data.close();
      await drained(encoder);
    }
    if (alive() && failure === null) {
      await encoder.flush();
    }
  } finally {
    if (encoder.state !== "closed") {
      encoder.close();
    }
  }
  if (failure !== null) {
    throw failure;
  }
  return track;
}
