import { writable } from "svelte/store";
import type { Id } from "./api";
import { closeLightbox } from "./lightbox";

export type ChatPlace = { channelId: Id } | { dmId: Id };

export type ChatOverlay =
  | { kind: "reactions"; place: ChatPlace; messageId: Id; emoji: string | null; burst?: boolean; moderate: boolean }
  | { kind: "forward"; place: ChatPlace; messageId: Id }
  | { kind: "link"; url: string; label: string };

export const TRUSTED_HOSTS_KEY = "rcord.trustedHosts";

export const chatOverlay = writable<ChatOverlay | null>(null);

export type ComposerInsert = { key: string; text: string; nonce: number; submit?: boolean };

export const composerInsert = writable<ComposerInsert | null>(null);

export function openChatOverlay(overlay: ChatOverlay): void {
  chatOverlay.set(overlay);
}

export function closeChatLayer(): void {
  chatOverlay.set(null);
  closeLightbox();
}

export function trustedHost(url: string): boolean {
  try {
    const host = new URL(url).host.toLowerCase();
    const listed: unknown = JSON.parse(localStorage.getItem(TRUSTED_HOSTS_KEY) ?? "[]");
    return Array.isArray(listed) && listed.includes(host);
  } catch {
    return false;
  }
}

export function guardMaskedLink(event: MouseEvent, url: string, label: string): void {
  if (trustedHost(url)) {
    return;
  }
  event.preventDefault();
  chatOverlay.set({ kind: "link", url, label });
}
