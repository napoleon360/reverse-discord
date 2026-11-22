import type { Id } from "./api";

export const WHISPER_TARGETS_MAX = 10;

export type Whisper = { targets: Id[]; from: Id[] };

export const NO_WHISPER: Whisper = { targets: [], from: [] };

function ids(value: unknown): Id[] {
  return Array.isArray(value) ? value.filter((entry): entry is Id => typeof entry === "string") : [];
}

export function whisperAfter(current: Whisper, payload: Record<string, unknown>, selfId: Id | null): Whisper {
  const userId = payload.user_id;
  if (typeof userId !== "string" || selfId === null) {
    return current;
  }
  const targets = ids(payload.targets);
  if (userId === selfId) {
    return { ...current, targets };
  }
  const from = current.from.filter((entry) => entry !== userId);
  return { ...current, from: targets.includes(selfId) ? [...from, userId] : from };
}

export function toggledTarget(targets: readonly Id[], userId: Id): Id[] {
  return targets.includes(userId)
    ? targets.filter((entry) => entry !== userId)
    : [...targets, userId].slice(-WHISPER_TARGETS_MAX);
}

export function whisperReaches(targets: readonly Id[], peerId: Id): boolean {
  return targets.length === 0 || targets.includes(peerId);
}
