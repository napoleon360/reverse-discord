export const STREAM_HOLD_MS = 10_000;

export type StreamPresence = {
  present: boolean;
  sameChannel: boolean;
  broadcasting: boolean;
};

export type HoldDecision = "keep" | "hold" | "drop" | "resume";

export function holdDecision(
  presence: StreamPresence,
  heldSince: number | null,
  now: number,
  holdMs: number = STREAM_HOLD_MS,
): HoldDecision {
  const departed = !presence.present || !presence.sameChannel;
  if (heldSince !== null) {
    if (now - heldSince >= holdMs) {
      return "drop";
    }
    return !departed && presence.broadcasting ? "resume" : "hold";
  }
  if (departed) {
    return "hold";
  }
  return presence.broadcasting ? "keep" : "drop";
}
