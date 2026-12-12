import { writable } from "svelte/store";
import type { Attachment, Id } from "./api";

export type ScheduledStatus = "pending" | "sending" | "sent" | "failed" | "canceled";

export type ScheduledMessage = {
  id: Id;
  guild_id?: Id;
  channel_id?: Id;
  dm_id?: Id;
  content: string;
  attachments?: Attachment[];
  reply_to?: Id;
  mention_replied_user?: boolean;
  silent?: boolean;
  send_at: number;
  status: ScheduledStatus;
  failure?: string;
  message_id?: Id;
  created_at: number;
  updated_at: number;
};

export type ScheduledFocus = { placeId: Id | null };

export type ScheduledLoad = "idle" | "loading" | "ready" | "error";

export const scheduledMessages = writable<ScheduledMessage[]>([]);
export const scheduledLoad = writable<ScheduledLoad>("idle");
export const scheduledPanel = writable<ScheduledFocus | null>(null);

export function waiting(entry: ScheduledMessage): boolean {
  return entry.status === "pending" || entry.status === "sending";
}

export function waitingIn(list: readonly ScheduledMessage[], placeId: Id | null): number {
  return placeId === null
    ? 0
    : list.filter((entry) => waiting(entry) && (entry.channel_id === placeId || entry.dm_id === placeId)).length;
}

export function ordered(list: readonly ScheduledMessage[]): ScheduledMessage[] {
  return [...list].sort((left, right) => {
    const waitingLeft = waiting(left);
    if (waitingLeft !== waiting(right)) {
      return waitingLeft ? -1 : 1;
    }
    if (waitingLeft) {
      return left.send_at - right.send_at || left.id.localeCompare(right.id);
    }
    return right.updated_at - left.updated_at || right.id.localeCompare(left.id);
  });
}
