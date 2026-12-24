export type Handover = { turn: number; settledAt: number | null };

export type HeardMedia = { stream: MediaStream; settled: boolean };

export const HANDOVER_MARGIN_MS = 1_500;

export function newHandover(): Handover {
  return { turn: 0, settledAt: null };
}

export function settleHandovers(handovers: readonly Handover[], asked: number, now: number): void {
  for (const handover of handovers) {
    if (handover.settledAt === null && handover.turn > 0 && handover.turn <= asked) {
      handover.settledAt = now;
    }
  }
}

export function handoverSettled(handover: Handover, now: number): boolean {
  return handover.settledAt !== null && now - handover.settledAt >= HANDOVER_MARGIN_MS;
}
