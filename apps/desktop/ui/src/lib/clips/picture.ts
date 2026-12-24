import type { ClipQuality } from "../activityPrefs";
import { encoderConfig, pictureOf, toChunk } from "./codec";
import type { Picture } from "./codec";
import { VideoRing } from "./ring";
import type { VideoChunk } from "./ring";

type Reader = { stop: () => void };

type ProcessorConstructor = new (init: { track: MediaStreamTrack; maxBufferSize?: number }) => { readable: ReadableStream<VideoFrame> };

const KEY_EVERY_MS = 1_000;
const STILL_AFTER_MS = 900;
const STILL_CHECK_MS = 500;
const PENDING_MAX = 6;
const FAULTS_MAX = 5;

function readTrack(track: MediaStreamTrack, onFrame: (frame: VideoFrame) => void): Reader | null {
  const Processor = (globalThis as { MediaStreamTrackProcessor?: ProcessorConstructor }).MediaStreamTrackProcessor;
  if (typeof Processor !== "function") {
    return null;
  }
  const reader = new Processor({ track, maxBufferSize: 3 }).readable.getReader();
  let stopped = false;
  void (async () => {
    while (!stopped) {
      const result = await reader.read().catch(() => null);
      if (result === null || result.done) {
        return;
      }
      if (stopped) {
        result.value.close();
        return;
      }
      onFrame(result.value);
    }
  })();
  return {
    stop: () => {
      stopped = true;
      void reader.cancel().catch(() => undefined);
    },
  };
}

function readElement(stream: MediaStream, onFrame: (frame: VideoFrame) => void): Reader {
  const video = document.createElement("video");
  video.muted = true;
  video.playsInline = true;
  video.srcObject = new MediaStream(stream.getVideoTracks());
  let stopped = false;
  const next = (): void => {
    if (stopped) {
      return;
    }
    if (video.videoWidth > 0) {
      onFrame(new VideoFrame(video, { timestamp: Math.round(performance.now() * 1_000) }));
    }
    video.requestVideoFrameCallback(next);
  };
  video.requestVideoFrameCallback(next);
  void video.play().catch(() => undefined);
  return {
    stop: () => {
      stopped = true;
      video.pause();
      video.srcObject = null;
    },
  };
}

export class PictureRecorder {
  readonly ring: VideoRing;
  readonly stream: MediaStream;
  private readonly quality: ClipQuality;
  private readonly enlarge: boolean;
  private readonly allowed: () => boolean;
  private readonly reader: Reader;
  private readonly timer: ReturnType<typeof setInterval>;
  private readonly canvas = new OffscreenCanvas(2, 2);
  private readonly surface = this.canvas.getContext("2d", { alpha: false, desynchronized: true });
  private encoder: VideoEncoder | null = null;
  private picture: Picture | null = null;
  private lastAt = -Infinity;
  private lastKeyAt = -Infinity;
  private painted = false;
  private broken = false;
  private faults = 0;
  private closed = false;

  constructor(stream: MediaStream, track: MediaStreamTrack, seconds: number, quality: ClipQuality, enlarge: boolean, allowed: () => boolean) {
    this.stream = stream;
    this.quality = quality;
    this.enlarge = enlarge;
    this.allowed = allowed;
    this.ring = new VideoRing(seconds + 1);
    const take = (frame: VideoFrame): void => this.take(frame);
    this.reader = readTrack(track, take) ?? readElement(stream, take);
    this.timer = setInterval(() => this.repeatStill(), STILL_CHECK_MS);
  }

  get shape(): Picture | null {
    return this.picture;
  }

  get failed(): boolean {
    return this.faults >= FAULTS_MAX || this.surface === null;
  }

  cut(startMs: number): VideoChunk[] {
    return this.ring.since(startMs).map((chunk) => ({ ...chunk, data: chunk.data.slice() }));
  }

  forget(): void {
    this.dropEncoder();
    this.ring.clear();
    this.painted = false;
    this.surface?.clearRect(0, 0, this.canvas.width, this.canvas.height);
    this.lastKeyAt = -Infinity;
  }

  close(): void {
    if (this.closed) {
      return;
    }
    this.closed = true;
    clearInterval(this.timer);
    this.reader.stop();
    this.forget();
  }

  private take(frame: VideoFrame): void {
    try {
      if (this.closed || !this.allowed() || this.surface === null || this.failed) {
        return;
      }
      const now = performance.now();
      const picture = this.shaped(frame);
      if (now - this.lastAt < 1_000 / picture.fps - 3) {
        return;
      }
      this.paint(frame, picture);
      this.encode(now, picture);
    } finally {
      frame.close();
    }
  }

  private shaped(frame: VideoFrame): Picture {
    if (this.picture === null) {
      this.picture = pictureOf(this.quality, frame.displayWidth, frame.displayHeight, this.enlarge);
      this.canvas.width = this.picture.width;
      this.canvas.height = this.picture.height;
    }
    return this.picture;
  }

  private paint(frame: VideoFrame, picture: Picture): void {
    const surface = this.surface;
    if (surface === null) {
      return;
    }
    const scale = Math.min(picture.width / frame.displayWidth, picture.height / frame.displayHeight);
    const width = frame.displayWidth * scale;
    const height = frame.displayHeight * scale;
    if (picture.width - width > 2 || picture.height - height > 2) {
      surface.fillStyle = "black";
      surface.fillRect(0, 0, picture.width, picture.height);
      surface.drawImage(frame, (picture.width - width) / 2, (picture.height - height) / 2, width, height);
    } else {
      surface.drawImage(frame, 0, 0, picture.width, picture.height);
    }
    this.painted = true;
  }

  private repeatStill(): void {
    const now = performance.now();
    if (this.closed || !this.painted || this.picture === null || now - this.lastAt < STILL_AFTER_MS) {
      return;
    }
    if (this.allowed() && !this.failed) {
      this.encode(now, this.picture);
    }
  }

  private encode(now: number, picture: Picture): void {
    const encoder = this.ensureEncoder(picture);
    if (encoder === null || encoder.encodeQueueSize > PENDING_MAX) {
      return;
    }
    const keyFrame = now - this.lastKeyAt >= KEY_EVERY_MS;
    const frame = new VideoFrame(this.canvas, { timestamp: Math.round(now * 1_000) });
    try {
      encoder.encode(frame, { keyFrame });
      this.lastAt = now;
      if (keyFrame) {
        this.lastKeyAt = now;
      }
    } catch {
      this.faults += 1;
      this.dropEncoder();
    } finally {
      frame.close();
    }
  }

  private ensureEncoder(picture: Picture): VideoEncoder | null {
    if (this.encoder !== null && this.encoder.state === "configured") {
      return this.encoder;
    }
    this.dropEncoder();
    this.lastKeyAt = -Infinity;
    const encoder = new VideoEncoder({
      output: (chunk) => {
        if (this.encoder !== encoder) {
          return;
        }
        if (!this.allowed()) {
          this.broken = true;
          this.lastKeyAt = -Infinity;
          return;
        }
        if (this.broken && chunk.type !== "key") {
          return;
        }
        this.broken = false;
        this.faults = 0;
        this.ring.push(toChunk(chunk));
      },
      error: () => {
        this.faults += 1;
        if (this.encoder === encoder) {
          this.encoder = null;
        }
      },
    });
    try {
      encoder.configure(encoderConfig(picture));
      this.encoder = encoder;
    } catch {
      this.faults += 1;
      this.encoder = null;
    }
    return this.encoder;
  }

  private dropEncoder(): void {
    const encoder = this.encoder;
    this.encoder = null;
    if (encoder !== null && encoder.state !== "closed") {
      encoder.close();
    }
  }
}
