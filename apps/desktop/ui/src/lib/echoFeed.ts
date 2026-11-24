import { writable } from "svelte/store";
import type { EchoMessage } from "./companion";

export const echoFeed = writable<Record<string, EchoMessage[]>>({});

export function echoKey(kind: "channel" | "dm", id: string): string {
  return `${kind}:${id}`;
}

export function clearAllEcho(): void {
  echoFeed.set({});
}
