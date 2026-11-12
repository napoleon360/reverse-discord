import { get, writable } from "svelte/store";
import { BULK_DELETE_MAX } from "./api";
import type { Id } from "./api";

export type MessageSelection = { channelId: Id | null; ids: Id[] };

const IDLE: MessageSelection = { channelId: null, ids: [] };

export const selection = writable<MessageSelection>(IDLE);

export function beginSelection(channelId: Id, first: Id | null = null): void {
  selection.set({ channelId, ids: first === null ? [] : [first] });
}

export function endSelection(): void {
  if (get(selection).channelId !== null) {
    selection.set(IDLE);
  }
}

export function toggleSelected(messageId: Id): void {
  selection.update((state) => {
    if (state.channelId === null) {
      return state;
    }
    if (state.ids.includes(messageId)) {
      return { ...state, ids: state.ids.filter((id) => id !== messageId) };
    }
    if (state.ids.length >= BULK_DELETE_MAX) {
      return state;
    }
    return { ...state, ids: [...state.ids, messageId] };
  });
}

export function retainSelected(present: ReadonlySet<Id>): void {
  const state = get(selection);
  if (state.channelId === null || state.ids.every((id) => present.has(id))) {
    return;
  }
  selection.set({ ...state, ids: state.ids.filter((id) => present.has(id)) });
}
