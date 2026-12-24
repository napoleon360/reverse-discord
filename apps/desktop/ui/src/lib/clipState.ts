import { writable } from "svelte/store";
import type { Id } from "./api";

export type ClipPhase = "idle" | "waiting" | "recording" | "unsupported";

export type ClipStatus = {
  phase: ClipPhase;
  owner: Id | null;
  own: boolean;
  seconds: number;
  since: number;
  voices: Id[];
  sound: boolean;
  soundLeftOut: boolean;
  pause: "others" | null;
};

export type ClipCard = {
  id: number;
  takenAt: number;
  owner: Id;
  own: boolean;
  duration: number;
  moment: "voices" | "laughter" | "burst" | null;
  voices: Id[];
  sound: boolean;
};

export const clipStatus = writable<ClipStatus | null>(null);

export const clipCards = writable<ClipCard[]>([]);

export const clipEditor = writable<number | null>(null);

export const previewedStream = writable<Id | null>(null);
