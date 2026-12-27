import type { Id } from "./api";
import { newOutboxKey } from "./outbox";

export const VOICE_TABS = "rcord.voice";

type Claim = { user: Id; at: number; tab: string };

const tab = newOutboxKey();
let channel: BroadcastChannel | null = null;
let own: Claim | null = null;

function readClaim(value: unknown): Claim | null {
  const claim = value as Partial<Claim> | null;
  return typeof claim?.user === "string" && typeof claim.at === "number" && typeof claim.tab === "string" ? (claim as Claim) : null;
}

export function outranked(mine: Claim | null, other: Claim | null): boolean {
  if (mine === null || other === null || mine.user !== other.user || mine.tab === other.tab) {
    return false;
  }
  return other.at === mine.at ? other.tab > mine.tab : other.at > mine.at;
}

export function claimVoice(user: Id, onTaken: () => void): void {
  if (typeof BroadcastChannel !== "function") {
    return;
  }
  own = { user, at: Date.now(), tab };
  channel ??= new BroadcastChannel(VOICE_TABS);
  channel.onmessage = (event: MessageEvent<unknown>) => {
    if (outranked(own, readClaim(event.data))) {
      releaseVoice();
      onTaken();
    }
  };
  channel.postMessage(own);
}

export function releaseVoice(): void {
  own = null;
  channel?.close();
  channel = null;
}
