import type { CameraEffect } from "./audioPrefs";

export const MASK_WIDTH = 64;
export const MASK_HEIGHT = 36;
export const BACKDROP_KEY = "rcord.cameraBackdrop";
export const BACKDROP_MAX_CHARS = 400_000;
export const MOTION_THRESHOLD = 18;
export const MOTION_DECAY = 0.96;
export const BACKGROUND_RATE = 0.03;

export const EFFECT_LABELS: Readonly<Record<CameraEffect, string>> = {
  none: "Aucun",
  blur: "Flou léger",
  "blur-strong": "Flou fort",
  color: "Couleur unie",
  image: "Image personnelle",
  office: "Bureau",
  studio: "Studio sombre",
  gradient: "Dégradé doux",
  library: "Bibliothèque floutée",
  lounge: "Salon lumineux",
  dawn: "Aube",
};

export const MASK_EASE = 0.55;
export const MASK_LOW = 0.25;
export const MASK_HIGH = 0.75;

export class MaskSmoother {
  private values: Float32Array | null = null;
  private width = 0;
  private height = 0;

  update(next: Float32Array, width: number, height: number): Float32Array {
    if (this.values === null || this.width !== width || this.height !== height || this.values.length !== next.length) {
      this.values = Float32Array.from(next, (value) => smoothstep(MASK_LOW, MASK_HIGH, value));
      this.width = width;
      this.height = height;
      return this.values;
    }
    const values = this.values;
    for (let index = 0; index < next.length; index += 1) {
      const target = smoothstep(MASK_LOW, MASK_HIGH, next[index]);
      values[index] += MASK_EASE * (target - values[index]);
    }
    return values;
  }

  get size(): { width: number; height: number } {
    return { width: this.width, height: this.height };
  }

  reset(): void {
    this.values = null;
  }
}

const BACKDROP_PREFIX = /^data:image\/(jpeg|png|webp);base64,[A-Za-z0-9+/]+=*$/;

function smoothstep(edge0: number, edge1: number, value: number): number {
  const t = Math.min(1, Math.max(0, (value - edge0) / (edge1 - edge0)));
  return t * t * (3 - 2 * t);
}

export function portraitPrior(width: number = MASK_WIDTH, height: number = MASK_HEIGHT): Float32Array {
  const prior = new Float32Array(width * height);
  const centerX = 0.5;
  const centerY = 0.68;
  const radiusX = 0.27;
  const radiusY = 0.62;
  for (let y = 0; y < height; y += 1) {
    for (let x = 0; x < width; x += 1) {
      const dx = ((x + 0.5) / width - centerX) / radiusX;
      const dy = ((y + 0.5) / height - centerY) / radiusY;
      const distance = Math.sqrt(dx * dx + dy * dy);
      prior[y * width + x] = 1 - smoothstep(0.8, 1.15, distance);
    }
  }
  return prior;
}

export function lumaOf(rgba: ArrayLike<number>, out: Float32Array): Float32Array {
  for (let index = 0; index < out.length; index += 1) {
    const base = index * 4;
    out[index] = 0.299 * rgba[base] + 0.587 * rgba[base + 1] + 0.114 * rgba[base + 2];
  }
  return out;
}

export class MotionMask {
  readonly width: number;
  readonly height: number;
  readonly prior: Float32Array;
  readonly mask: Float32Array;
  private background: Float32Array | null = null;
  private readonly memory: Float32Array;

  constructor(width: number = MASK_WIDTH, height: number = MASK_HEIGHT) {
    this.width = width;
    this.height = height;
    this.prior = portraitPrior(width, height);
    this.mask = new Float32Array(width * height);
    this.memory = new Float32Array(width * height);
  }

  update(luma: Float32Array): Float32Array {
    const size = this.width * this.height;
    if (this.background === null) {
      this.background = Float32Array.from(luma);
    }
    const background = this.background;
    for (let index = 0; index < size; index += 1) {
      const moving = Math.abs(luma[index] - background[index]) > MOTION_THRESHOLD;
      this.memory[index] = moving ? 1 : this.memory[index] * MOTION_DECAY;
      const rate = moving ? BACKGROUND_RATE / 6 : BACKGROUND_RATE;
      background[index] += rate * (luma[index] - background[index]);
    }
    for (let y = 0; y < this.height; y += 1) {
      for (let x = 0; x < this.width; x += 1) {
        let near = 0;
        for (let dy = -1; dy <= 1; dy += 1) {
          for (let dx = -1; dx <= 1; dx += 1) {
            const nx = x + dx;
            const ny = y + dy;
            if (nx >= 0 && ny >= 0 && nx < this.width && ny < this.height) {
              near = Math.max(near, this.memory[ny * this.width + nx]);
            }
          }
        }
        const index = y * this.width + x;
        const motion = near * (0.35 + 0.65 * this.prior[index]);
        this.mask[index] = Math.min(1, Math.max(this.prior[index], motion));
      }
    }
    return this.mask;
  }
}

export function maskAlpha(mask: Float32Array, rgba: Uint8ClampedArray): Uint8ClampedArray {
  for (let index = 0; index < mask.length; index += 1) {
    const base = index * 4;
    rgba[base] = 0;
    rgba[base + 1] = 0;
    rgba[base + 2] = 0;
    rgba[base + 3] = Math.round(Math.min(1, Math.max(0, mask[index])) * 255);
  }
  return rgba;
}

export function readBackdrop(stored: string | null): string | null {
  return stored !== null && stored.length <= BACKDROP_MAX_CHARS && BACKDROP_PREFIX.test(stored) ? stored : null;
}

export function coverRect(
  sourceWidth: number,
  sourceHeight: number,
  width: number,
  height: number,
): { x: number; y: number; width: number; height: number } {
  if (sourceWidth <= 0 || sourceHeight <= 0) {
    return { x: 0, y: 0, width, height };
  }
  const scale = Math.max(width / sourceWidth, height / sourceHeight);
  const drawnWidth = sourceWidth * scale;
  const drawnHeight = sourceHeight * scale;
  return { x: (width - drawnWidth) / 2, y: (height - drawnHeight) / 2, width: drawnWidth, height: drawnHeight };
}
