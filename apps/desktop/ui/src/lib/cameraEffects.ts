import type { AudioPrefs, CameraEffect } from "./audioPrefs";
import { PRESET_HEIGHT, PRESET_WIDTH, isPreset, paintPreset } from "./cameraBackdrops";
import type { Painter2D } from "./cameraBackdrops";
import {
  BACKDROP_MAX_CHARS,
  MASK_HEIGHT,
  MASK_WIDTH,
  MaskSmoother,
  MotionMask,
  coverRect,
  lumaOf,
  maskAlpha,
} from "./cameraMask";
import { SEGMENT_FAILED, SEGMENT_SLOW, claimCamera, releaseCamera, reportCamera } from "./cameraStatus";
import { loadPersonalBackdrop } from "./backdropStore";
import { effectRoute, engineCaps } from "./engineCaps";
import { Segmenter } from "./segmentation";
import type { SegmentMask } from "./segmentation";
import { holdRelease } from "./webrtc";

export type EffectSettings = { effect: CameraEffect; color: string; image: string | null };

type Surface = OffscreenCanvas | HTMLCanvasElement;
type Painter = OffscreenCanvasRenderingContext2D | CanvasRenderingContext2D;
type Frame = CanvasImageSource & { close: () => void; timestamp: number; displayWidth: number; displayHeight: number };
type FrameReader = { read: () => Promise<{ value?: Frame; done: boolean }>; cancel: () => Promise<void> };
type FrameWriter = { write: (frame: unknown) => Promise<void>; close: () => Promise<void> };
type ProcessorCtor = new (init: { track: MediaStreamTrack }) => { readable: { getReader: () => FrameReader } };
type GeneratorCtor = new (init: { kind: "video" }) => MediaStreamTrack & { writable: { getWriter: () => FrameWriter } };
type FrameCtor = new (source: CanvasImageSource, init: { timestamp: number }) => unknown;
type Insertable = { MediaStreamTrackProcessor?: ProcessorCtor; MediaStreamTrackGenerator?: GeneratorCtor; VideoFrame?: FrameCtor };

const DEFAULT_WIDTH = 1280;
const DEFAULT_HEIGHT = 720;
const FRAME_RATE = 30;
const BLUR_LIGHT = { scale: 4, radius: "blur(5px)" };
const BLUR_STRONG = { scale: 8, radius: "blur(9px)" };
const BLUR_OVERSCAN = 8;
const UNFILTERED_SCALE = 10;
const PAINT_FAILURES = 15;
const EDGE_FEATHER = "blur(2px)";
const BACKDROP_WIDTH = 640;
const BACKDROP_HEIGHT = 360;

function surface(width: number, height: number): Surface {
  if (typeof OffscreenCanvas === "function") {
    return new OffscreenCanvas(width, height);
  }
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  return canvas;
}

function painter(target: Surface, frequent = false): Painter {
  const drawn = target.getContext("2d", { willReadFrequently: frequent }) as Painter | null;
  if (drawn === null) {
    throw new Error("Le canevas 2D n'est pas disponible");
  }
  return drawn;
}

async function loadBackdrop(source: string | null): Promise<ImageBitmap | null> {
  if (source === null || typeof createImageBitmap !== "function") {
    return null;
  }
  const match = /^data:(image\/(?:jpeg|png|webp));base64,([A-Za-z0-9+/=]+)$/.exec(source);
  if (match === null) {
    return null;
  }
  try {
    const bytes = Uint8Array.from(atob(match[2]), (character) => character.charCodeAt(0));
    return await createImageBitmap(new Blob([bytes], { type: match[1] }));
  } catch {
    return null;
  }
}

function presetSurface(effect: CameraEffect): Surface | null {
  if (!isPreset(effect)) {
    return null;
  }
  const target = surface(PRESET_WIDTH, PRESET_HEIGHT);
  paintPreset(painter(target) as unknown as Painter2D, effect, PRESET_WIDTH, PRESET_HEIGHT);
  return target;
}

class Compositor {
  private readonly width: number;
  private readonly height: number;
  private readonly out: Painter;
  private readonly front: Painter;
  private readonly frontSurface: Surface;
  private readonly blurSurface: Surface;
  private readonly blurred: Painter;
  private readonly probe: Painter;
  private readonly motionSurface: Surface;
  private readonly motionPainter: Painter;
  private readonly motionImage: ImageData;
  private segmentSurface: Surface | null = null;
  private segmentPainter: Painter | null = null;
  private segmentImage: ImageData | null = null;
  private readonly luma = new Float32Array(MASK_WIDTH * MASK_HEIGHT);
  private readonly motion = new MotionMask();
  private readonly smoother = new MaskSmoother();
  private readonly settings: EffectSettings;
  private readonly backdrop: ImageBitmap | null;
  private readonly preset: Surface | null;
  private readonly blur: { scale: number; radius: string; overscan: number };
  private segmenter: Segmenter | null = null;
  private hasMask = false;
  private readonly status: number;
  private stopped = false;

  constructor(target: Surface, settings: EffectSettings, backdrop: ImageBitmap | null) {
    this.settings = settings;
    this.backdrop = backdrop;
    this.width = target.width;
    this.height = target.height;
    this.out = painter(target);
    this.frontSurface = surface(this.width, this.height);
    this.front = painter(this.frontSurface);
    const blur = settings.effect === "blur-strong" ? BLUR_STRONG : BLUR_LIGHT;
    this.blur =
      "filter" in this.out
        ? { ...blur, overscan: BLUR_OVERSCAN }
        : { ...blur, scale: blur.scale * UNFILTERED_SCALE, overscan: 0 };
    this.blurSurface = surface(
      Math.max(1, Math.round(this.width / this.blur.scale)),
      Math.max(1, Math.round(this.height / this.blur.scale)),
    );
    this.blurred = painter(this.blurSurface);
    this.probe = painter(surface(MASK_WIDTH, MASK_HEIGHT), true);
    this.motionSurface = surface(MASK_WIDTH, MASK_HEIGHT);
    this.motionPainter = painter(this.motionSurface);
    this.motionImage = this.motionPainter.createImageData(MASK_WIDTH, MASK_HEIGHT);
    this.preset = presetSurface(settings.effect);
    this.status = claimCamera(() => this.startSegmenter());
    this.startSegmenter();
  }

  private startSegmenter(): void {
    if (this.stopped) {
      return;
    }
    this.segmenter?.close();
    this.smoother.reset();
    this.hasMask = false;
    reportCamera(this.status, { mode: "loading", notice: null, canRetry: false, load: null });
    let opened: Segmenter;
    try {
      opened = new Segmenter({
        onReady: () => reportCamera(this.status, { mode: "segment" }),
        onFailed: () => this.toMotion(SEGMENT_FAILED),
        onMask: (mask, verdict, load) => {
          if (verdict === "fallback") {
            this.toMotion(SEGMENT_SLOW);
            return;
          }
          this.takeMask(mask);
          reportCamera(this.status, { load });
        },
      });
    } catch {
      this.toMotion(SEGMENT_FAILED);
      return;
    }
    this.segmenter = opened;
  }

  private toMotion(notice: string): void {
    this.segmenter?.close();
    this.segmenter = null;
    this.hasMask = false;
    if (!this.stopped) {
      reportCamera(this.status, { mode: "motion", notice, canRetry: true });
    }
  }

  private takeMask(mask: SegmentMask): void {
    const values = this.smoother.update(mask.values, mask.width, mask.height);
    if (this.segmentImage === null || this.segmentImage.width !== mask.width || this.segmentImage.height !== mask.height) {
      this.segmentSurface = surface(mask.width, mask.height);
      this.segmentPainter = painter(this.segmentSurface);
      this.segmentImage = this.segmentPainter.createImageData(mask.width, mask.height);
    }
    maskAlpha(values, this.segmentImage.data);
    this.segmentPainter?.putImageData(this.segmentImage, 0, 0);
    this.hasMask = true;
  }

  private maskSource(source: CanvasImageSource): Surface {
    try {
      if (this.segmenter?.offer(source, performance.now()) === "fallback") {
        this.toMotion(SEGMENT_SLOW);
      }
    } catch {
      this.toMotion(SEGMENT_FAILED);
    }
    if (this.hasMask && this.segmentSurface !== null) {
      return this.segmentSurface;
    }
    this.probe.drawImage(source, 0, 0, MASK_WIDTH, MASK_HEIGHT);
    const pixels = this.probe.getImageData(0, 0, MASK_WIDTH, MASK_HEIGHT).data;
    maskAlpha(this.motion.update(lumaOf(pixels, this.luma)), this.motionImage.data);
    this.motionPainter.putImageData(this.motionImage, 0, 0);
    return this.motionSurface;
  }

  private background(source: CanvasImageSource): void {
    const { width, height } = this;
    const effect = this.settings.effect;
    if (effect === "blur" || effect === "blur-strong") {
      const small = this.blurSurface;
      this.blurred.filter = this.blur.radius;
      this.blurred.drawImage(
        source,
        -this.blur.overscan,
        -this.blur.overscan,
        small.width + 2 * this.blur.overscan,
        small.height + 2 * this.blur.overscan,
      );
      this.out.imageSmoothingEnabled = true;
      this.out.drawImage(small, 0, 0, width, height);
      return;
    }
    const picture = effect === "image" ? this.backdrop : this.preset;
    if (picture !== null) {
      const box = coverRect(picture.width, picture.height, width, height);
      this.out.drawImage(picture, box.x, box.y, box.width, box.height);
      return;
    }
    this.out.fillStyle = this.settings.color;
    this.out.fillRect(0, 0, width, height);
  }

  paint(source: CanvasImageSource): void {
    const { width, height } = this;
    const mask = this.maskSource(source);
    this.front.globalCompositeOperation = "source-over";
    this.front.filter = "none";
    this.front.clearRect(0, 0, width, height);
    this.front.drawImage(source, 0, 0, width, height);
    this.front.globalCompositeOperation = "destination-in";
    this.front.imageSmoothingEnabled = true;
    this.front.filter = EDGE_FEATHER;
    this.front.drawImage(mask, 0, 0, width, height);
    this.front.filter = "none";
    this.out.globalCompositeOperation = "source-over";
    this.background(source);
    this.out.drawImage(this.frontSurface, 0, 0);
  }

  stop(): void {
    this.stopped = true;
    this.segmenter?.close();
    this.segmenter = null;
    releaseCamera(this.status);
  }
}

function sizeOf(track: MediaStreamTrack): { width: number; height: number } {
  const settings = track.getSettings();
  return {
    width: settings.width && settings.width > 0 ? settings.width : DEFAULT_WIDTH,
    height: settings.height && settings.height > 0 ? settings.height : DEFAULT_HEIGHT,
  };
}

class PaintGuard {
  private failures = 0;
  private readonly lost: () => void;

  constructor(lost: () => void) {
    this.lost = lost;
  }

  painted(): void {
    this.failures = 0;
  }

  failed(): void {
    this.failures += 1;
    if (this.failures === PAINT_FAILURES) {
      this.lost();
    }
  }
}

function finish(raw: MediaStream, output: MediaStream, stop: () => void): MediaStream {
  const source = raw.getVideoTracks()[0];
  const shown = output.getVideoTracks()[0];
  let released = false;
  const release = (): void => {
    if (released) {
      return;
    }
    released = true;
    stop();
    for (const track of raw.getTracks()) {
      track.stop();
    }
    for (const track of output.getTracks()) {
      track.stop();
    }
  };
  if (shown !== undefined) {
    shown.contentHint = "motion";
  }
  source?.addEventListener(
    "ended",
    () => {
      release();
      shown?.dispatchEvent(new Event("ended"));
    },
    { once: true },
  );
  holdRelease(output, release);
  return output;
}

function throughInsertable(raw: MediaStream, settings: EffectSettings, backdrop: ImageBitmap | null, lost: () => void): MediaStream | null {
  const scope = globalThis as unknown as Insertable;
  const track = raw.getVideoTracks()[0];
  if (
    track === undefined ||
    scope.MediaStreamTrackProcessor === undefined ||
    scope.MediaStreamTrackGenerator === undefined ||
    scope.VideoFrame === undefined ||
    typeof OffscreenCanvas !== "function"
  ) {
    return null;
  }
  const VideoFrameOf = scope.VideoFrame;
  const { width, height } = sizeOf(track);
  const target = surface(width, height);
  const compositor = new Compositor(target, settings, backdrop);
  const reader = new scope.MediaStreamTrackProcessor({ track }).readable.getReader();
  const generator = new scope.MediaStreamTrackGenerator({ kind: "video" });
  const writer = generator.writable.getWriter();
  const guard = new PaintGuard(lost);
  let stopped = false;
  const pump = async (): Promise<void> => {
    while (!stopped) {
      const { value: frame, done } = await reader.read();
      if (done || frame === undefined) {
        return;
      }
      try {
        compositor.paint(frame);
        const painted = new VideoFrameOf(target as CanvasImageSource, { timestamp: frame.timestamp });
        frame.close();
        await writer.write(painted);
        guard.painted();
      } catch {
        frame.close();
        guard.failed();
      }
    }
  };
  void pump().catch(() => stopped || lost());
  return finish(raw, new MediaStream([generator]), () => {
    stopped = true;
    compositor.stop();
    void reader.cancel().catch(() => undefined);
    void writer.close().catch(() => undefined);
  });
}

async function throughCanvas(raw: MediaStream, settings: EffectSettings, backdrop: ImageBitmap | null, lost: () => void): Promise<MediaStream> {
  const track = raw.getVideoTracks()[0];
  if (track === undefined) {
    throw new Error("La caméra n'a donné aucune image");
  }
  const { width, height } = sizeOf(track);
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  const compositor = new Compositor(canvas, settings, backdrop);
  const video = document.createElement("video");
  video.muted = true;
  video.playsInline = true;
  video.srcObject = raw;
  await video.play().catch(() => undefined);
  let stopped = false;
  let timer: ReturnType<typeof setTimeout> | null = null;
  const guard = new PaintGuard(lost);
  const tick = (): void => {
    if (stopped) {
      return;
    }
    if (video.readyState >= 2) {
      try {
        compositor.paint(video);
        guard.painted();
      } catch {
        guard.failed();
      }
    }
    if (stopped) {
      return;
    }
    timer = setTimeout(tick, 1000 / FRAME_RATE);
  };
  tick();
  return finish(raw, canvas.captureStream(FRAME_RATE), () => {
    stopped = true;
    compositor.stop();
    if (timer !== null) {
      clearTimeout(timer);
    }
    video.srcObject = null;
  });
}

export async function applyCameraEffect(raw: MediaStream, settings: EffectSettings, lost: () => void): Promise<MediaStream> {
  if (settings.effect === "none") {
    return raw;
  }
  if (effectRoute(engineCaps()) === null) {
    throw new Error("Ce moteur web ne sait pas composer un arrière-plan");
  }
  const backdrop = settings.effect === "image" ? await loadBackdrop(settings.image) : null;
  return throughInsertable(raw, settings, backdrop, lost) ?? (await throughCanvas(raw, settings, backdrop, lost));
}

export async function backdropFromFile(file: File): Promise<string | null> {
  if (!file.type.startsWith("image/") || typeof createImageBitmap !== "function") {
    return null;
  }
  try {
    const bitmap = await createImageBitmap(file);
    const canvas = document.createElement("canvas");
    canvas.width = BACKDROP_WIDTH;
    canvas.height = BACKDROP_HEIGHT;
    const drawn = canvas.getContext("2d");
    if (drawn === null) {
      return null;
    }
    const box = coverRect(bitmap.width, bitmap.height, BACKDROP_WIDTH, BACKDROP_HEIGHT);
    drawn.drawImage(bitmap, box.x, box.y, box.width, box.height);
    bitmap.close();
    for (const quality of [0.82, 0.65, 0.5]) {
      const encoded = canvas.toDataURL("image/jpeg", quality);
      if (encoded.length <= BACKDROP_MAX_CHARS) {
        return encoded;
      }
    }
    return null;
  } catch {
    return null;
  }
}

export async function decorate(
  raw: MediaStream,
  prefs: Pick<AudioPrefs, "cameraEffect" | "cameraColor">,
  lost: () => void,
): Promise<MediaStream> {
  const image = prefs.cameraEffect === "image" ? await loadPersonalBackdrop().catch(() => null) : null;
  return applyCameraEffect(raw, { effect: prefs.cameraEffect, color: prefs.cameraColor, image }, lost);
}
