import { writable } from "svelte/store";
import type { Id } from "./api";

export type ThreadView = { channelId: Id; threadId: Id | null; starterId: Id | null };

export type EventsView = { guildId: Id; create: boolean };

type Listener = (event: string, payload: Record<string, unknown>) => void;

const listeners = new Set<Listener>();

export const threadPanel = writable<ThreadView | null>(null);

export const eventsModal = writable<EventsView | null>(null);

export const groupModal = writable<Id | null>(null);

export type ScreenPickerMode = "native" | "web";

export const screenPicker = writable<ScreenPickerMode | null>(null);

export const eventCounts = writable<Record<Id, number>>({});

export function onDispatch(listener: Listener): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

export function relayDispatch(event: string, payload: Record<string, unknown>): void {
  for (const listener of listeners) {
    listener(event, payload);
  }
}

export function closePanels(): void {
  threadPanel.set(null);
  eventsModal.set(null);
  groupModal.set(null);
}
