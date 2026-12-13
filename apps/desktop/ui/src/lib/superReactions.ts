import { writable } from "svelte/store";
import type { Id, ReactionCountDetails, ReactionSummary, ReactionUsers } from "./api";

export type ReactionChip = { emoji: string; burst: boolean; count: number; mine: boolean };

export type SuperPulse = { emoji: string; stamp: number };

export const SUPER_LIMIT_CODE = 40140;

export const SUPER_UNAVAILABLE_CODE = 40141;

const PULSE_KEEP_MS = 900;

let pulseSerial = 0;

export const superPulses = writable<Readonly<Record<string, SuperPulse>>>({});

export function kindsOf(summary: ReactionSummary): ReactionCountDetails {
  const details = summary.count_details;
  return details === undefined ? { normal: summary.count, burst: 0 } : { normal: details.normal, burst: details.burst };
}

export function reactionChips(list: readonly ReactionSummary[]): ReactionChip[] {
  return list.flatMap((summary) => {
    const kinds = kindsOf(summary);
    const chips: ReactionChip[] = [];
    if (kinds.burst > 0) {
      chips.push({ emoji: summary.emoji, burst: true, count: kinds.burst, mine: summary.me_burst === true });
    }
    if (kinds.normal > 0) {
      chips.push({ emoji: summary.emoji, burst: false, count: kinds.normal, mine: summary.me });
    }
    return chips;
  });
}

export function chipKey(emoji: string, burst: boolean): string {
  return `${burst ? "super" : "normal"}:${emoji}`;
}

export function holdsReaction(list: readonly ReactionSummary[] | undefined, emoji: string, burst: boolean): boolean {
  const found = (list ?? []).find((entry) => entry.emoji === emoji);
  return found !== undefined && (burst ? found.me_burst === true : found.me);
}

export function withReactionKind(
  list: readonly ReactionSummary[] | undefined,
  emoji: string,
  burst: boolean,
  added: boolean,
  mine: boolean,
): ReactionSummary[] {
  const current = list ?? [];
  const existing = current.find((entry) => entry.emoji === emoji);
  const held = holdsReaction(current, emoji, burst);
  if ((added && mine && held) || (!added && (existing === undefined || (mine && !held)))) {
    return [...current];
  }
  const base: ReactionSummary = existing ?? { emoji, count: 0, me: false, me_burst: false, count_details: { normal: 0, burst: 0 } };
  const kinds = kindsOf(base);
  const step = added ? 1 : -1;
  const next = { normal: kinds.normal + (burst ? 0 : step), burst: kinds.burst + (burst ? step : 0) };
  if (next.normal < 0 || next.burst < 0) {
    return [...current];
  }
  const updated: ReactionSummary = {
    ...base,
    count: next.normal + next.burst,
    count_details: next,
    me: !burst && mine ? added : base.me,
    me_burst: burst && mine ? added : base.me_burst === true,
  };
  if (existing === undefined) {
    return [...current, updated];
  }
  return current.map((entry) => (entry.emoji === emoji ? updated : entry)).filter((entry) => entry.count > 0);
}

export function withoutReactor(listed: readonly ReactionUsers[], emoji: string, burst: boolean, userId: Id): ReactionUsers[] {
  return listed.flatMap((entry) => {
    if (entry.emoji !== emoji || (entry.burst === true) !== burst || !entry.users.some((user) => user.id === userId)) {
      return [entry];
    }
    const count = Math.max(entry.count - 1, 0);
    return count === 0 ? [] : [{ ...entry, count, users: entry.users.filter((user) => user.id !== userId) }];
  });
}

export function pulseSuperReaction(messageId: string, emoji: string): void {
  pulseSerial += 1;
  const stamp = pulseSerial;
  superPulses.update((current) => ({ ...current, [messageId]: { emoji, stamp } }));
  setTimeout(() => {
    superPulses.update((current) => {
      if (current[messageId]?.stamp !== stamp) {
        return current;
      }
      const rest = { ...current };
      delete rest[messageId];
      return rest;
    });
  }, PULSE_KEEP_MS);
}
