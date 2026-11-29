import { writable } from "svelte/store";
import type { EchoMessage } from "./companion";
import type { CustomStatus } from "./richPresence";

export type EchoTimer = {
  id: string;
  label: string;
  key: string;
  endsAt: number;
  pausedLeft: number | null;
  totalMs: number;
  kind: "timer" | "pomodoro";
  phase: "focus" | "break" | "long" | null;
  round: number;
  rounds: number;
  focusMs: number;
  breakMs: number;
  longMs: number;
  previousStatus: CustomStatus | null;
};

export const echoFeed = writable<Record<string, EchoMessage[]>>({});

export const echoTimers = writable<EchoTimer[]>([]);

let epoch = 0;

export function echoEpoch(): number {
  return epoch;
}

export function echoKey(kind: "channel" | "dm", id: string): string {
  return `${kind}:${id}`;
}

export function timersStorageKey(userId: string): string {
  return `rcord.echo.timers:${userId}`;
}

export function storedTimersFor(userId: string): boolean {
  try {
    return (localStorage.getItem(timersStorageKey(userId)) ?? "").includes('"id"');
  } catch {
    return false;
  }
}

export function clearAllEcho(): void {
  epoch += 1;
  echoFeed.set({});
  echoTimers.set([]);
}
