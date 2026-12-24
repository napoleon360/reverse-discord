import type { VideoChunk } from "./ring";

export const CLIP_MIN_MS = 1_000;
export const PRECISION_MS = 34;

export type Range = { start: number; end: number };

export type CutPlan = {
  origin: number;
  redo: { decode: VideoChunk[]; from: number; to: number } | null;
  copy: VideoChunk[];
};

export function clampRange(range: Range, duration: number, minimum: number = CLIP_MIN_MS): Range {
  const shortest = Math.min(minimum, duration);
  const finite = (value: number, fallback: number): number => (Number.isFinite(value) ? value : fallback);
  const start = Math.min(Math.max(0, finite(range.start, 0)), duration - shortest);
  const end = Math.max(Math.min(duration, finite(range.end, duration)), start + shortest);
  return { start, end };
}

export function moveHandle(range: Range, handle: "start" | "end", to: number, duration: number): Range {
  const shortest = Math.min(CLIP_MIN_MS, duration);
  return handle === "start"
    ? clampRange({ start: Math.min(to, range.end - shortest), end: range.end }, duration)
    : clampRange({ start: range.start, end: Math.max(to, range.start + shortest) }, duration);
}

export function planCut(chunks: readonly VideoChunk[], range: Range, canRedo: boolean): CutPlan | null {
  const inside = (chunk: VideoChunk): boolean => chunk.at >= range.start && chunk.at < range.end;
  const key = chunks.findIndex((chunk) => chunk.key && inside(chunk));
  const copy = key === -1 ? [] : chunks.slice(key).filter(inside);
  const firstAt = copy[0]?.at ?? range.end;
  if (firstAt - range.start <= PRECISION_MS && copy.length > 0) {
    return { origin: firstAt, redo: null, copy };
  }
  if (!canRedo) {
    return copy.length === 0 ? null : { origin: firstAt, redo: null, copy };
  }
  let before = -1;
  for (let index = 0; index < chunks.length && (chunks[index]?.at ?? Infinity) <= range.start; index += 1) {
    if (chunks[index]?.key === true) {
      before = index;
    }
  }
  if (before === -1) {
    return copy.length === 0 ? null : { origin: firstAt, redo: null, copy };
  }
  const decode = chunks.slice(before).filter((chunk) => chunk.at < firstAt);
  return { origin: range.start, redo: { decode, from: range.start, to: firstAt }, copy };
}

export function nearestKey(chunks: readonly VideoChunk[], at: number): number | null {
  let best: number | null = null;
  for (const chunk of chunks) {
    if (chunk.key && (best === null || Math.abs(chunk.at - at) < Math.abs(best - at))) {
      best = chunk.at;
    }
  }
  return best;
}

export function thumbnailTimes(duration: number, count: number): number[] {
  return Array.from({ length: Math.max(0, count) }, (_, index) => ((index + 0.5) * duration) / count);
}

export function clock(ms: number): string {
  const tenths = Math.max(0, Math.round(ms / 100));
  const minutes = Math.floor(tenths / 600);
  const seconds = Math.floor((tenths % 600) / 10);
  return `${minutes}:${String(seconds).padStart(2, "0")},${tenths % 10}`;
}
