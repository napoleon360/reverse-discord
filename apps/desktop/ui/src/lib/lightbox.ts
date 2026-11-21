import { writable } from "svelte/store";

export type LightboxItem = {
  key: string;
  src: string;
  fallback: string | null;
  original: string;
  name: string;
  download: boolean;
};

export type LightboxView = { items: LightboxItem[]; index: number };

export const ZOOM_MIN = 1;
export const ZOOM_MAX = 4;
export const ZOOM_STEP = 0.5;

export const lightbox = writable<LightboxView | null>(null);

export function stepIndex(index: number, count: number, delta: number): number {
  return count <= 0 ? 0 : (((index + delta) % count) + count) % count;
}

export function clampZoom(zoom: number): number {
  return Math.min(Math.max(Math.round(zoom * 100) / 100, ZOOM_MIN), ZOOM_MAX);
}

export function openLightbox(items: LightboxItem[], key: string): void {
  if (items.length === 0) {
    return;
  }
  const index = Math.max(
    items.findIndex((item) => item.key === key),
    0,
  );
  lightbox.set({ items, index });
}

export function showLightboxItem(delta: number): void {
  lightbox.update((view) =>
    view === null ? null : { ...view, index: stepIndex(view.index, view.items.length, delta) },
  );
}

export function closeLightbox(): void {
  lightbox.set(null);
}
