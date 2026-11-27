import { writable } from "svelte/store";
import type { EchoMessage } from "./companion";

export type EchoTimer = { id: string; label: string; endsAt: number; key: string };

export const echoFeed = writable<Record<string, EchoMessage[]>>({});

export const echoTimers = writable<EchoTimer[]>([]);

export function echoKey(kind: "channel" | "dm", id: string): string {
  return `${kind}:${id}`;
}

export function clearAllEcho(): void {
  echoFeed.set({});
  echoTimers.set([]);
}
