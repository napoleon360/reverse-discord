export const GATE_HOLD_MS = 180;
export const GATE_STALE_MS = 1_000;

export type GateState = { open: boolean; loudAt: number | null };

export type TransmitInputs = {
  transmitting: boolean;
  activation: boolean;
  gateOpen: boolean;
  fresh: boolean;
  playing: boolean;
};

export const CLOSED_GATE: GateState = { open: false, loudAt: null };

export function stepGate(
  state: GateState,
  level: number,
  threshold: number,
  now: number,
  holdMs: number = GATE_HOLD_MS,
): GateState {
  if (Number.isFinite(level) && level >= threshold) {
    return { open: true, loudAt: now };
  }
  if (!state.open) {
    return state;
  }
  if (state.loudAt !== null && now - state.loudAt < holdMs) {
    return state;
  }
  return { open: false, loudAt: state.loudAt };
}

export function isFresh(lastLevelAt: number | null, now: number, staleMs: number = GATE_STALE_MS): boolean {
  return lastLevelAt !== null && now - lastLevelAt <= staleMs;
}

export function transmits(inputs: TransmitInputs): boolean {
  if (!inputs.transmitting) {
    return false;
  }
  if (!inputs.activation || inputs.playing) {
    return true;
  }
  return !inputs.fresh || inputs.gateOpen;
}

export const AUTO_THRESHOLD_MIN = 0.006;
export const AUTO_THRESHOLD_MAX = 0.05;
export const AUTO_FLOOR_RATIO = 2.5;
export const AUTO_FLOOR_MARGIN = 0.004;
export const FLOOR_FALL_RATE = 0.25;
export const FLOOR_RISE_RATE = 0.004;

export function trackFloor(floor: number | null, level: number): number | null {
  if (!Number.isFinite(level) || level < 0) {
    return floor;
  }
  if (floor === null) {
    return level;
  }
  const rate = level < floor ? FLOOR_FALL_RATE : FLOOR_RISE_RATE;
  return floor + (level - floor) * rate;
}

export function autoThreshold(floor: number | null): number {
  if (floor === null) {
    return AUTO_THRESHOLD_MIN;
  }
  const wanted = floor * AUTO_FLOOR_RATIO + AUTO_FLOOR_MARGIN;
  return Math.min(Math.max(wanted, AUTO_THRESHOLD_MIN), AUTO_THRESHOLD_MAX);
}
