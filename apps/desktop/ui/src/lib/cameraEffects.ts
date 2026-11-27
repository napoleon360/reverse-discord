import type { AudioPrefs, CameraEffect } from "./audioPrefs";
import {
  BACKDROP_KEY,
  BACKDROP_MAX_CHARS,
  MASK_HEIGHT,
  MASK_WIDTH,
  MotionMask,
  coverRect,
  lumaOf,
  maskAlpha,
  readBackdrop,
} from "./cameraMask";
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
const BLUR_SCALE = 4;
const BLUR_RADIUS = "blur(5px)";
const BLUR_OVERSCAN = 8;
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
  try {
    const blob = await (await fetch(source)).blob();
    return await createImageBitmap(blob);
  } catch {
    return null;
  }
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
  private readonly maskSurface: Surface;
  private readonly masker: Painter;
  private readonly maskImage: ImageData;
  private readonly luma = new Float32Array(MASK_WIDTH * MASK_HEIGHT);
  private readonly motion = new MotionMask();
  private readonly settings: EffectSettings;
  private readonly backdrop: ImageBitmap | null;

  constructor(target: Surface, settings: EffectSettings, backdrop: ImageBitmap | null) {
    this.settings = settings;
    this.backdrop = backdrop;
    this.width = target.width;
    this.height = target.height;
    this.out = painter(target);
    this.frontSurface = surface(this.width, this.height);
    this.front = painter(this.frontSurface);
    this.blurSurface = surface(
      Math.max(1, Math.round(this.width / BLUR_SCALE)),
      Math.max(1, Math.round(this.height / BLUR_SCALE)),
    );
    this.blurred = painter(this.blurSurface);
    this.probe = painter(surface(MASK_WIDTH, MASK_HEIGHT), true);
    this.maskSurface = surface(MASK_WIDTH, MASK_HEIGHT);
    this.masker = painter(this.maskSurface);
    this.maskImage = this.masker.createImageData(MASK_WIDTH, MASK_HEIGHT);
  }

  paint(source: CanvasImageSource): void {
    const { width, height } = this;
    this.probe.drawImage(source, 0, 0, MASK_WIDTH, MASK_HEIGHT);
    const pixels = this.probe.getImageData(0, 0, MASK_WIDTH, MASK_HEIGHT).data;
    maskAlpha(this.motion.update(lumaOf(pixels, this.luma)), this.maskImage.data);
    this.masker.putImageData(this.maskImage, 0, 0);

    this.front.globalCompositeOperation = "source-over";
    this.front.clearRect(0, 0, width, height);
    this.front.drawImage(source, 0, 0, width, height);
    this.front.globalCompositeOperation = "destination-in";
    this.front.imageSmoothingEnabled = true;
    this.front.drawImage(this.maskSurface, 0, 0, width, height);

    this.out.globalCompositeOperation = "source-over";
    if (this.settings.effect === "blur") {
      const small = this.blurSurface;
      this.blurred.filter = BLUR_RADIUS;
      this.blurred.drawImage(
        source,
        -BLUR_OVERSCAN,
        -BLUR_OVERSCAN,
        small.width + 2 * BLUR_OVERSCAN,
        small.height + 2 * BLUR_OVERSCAN,
      );
      this.out.imageSmoothingEnabled = true;
      this.out.drawImage(small, 0, 0, width, height);
    } else if (this.settings.effect === "image" && this.backdrop !== null) {
      const box = coverRect(this.backdrop.width, this.backdrop.height, width, height);
      this.out.drawImage(this.backdrop, box.x, box.y, box.width, box.height);
    } else {
      this.out.fillStyle = this.settings.color;
      this.out.fillRect(0, 0, width, height);
    }
    this.out.drawImage(this.frontSurface, 0, 0);
  }
}

function sizeOf(track: MediaStreamTrack): { width: number; height: number } {
  const settings = track.getSettings();
  return {
    width: settings.width && settings.width > 0 ? settings.width : DEFAULT_WIDTH,
    height: settings.height && settings.height > 0 ? settings.height : DEFAULT_HEIGHT,
  };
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

function throughInsertable(raw: MediaStream, settings: EffectSettings, backdrop: ImageBitmap | null): MediaStream | null {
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
  const reader = new scope.MediaStreamTrackProcessor({ track }).readable.getReader();
  const generator = new scope.MediaStreamTrackGenerator({ kind: "video" });
  const writer = generator.writable.getWriter();
  const { width, height } = sizeOf(track);
  const target = surface(width, height);
  const compositor = new Compositor(target, settings, backdrop);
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
      } catch {
        frame.close();
      }
    }
  };
  void pump().catch(() => undefined);
  return finish(raw, new MediaStream([generator]), () => {
    stopped = true;
    void reader.cancel().catch(() => undefined);
    void writer.close().catch(() => undefined);
  });
}

async function throughCanvas(raw: MediaStream, settings: EffectSettings, backdrop: ImageBitmap | null): Promise<MediaStream> {
  const track = raw.getVideoTracks()[0];
  if (track === undefined) {
    return raw;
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
  const tick = (): void => {
    if (stopped) {
      return;
    }
    if (video.readyState >= 2) {
      compositor.paint(video);
    }
    timer = setTimeout(tick, 1000 / FRAME_RATE);
  };
  tick();
  return finish(raw, canvas.captureStream(FRAME_RATE), () => {
    stopped = true;
    if (timer !== null) {
      clearTimeout(timer);
    }
    video.srcObject = null;
  });
}

export async function applyCameraEffect(raw: MediaStream, settings: EffectSettings): Promise<MediaStream> {
  if (settings.effect === "none") {
    return raw;
  }
  const backdrop = settings.effect === "image" ? await loadBackdrop(settings.image) : null;
  return throughInsertable(raw, settings, backdrop) ?? (await throughCanvas(raw, settings, backdrop));
}

export function storedBackdrop(): string | null {
  try {
    return readBackdrop(localStorage.getItem(BACKDROP_KEY));
  } catch {
    return null;
  }
}

export function saveBackdrop(dataUrl: string | null): boolean {
  try {
    if (dataUrl === null) {
      localStorage.removeItem(BACKDROP_KEY);
      return true;
    }
    if (readBackdrop(dataUrl) === null) {
      return false;
    }
    localStorage.setItem(BACKDROP_KEY, dataUrl);
    return true;
  } catch {
    return false;
  }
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

export function decorate(raw: MediaStream, prefs: Pick<AudioPrefs, "cameraEffect" | "cameraColor">): Promise<MediaStream> {
  return applyCameraEffect(raw, { effect: prefs.cameraEffect, color: prefs.cameraColor, image: storedBackdrop() });
}
