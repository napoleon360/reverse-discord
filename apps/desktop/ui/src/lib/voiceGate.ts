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

export const LOUD_LEVEL = 0.02;
export const ROOM_FLOOR_MIN = 0.0008;
export const ROOM_RISE_RATIO = 1.006;
export const SPEECH_WINDOWS = 3;
export const SPEECH_HOLD_MS = 300;
const WINDOWS_PER_POLL = 4;

export type DetectorState = { open: boolean; until: number; floor: number | null; streak: number };

export const IDLE_DETECTOR: DetectorState = { open: false, until: 0, floor: null, streak: 0 };

export function trackRoom(floor: number | null, level: number): number | null {
  if (level === 0) {
    return floor;
  }
  return floor === null || level < floor
    ? trackFloor(floor, level)
    : Math.min(level, Math.max(floor, ROOM_FLOOR_MIN) * ROOM_RISE_RATIO);
}

export function stepDetector(state: DetectorState, level: number, ceiling: number, now: number): DetectorState {
  if (!Number.isFinite(level)) {
    return { ...state, open: state.open && now < state.until, streak: 0 };
  }
  const floor = trackRoom(state.floor, level);
  const threshold = Math.min(autoThreshold(floor), ceiling);
  const streak = level >= threshold ? state.streak + 1 : 0;
  const speech = streak >= SPEECH_WINDOWS;
  const heard = speech || (streak > 0 && level >= LOUD_LEVEL);
  const until = heard ? Math.max(state.until, now + (speech ? SPEECH_HOLD_MS : GATE_HOLD_MS)) : state.until;
  return { open: heard || (state.open && now < until), until, floor, streak };
}

export function stepSlowDetector(state: DetectorState, level: number, ceiling: number, now: number): DetectorState {
  let floor = state.floor;
  for (let window = 1; window < WINDOWS_PER_POLL; window += 1) {
    floor = Number.isFinite(level) ? trackRoom(floor, level) : floor;
  }
  return stepDetector({ ...state, floor }, level, ceiling, now);
}

export function restDetector(state: DetectorState): DetectorState {
  return { ...IDLE_DETECTOR, floor: state.floor };
}

export function detectorSensitivity(state: DetectorState, ceiling: number): number {
  const threshold = Math.min(autoThreshold(state.floor), ceiling);
  return state.open ? threshold : Math.max(threshold, LOUD_LEVEL);
}
