import * as api from "./api";
import type { Id } from "./api";
import { onDispatch } from "./panels";

export type Agreements = { channelId: Id; voices: ReadonlySet<Id>; shares: ReadonlySet<Id> };

const EVENT = "VOICE_AGREEMENTS";
const ANSWER_MS = 3_000;

let asked = 0;

function people(value: unknown): Set<Id> {
  return new Set(Array.isArray(value) ? value.filter((entry): entry is Id => typeof entry === "string") : []);
}

function readAgreements(payload: Record<string, unknown>): Agreements | null {
  const channelId = payload.channel_id;
  return typeof channelId === "string"
    ? { channelId, voices: people(payload.voice_replay), shares: people(payload.stream_clips) }
    : null;
}

export function askAgreements(): Promise<Agreements | null> {
  asked += 1;
  const nonce = `${Date.now().toString(36)}-${Math.random().toString(36).slice(2)}-${asked}`;
  return new Promise((resolve) => {
    const settle = (answer: Agreements | null): void => {
      clearTimeout(timer);
      unwatch();
      resolve(answer);
    };
    const unwatch = onDispatch((event, payload) => {
      if (event === EVENT && payload.nonce === nonce) {
        settle(readAgreements(payload));
      }
    });
    const timer = setTimeout(() => settle(null), ANSWER_MS);
    api.askVoiceAgreements(nonce).catch(() => settle(null));
  });
}
