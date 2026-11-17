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
