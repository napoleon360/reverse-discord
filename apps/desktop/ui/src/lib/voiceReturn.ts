import { ApiError } from "./api";

export type VoiceNotice = "back" | "ended" | "reduced" | "refused" | "elsewhere" | "tab" | "uncovered";

export const VOICE_RETURN_MS = 20_000;

export const RETURN_HOLD_MS = 35_000;

export const RIGHTS_UNREADABLE = 50005;

export function voiceReturnDelay(share: number): number {
  return VOICE_RETURN_MS * (1 + share / 2);
}

export function returnsLater(failure: unknown): boolean {
  if (failure instanceof ApiError) {
    return failure.code === RIGHTS_UNREADABLE || failure.status >= 500 || failure.status === 429;
  }
  return failure instanceof TypeError;
}
