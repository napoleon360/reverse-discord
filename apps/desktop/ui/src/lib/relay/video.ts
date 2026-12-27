import type { VideoSource } from "../api";
import { kindOf } from "./protocol";
import type { RelayFrame } from "./protocol";
import { VP8_DECODER_CONFIG, vp8EncoderConfig } from "./support";
import type { RelayOutlet } from "./veil";

export type FlowStats = {
  width: number | null;
  height: number | null;
  fps: number | null;
  kbps: number | null;
  frames: number;
  skipped?: number;
  keyframes?: number;
  largestKeyframe?: number;
};

type Limits = { maxWidth: number; maxHeight: number; bitrate: number };

type Size = { width: number; height: number };

type FlowSample = { frames: number; bytes: number; at: number };

type Pump = { stop: () => void };

type TrackProcessor = { readable: ReadableStream<VideoFrame> };

type TrackProcessorConstructor = new (init: {
  track: MediaStreamTrack;
  maxBufferSize?: number;
}) => TrackProcessor;

const LIMITS: Record<VideoSource, Limits> = {
  screen: { maxWidth: 1280, maxHeight: 720, bitrate: 1_500_000 },
  camera: { maxWidth: 640, maxHeight: 480, bitrate: 600_000 },
};
const FRAME_RATE = 15;
const FRAME_INTERVAL_MS = 1000 / FRAME_RATE;
const FRAME_SLACK_MS = 4;
const KEYFRAME_INTERVAL_MS = 5_000;
const IDLE_REFRESH_MS = 1_000;
const IDLE_POLL_MS = 100;
const BACKLOG_BYTES = 48 * 1024;
const ENCODE_QUEUE_MAX = 2;
const DECODE_QUEUE_MAX = 10;
const KEYFRAME_ASK_MS = 1_000;
const FAULT_LIMIT = 5;

function trackProcessor(): TrackProcessorConstructor | null {
  const candidate = (globalThis as { MediaStreamTrackProcessor?: TrackProcessorConstructor })
    .MediaStreamTrackProcessor;
  return typeof candidate === "function" ? candidate : null;
}

class TrackReader {
  private readonly reader: ReadableStreamDefaultReader<VideoFrame>;
  private sink: ((frame: VideoFrame) => void) | null = null;
  private wake: (() => void) | null = null;
  private done = false;

  constructor(reader: ReadableStreamDefaultReader<VideoFrame>) {
    this.reader = reader;
    void this.loop();
  }

  attach(sink: (frame: VideoFrame) => void): void {
    this.sink = sink;
    this.rouse();
  }

  detach(): void {
    this.sink = null;
  }

  close(): void {
    this.done = true;
    this.sink = null;
    this.rouse();
    void this.reader.cancel().catch(() => undefined);
  }

  private rouse(): void {
    const wake = this.wake;
    this.wake = null;
    wake?.();
  }

  private async loop(): Promise<void> {
    while (!this.done) {
      if (this.sink === null) {
        await new Promise<void>((resolve) => {
          this.wake = resolve;
        });
        continue;
      }
      const result = await this.reader.read().catch(() => null);
      if (result === null || result.done) {
        return;
      }
      const sink = this.sink;
      if (sink === null || this.done) {
        result.value.close();
      } else {
        sink(result.value);
      }
    }
  }
}

function openReader(track: MediaStreamTrack): TrackReader | null {
  const Processor = trackProcessor();
  if (Processor === null) {
    return null;
  }
  try {
    return new TrackReader(new Processor({ track, maxBufferSize: 2 }).readable.getReader());
  } catch {
    return null;
  }
}

function fit(width: number, height: number, limits: Limits): Size {
  const scale = Math.min(1, limits.maxWidth / width, limits.maxHeight / height);
  const even = (value: number): number => Math.max(2, Math.floor((value * scale) / 2) * 2);
  return { width: even(width), height: even(height) };
}

function measure(
  previous: FlowSample | null,
  frames: number,
  bytes: number,
  at: number,
): { fps: number | null; kbps: number | null } {
  if (previous === null || at <= previous.at) {
    return { fps: null, kbps: null };
  }
  const seconds = (at - previous.at) / 1000;
  return {
    fps: (frames - previous.frames) / seconds,
    kbps: Math.round(((bytes - previous.bytes) * 8) / 1000 / seconds),
  };
}

export class RelayVideoSender {
  private readonly source: VideoSource;
  private readonly outlet: RelayOutlet;
  private track: MediaStreamTrack;
  private wanted = false;
  private closed = false;
  private pump: Pump | null = null;
  private reader: TrackReader | null = null;
  private idleTimer: ReturnType<typeof setInterval> | null = null;
  private encoder: VideoEncoder | null = null;
  private size: Size | null = null;
  private latest: VideoFrame | null = null;
  private fresh = false;
  private forceKey = true;
  private lastKeyAt = 0;
  private lastFrameAt = 0;
  private dueAt = 0;
  private faults = 0;
  private frames = 0;
  private bytes = 0;
  private skipped = 0;
  private keyframes = 0;
  private largestKeyframe = 0;
  private sample: FlowSample | null = null;

  constructor(source: VideoSource, track: MediaStreamTrack, outlet: RelayOutlet) {
    this.source = source;
    this.track = track;
    this.outlet = outlet;
  }

  replaceTrack(track: MediaStreamTrack): void {
    if (this.track === track) {
      return;
    }
    const running = this.idleTimer !== null;
    if (running) {
      this.stop();
    }
    this.reader?.close();
    this.reader = null;
    this.track = track;
    if (running) {
      this.start();
    }
  }

  setDemand(wanted: boolean, keyframe: boolean): void {
    if (keyframe) {
      this.forceKey = true;
    }
    if (wanted === this.wanted || this.closed) {
      return;
    }
    this.wanted = wanted;
    if (wanted) {
      this.start();
    } else {
      this.stop();
    }
  }

  stats(): FlowStats | null {
    if (!this.wanted || this.size === null) {
      return null;
    }
    const at = performance.now();
    const rates = measure(this.sample, this.frames, this.bytes, at);
    this.sample = { frames: this.frames, bytes: this.bytes, at };
    return {
      width: this.size.width,
      height: this.size.height,
      ...rates,
      frames: this.frames,
      skipped: this.skipped,
      keyframes: this.keyframes,
      largestKeyframe: this.largestKeyframe,
    };
  }

  close(): void {
    this.closed = true;
    this.wanted = false;
    this.stop();
    this.reader?.close();
    this.reader = null;
  }

  private start(): void {
    this.forceKey = true;
    this.faults = 0;
    this.sample = null;
    this.reader ??= openReader(this.track);
    if (this.reader !== null) {
      this.reader.attach((frame) => this.offer(frame));
    } else {
      this.pump = this.readElement();
    }
    this.idleTimer = setInterval(() => this.refresh(), IDLE_POLL_MS);
  }

  private stop(): void {
    this.reader?.detach();
    this.pump?.stop();
    this.pump = null;
    if (this.idleTimer !== null) {
      clearInterval(this.idleTimer);
      this.idleTimer = null;
    }
    this.latest?.close();
    this.latest = null;
    this.fresh = false;
    this.dropEncoder();
  }

  private readElement(): Pump {
    const video = document.createElement("video");
    video.muted = true;
    video.playsInline = true;
    video.srcObject = new MediaStream([this.track]);
    void video.play().catch(() => undefined);
    const timer = setInterval(() => {
      if (video.readyState < HTMLMediaElement.HAVE_CURRENT_DATA || video.videoWidth === 0) {
        return;
      }
      try {
        this.offer(new VideoFrame(video, { timestamp: Math.round(performance.now() * 1000) }));
      } catch {
        return;
      }
    }, FRAME_INTERVAL_MS);
    return {
      stop: () => {
        clearInterval(timer);
        video.pause();
        video.srcObject = null;
      },
    };
  }

  private offer(frame: VideoFrame): void {
    if (this.closed || !this.wanted) {
      frame.close();
      return;
    }
    this.latest?.close();
    this.latest = frame;
    this.fresh = true;
    const now = performance.now();
    if (now + FRAME_SLACK_MS >= this.dueAt) {
      const next = this.dueAt + FRAME_INTERVAL_MS;
      this.dueAt = next < now ? now + FRAME_INTERVAL_MS : next;
      this.encode(now);
    }
  }

  private refresh(): void {
    const now = performance.now();
    const idle = now - this.lastFrameAt;
    if (idle >= IDLE_REFRESH_MS || ((this.fresh || this.forceKey) && idle >= FRAME_INTERVAL_MS)) {
      this.encode(now);
    }
  }

  private encode(now: number): void {
    const frame = this.latest;
    if (frame === null || this.closed || !this.wanted || this.faults >= FAULT_LIMIT) {
      return;
    }
    this.lastFrameAt = now;
    this.fresh = false;
    if (!this.outlet.open) {
      this.forceKey = true;
      return;
    }
    const encoder = this.ensureEncoder(fit(frame.displayWidth, frame.displayHeight, LIMITS[this.source]));
    if (encoder === null) {
      return;
    }
    if (this.outlet.backlog > BACKLOG_BYTES || encoder.encodeQueueSize > ENCODE_QUEUE_MAX) {
      this.skipped += 1;
      return;
    }
    const keyFrame = this.forceKey || now - this.lastKeyAt >= KEYFRAME_INTERVAL_MS;
    try {
      const stamped = new VideoFrame(frame, { timestamp: Math.round(now * 1000) });
      try {
        encoder.encode(stamped, { keyFrame });
      } finally {
        stamped.close();
      }
    } catch {
      this.faults += 1;
      this.forceKey = true;
      this.dropEncoder();
      return;
    }
    if (keyFrame) {
      this.forceKey = false;
      this.lastKeyAt = now;
    }
  }

  private ensureEncoder(size: Size): VideoEncoder | null {
    const current = this.encoder;
    const same = this.size !== null && this.size.width === size.width && this.size.height === size.height;
    if (current !== null && current.state === "configured" && same) {
      return current;
    }
    this.dropEncoder();
    this.forceKey = true;
    try {
      const encoder = new VideoEncoder({
        output: (chunk: EncodedVideoChunk) => this.deliver(chunk),
        error: () => {
          this.faults += 1;
          this.forceKey = true;
          if (this.encoder === encoder) {
            this.encoder = null;
          }
        },
      });
      encoder.configure(vp8EncoderConfig(size.width, size.height, LIMITS[this.source].bitrate, FRAME_RATE));
      this.encoder = encoder;
      this.size = size;
    } catch {
      this.faults += 1;
      this.encoder = null;
    }
    return this.encoder;
  }

  private deliver(chunk: EncodedVideoChunk): void {
    const size = chunk.byteLength;
    const payload = new Uint8Array(size);
    chunk.copyTo(payload);
    const lost = (): void => {
      this.forceKey = true;
    };
    if (!this.outlet.sendMedia(kindOf(this.source), chunk.type === "key", chunk.timestamp, payload, lost)) {
      lost();
      return;
    }
    this.faults = 0;
    this.frames += 1;
    this.bytes += size;
    if (chunk.type === "key") {
      this.keyframes += 1;
      this.largestKeyframe = Math.max(this.largestKeyframe, size);
    }
  }

  private dropEncoder(): void {
    const encoder = this.encoder;
    this.encoder = null;
    if (encoder !== null && encoder.state !== "closed") {
      encoder.close();
    }
  }
}

export class RelayVideoReceiver {
  readonly stream: MediaStream;
  private readonly canvas: HTMLCanvasElement;
  private readonly surface: CanvasRenderingContext2D | null;
  private readonly askKeyframe: () => void;
  private decoder: VideoDecoder | null = null;
  private awaitingKey = true;
  private askedAt = 0;
  private closed = false;
  private size: Size | null = null;
  private frames = 0;
  private bytes = 0;
  private sample: FlowSample | null = null;

  constructor(askKeyframe: () => void) {
    this.askKeyframe = askKeyframe;
    this.canvas = document.createElement("canvas");
    this.surface = this.canvas.getContext("2d");
    this.stream = this.canvas.captureStream();
  }

  push(frame: RelayFrame): void {
    if (this.closed) {
      return;
    }
    this.bytes += frame.payload.byteLength;
    let decoder = this.decoder;
    if (decoder === null || decoder.state !== "configured") {
      decoder = this.open();
      this.awaitingKey = true;
    }
    if (decoder === null) {
      return;
    }
    try {
      if (decoder.decodeQueueSize > DECODE_QUEUE_MAX) {
        decoder.reset();
        decoder.configure(VP8_DECODER_CONFIG);
        this.awaitingKey = true;
      }
      if (this.awaitingKey && !frame.keyframe) {
        this.ask();
        return;
      }
      this.awaitingKey = false;
      decoder.decode(
        new EncodedVideoChunk({
          type: frame.keyframe ? "key" : "delta",
          timestamp: frame.timestampUs,
          data: frame.payload,
        }),
      );
    } catch {
      this.discard(decoder);
      this.ask();
    }
  }

  restart(): void {
    this.awaitingKey = true;
  }

  miss(): void {
    this.awaitingKey = true;
    this.ask();
  }

  stats(): FlowStats {
    const at = performance.now();
    const rates = measure(this.sample, this.frames, this.bytes, at);
    this.sample = { frames: this.frames, bytes: this.bytes, at };
    return {
      width: this.size?.width ?? null,
      height: this.size?.height ?? null,
      ...rates,
      frames: this.frames,
    };
  }

  close(): void {
    this.closed = true;
    if (this.decoder !== null) {
      this.discard(this.decoder);
    }
    for (const track of this.stream.getTracks()) {
      track.stop();
    }
    this.canvas.width = 0;
    this.canvas.height = 0;
  }

  private ask(): void {
    const now = performance.now();
    if (now - this.askedAt >= KEYFRAME_ASK_MS) {
      this.askedAt = now;
      this.askKeyframe();
    }
  }

  private open(): VideoDecoder | null {
    try {
      const decoder = new VideoDecoder({
        output: (frame: VideoFrame) => this.paint(frame),
        error: () => {
          if (this.decoder === decoder) {
            this.decoder = null;
            this.awaitingKey = true;
            this.ask();
          }
        },
      });
      decoder.configure(VP8_DECODER_CONFIG);
      this.decoder = decoder;
    } catch {
      this.decoder = null;
    }
    return this.decoder;
  }

  private discard(decoder: VideoDecoder): void {
    if (this.decoder === decoder) {
      this.decoder = null;
    }
    this.awaitingKey = true;
    if (decoder.state !== "closed") {
      decoder.close();
    }
  }

  private paint(frame: VideoFrame): void {
    const width = frame.displayWidth;
    const height = frame.displayHeight;
    if (this.closed || this.surface === null || width === 0 || height === 0) {
      frame.close();
      return;
    }
    if (this.canvas.width !== width || this.canvas.height !== height) {
      this.canvas.width = width;
      this.canvas.height = height;
    }
    this.surface.drawImage(frame, 0, 0, width, height);
    frame.close();
    this.size = { width, height };
    this.frames += 1;
  }
}
