export type Size = { width: number; height: number };

export type Rotation = 0 | 90 | 180 | 270;

export type CropView = { zoom: number; x: number; y: number; rotation: Rotation };

export type CropRect = { x: number; y: number; w: number; h: number };

export type CropTarget = "avatar" | "banner";

export type CropResult = { file: File; fields: Record<string, string> };

export const ZOOM_MIN = 1;
export const ZOOM_MAX = 3;
export const ZOOM_STEP = 0.1;
export const PAN_STEP = 10;
export const FIELD_DIGITS = 6;
const SCALE = 10 ** FIELD_DIGITS;

export const OUTPUT: Readonly<Record<CropTarget, Size>> = {
  avatar: { width: 512, height: 512 },
  banner: { width: 960, height: 384 },
};

export const ASPECT: Readonly<Record<CropTarget, number>> = { avatar: 1, banner: 2.5 };

export function initialView(): CropView {
  return { zoom: 1, x: 0, y: 0, rotation: 0 };
}

export function rotatedSize(image: Size, rotation: Rotation): Size {
  return rotation === 90 || rotation === 270 ? { width: image.height, height: image.width } : image;
}

export function displayScale(view: CropView, image: Size, frame: Size): number {
  const turned = rotatedSize(image, view.rotation);
  return Math.max(frame.width / turned.width, frame.height / turned.height) * view.zoom;
}

function bounded(value: number, limit: number): number {
  return Math.min(limit, Math.max(-limit, value));
}

export function clampView(view: CropView, image: Size, frame: Size): CropView {
  const zoom = Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, Number.isFinite(view.zoom) ? view.zoom : ZOOM_MIN));
  const settled = { ...view, zoom };
  const scale = displayScale(settled, image, frame);
  const turned = rotatedSize(image, view.rotation);
  const spareX = Math.max(0, (turned.width * scale - frame.width) / 2);
  const spareY = Math.max(0, (turned.height * scale - frame.height) / 2);
  return { ...settled, x: bounded(view.x, spareX), y: bounded(view.y, spareY) };
}

export function zoomBy(view: CropView, delta: number, image: Size, frame: Size): CropView {
  return clampView({ ...view, zoom: Math.round((view.zoom + delta) * 1000) / 1000 }, image, frame);
}

export function panBy(view: CropView, dx: number, dy: number, image: Size, frame: Size): CropView {
  return clampView({ ...view, x: view.x + dx, y: view.y + dy }, image, frame);
}

export function rotateView(view: CropView, image: Size, frame: Size): CropView {
  const rotation = ((view.rotation + 90) % 360) as Rotation;
  return clampView({ ...view, rotation, x: 0, y: 0 }, image, frame);
}

function unit(value: number): number {
  return Math.min(1, Math.max(0, value));
}

export function cropRect(view: CropView, image: Size, frame: Size): CropRect {
  const settled = clampView(view, image, frame);
  const scale = displayScale(settled, image, frame);
  const turned = rotatedSize(image, settled.rotation);
  const width = frame.width / scale;
  const height = frame.height / scale;
  const centerX = turned.width / 2 - settled.x / scale;
  const centerY = turned.height / 2 - settled.y / scale;
  const x = unit((centerX - width / 2) / turned.width);
  const y = unit((centerY - height / 2) / turned.height);
  return { x, y, w: unit(width / turned.width), h: unit(height / turned.height) };
}

function fixed(value: number): string {
  return value.toFixed(FIELD_DIGITS);
}

export function cropFields(rect: CropRect, rotation: Rotation): Record<string, string> {
  const x = Math.min(1 - 1 / SCALE, Math.max(0, Math.round(rect.x * SCALE) / SCALE));
  const y = Math.min(1 - 1 / SCALE, Math.max(0, Math.round(rect.y * SCALE) / SCALE));
  const w = Math.max(1 / SCALE, Math.floor(Math.min(rect.w, 1 - x) * SCALE) / SCALE);
  const h = Math.max(1 / SCALE, Math.floor(Math.min(rect.h, 1 - y) * SCALE) / SCALE);
  return {
    crop_x: fixed(x),
    crop_y: fixed(y),
    crop_w: fixed(Math.min(w, 1 - x)),
    crop_h: fixed(Math.min(h, 1 - y)),
    rotation: String(rotation),
  };
}

export type AnimationKind = "gif" | "webp" | null;

function ascii(bytes: Uint8Array, start: number, length: number): string {
  return String.fromCharCode(...bytes.subarray(start, start + length));
}

export function animationKind(bytes: Uint8Array): AnimationKind {
  if (bytes.length >= 6 && (ascii(bytes, 0, 6) === "GIF87a" || ascii(bytes, 0, 6) === "GIF89a")) {
    return "gif";
  }
  if (
    bytes.length >= 21 &&
    ascii(bytes, 0, 4) === "RIFF" &&
    ascii(bytes, 8, 4) === "WEBP" &&
    ascii(bytes, 12, 4) === "VP8X" &&
    ((bytes[20] ?? 0) & 0x02) !== 0
  ) {
    return "webp";
  }
  return null;
}

export type DrawPlan = {
  canvas: Size;
  scale: number;
  shiftX: number;
  shiftY: number;
  radians: number;
  turned: Size;
};

export function drawPlan(rect: CropRect, image: Size, rotation: Rotation, target: CropTarget): DrawPlan {
  const turned = rotatedSize(image, rotation);
  const canvas = OUTPUT[target];
  const scale = canvas.width / Math.max(1e-9, rect.w * turned.width);
  return {
    canvas,
    scale,
    shiftX: -rect.x * turned.width * scale,
    shiftY: -rect.y * turned.height * scale,
    radians: (rotation * Math.PI) / 180,
    turned,
  };
}

export function frameFor(target: CropTarget, available: number): Size {
  const width = Math.max(120, Math.round(available));
  return { width, height: Math.round(width / ASPECT[target]) };
}
