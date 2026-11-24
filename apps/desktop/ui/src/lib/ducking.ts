import type { Id } from "./api";

export const DUCK_LEVEL = 0.25;
export const DUCK_RAMP_MS = 250;
export const DUCK_STEP_MS = 25;

export type DuckPresence = {
  channelId: Id;
  priority?: boolean;
  muted: boolean;
  serverMuted: boolean;
};

export function duckTargets(
  states: Readonly<Record<Id, DuckPresence>>,
  speaking: Readonly<Record<Id, boolean>>,
  self: Id | null,
  channelId: Id,
): Map<Id, number> {
  const talking = (id: Id): boolean => {
    const state = states[id];
    return (
      state !== undefined &&
      state.channelId === channelId &&
      state.priority === true &&
      !state.muted &&
      !state.serverMuted &&
      speaking[id] === true
    );
  };
  const leaders = Object.keys(states).filter((id) => id !== self && talking(id));
  const ducked = new Map<Id, number>();
  if (leaders.length === 0) {
    return ducked;
  }
  for (const [id, state] of Object.entries(states)) {
    if (id !== self && state.channelId === channelId && !talking(id)) {
      ducked.set(id, DUCK_LEVEL);
    }
  }
  return ducked;
}

export function stepToward(current: number, target: number, elapsedMs: number): number {
  const delta = ((1 - DUCK_LEVEL) * elapsedMs) / DUCK_RAMP_MS;
  if (Math.abs(target - current) <= delta) {
    return target;
  }
  return current < target ? current + delta : current - delta;
}
