import {
  COUNTER_MAX,
  importKey,
  openFrame,
  planFrame,
  readTrailer,
  SEAL_ATTEMPTS,
  sealFrame,
} from "./frameCrypto";
import type { FrameCodec, MediaKind } from "./frameCrypto";

export type SenderKey = { leaf: number; user: string; key: Uint8Array };

export type EpochKeys = { id: number; epoch: number; own: number; senders: SenderKey[] };

export type VaultCounts = {
  sealed: number;
  held: number;
  opened: number;
  clear: number;
  unknown: number;
  foreign: number;
  replayed: number;
  broken: number;
};

export type Refusal = "clear" | "unknown" | "foreign" | "replayed" | "broken";

export type Opened = { bytes: Uint8Array<ArrayBuffer> } | { refused: Refusal };

type Seat = { user: string; key: CryptoKey; heard: Map<MediaKind, Heard> };

type Heard = { top: number; recent: Set<number> };

type Epoch = { id: number; epoch: number; own: number; seats: Map<number, Seat> };

export const REPLAY_WINDOW = 2_048;
export const EPOCHS_KEPT = 8;
export const COUNTER_RESERVE = 4_096;

export function emptyCounts(): VaultCounts {
  return { sealed: 0, held: 0, opened: 0, clear: 0, unknown: 0, foreign: 0, replayed: 0, broken: 0 };
}

export class FrameVault {
  readonly counts = emptyCounts();
  private counter: number;
  private wanted: number | null = null;
  private deadline = Number.POSITIVE_INFINITY;
  private epochs: Epoch[] = [];
  private readonly forgotten = new Set<number>();
  private readonly onExhausted: () => void;

  private readonly now: () => number;

  constructor(onExhausted: () => void, now: () => number, counter = 0) {
    this.onExhausted = onExhausted;
    this.now = now;
    this.counter = counter;
  }

  private allowed(id: number | null): boolean {
    return id !== null && this.wanted === id && this.now() < this.deadline;
  }

  async install(keys: EpochKeys): Promise<void> {
    const seats = new Map<number, Seat>();
    await Promise.all(
      keys.senders.map(async ({ leaf, user, key }) => {
        const imported = await importKey(key);
        key.fill(0);
        seats.set(leaf, { user, key: imported, heard: new Map() });
      }),
    );
    if (this.forgotten.has(keys.id) || this.epochs.some((entry) => entry.id === keys.id)) {
      return;
    }
    this.epochs.push({ id: keys.id, epoch: keys.epoch, own: keys.own, seats });
    this.epochs.sort((left, right) => right.id - left.id);
    this.epochs.length = Math.min(this.epochs.length, EPOCHS_KEPT);
  }

  forget(id: number): void {
    this.forgotten.add(id);
    this.epochs = this.epochs.filter((entry) => entry.id !== id);
  }

  grant(id: number | null, lasts: number | null = null): void {
    this.wanted = id;
    this.deadline = lasts === null ? Number.POSITIVE_INFINITY : this.now() + lasts;
  }

  private draw(): number | null {
    if (this.counter > COUNTER_MAX - COUNTER_RESERVE) {
      this.wanted = null;
      this.onExhausted();
      return null;
    }
    const drawn = this.counter;
    this.counter += 1;
    return drawn;
  }

  async seal(kind: MediaKind, codec: FrameCodec, bytes: Uint8Array): Promise<Uint8Array<ArrayBuffer> | null> {
    const granted = this.wanted;
    const entry = this.allowed(granted) ? this.epochs.find((candidate) => candidate.id === granted) : undefined;
    const own = entry?.seats.get(entry.own);
    const plan = entry === undefined || own === undefined ? null : planFrame(codec, bytes);
    if (entry === undefined || own === undefined || plan === null) {
      this.counts.held += 1;
      return null;
    }
    for (let attempt = 0; attempt < SEAL_ATTEMPTS; attempt += 1) {
      const counter = this.draw();
      if (counter === null) {
        break;
      }
      const sealed = await sealFrame({ key: own.key, kind, epoch: entry.epoch, leaf: entry.own, counter, plan });
      if (!this.allowed(granted)) {
        break;
      }
      if (sealed !== null) {
        this.counts.sealed += 1;
        return sealed;
      }
    }
    this.counts.held += 1;
    return null;
  }

  async open(kind: MediaKind, user: string | null, bytes: Uint8Array): Promise<Opened> {
    const opened = await this.attempt(kind, user, bytes);
    if ("refused" in opened) {
      this.counts[opened.refused] += 1;
    } else {
      this.counts.opened += 1;
    }
    return opened;
  }

  private async attempt(kind: MediaKind, user: string | null, bytes: Uint8Array): Promise<Opened> {
    const trailer = readTrailer(bytes);
    if (trailer === null) {
      return { refused: "clear" };
    }
    let refused: Refusal = "unknown";
    for (const entry of this.epochs) {
      const seat = entry.epoch % 16_384 === trailer.epoch ? entry.seats.get(trailer.leaf) : undefined;
      if (seat === undefined || trailer.leaf === entry.own) {
        continue;
      }
      if (seat.user !== user) {
        refused = "foreign";
        continue;
      }
      if (heardBefore(seat.heard.get(kind), trailer.counter)) {
        refused = "replayed";
        continue;
      }
      const plain = await openFrame(seat.key, kind, bytes, trailer);
      if (plain === null) {
        refused = "broken";
        continue;
      }
      return hear(seat.heard, kind, trailer.counter) ? { bytes: plain } : { refused: "replayed" };
    }
    return { refused };
  }
}

function heardBefore(heard: Heard | undefined, counter: number): boolean {
  return heard !== undefined && (counter <= heard.top - REPLAY_WINDOW || heard.recent.has(counter));
}

function hear(heard: Map<MediaKind, Heard>, kind: MediaKind, counter: number): boolean {
  const known = heard.get(kind);
  if (heardBefore(known, counter)) {
    return false;
  }
  const track = known ?? { top: counter, recent: new Set<number>() };
  track.top = Math.max(track.top, counter);
  track.recent.add(counter);
  if (track.recent.size > REPLAY_WINDOW * 2) {
    track.recent = new Set([...track.recent].filter((entry) => entry > track.top - REPLAY_WINDOW));
  }
  heard.set(kind, track);
  return true;
}
