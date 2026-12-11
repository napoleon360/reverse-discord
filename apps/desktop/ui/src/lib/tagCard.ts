import { writable } from "svelte/store";
import type { WornTag } from "./cosmeticIds";

export type TagAnchor = { left: number; top: number; right: number; bottom: number };

export type TagCardTarget = { tag: WornTag; anchor: TagAnchor };

export const tagCard = writable<TagCardTarget | null>(null);

let origin: HTMLElement | null = null;

export function openTagCard(tag: WornTag, element: HTMLElement): void {
  origin = element;
  const box = element.getBoundingClientRect();
  tagCard.set({ tag, anchor: { left: box.left, top: box.top, right: box.right, bottom: box.bottom } });
}

export function closeTagCard(): void {
  tagCard.set(null);
  const back = origin;
  origin = null;
  if (back !== null && back.isConnected) {
    back.focus();
  }
}
