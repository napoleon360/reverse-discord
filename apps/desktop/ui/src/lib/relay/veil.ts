import type { Id } from "../api";
import type { MediaKind } from "../frameCrypto";
import type { Opened } from "../frameVault";
import { KIND_AUDIO, KIND_SCREEN_AUDIO, sourceOf } from "./protocol";
import type { RelayFrame } from "./protocol";

export type RelayOutlet = {
  readonly backlog: number;
  readonly open: boolean;
  sendMedia(kind: number, keyframe: boolean, timestampUs: number, payload: Uint8Array, lost?: () => void): boolean;
};

export type RelayCipher = {
  readonly state: { readonly sending: boolean };
  seal(kind: MediaKind, payload: Uint8Array): Promise<Uint8Array | null>;
  open(kind: MediaKind, user: string, payload: Uint8Array): Promise<Opened>;
};

type Lane = { tail: Promise<void>; waiting: number; broken: boolean };

export const LANE_MAX = 64;

function mediaOf(kind: number): MediaKind | null {
  if (kind === KIND_AUDIO) {
    return "voice";
  }
  return kind === KIND_SCREEN_AUDIO ? "screen-audio" : sourceOf(kind);
}

export class RelayVeil implements RelayOutlet {
  private readonly link: RelayOutlet;
  private readonly sending = new Map<number, Lane>();
  private readonly receiving = new Map<string, Lane>();
  private cipher: RelayCipher | null = null;
  private pending = 0;
  private closed = false;

  constructor(link: RelayOutlet) {
    this.link = link;
  }

  get backlog(): number {
    return this.link.backlog + this.pending;
  }

  get open(): boolean {
    return !this.closed && this.cipher?.state.sending === true;
  }

  cover(cipher: RelayCipher): void {
    this.cipher = cipher;
  }

  close(): void {
    this.closed = true;
    this.cipher = null;
    this.sending.clear();
    this.receiving.clear();
  }

  sendMedia(kind: number, keyframe: boolean, timestampUs: number, payload: Uint8Array, lost?: () => void): boolean {
    const media = mediaOf(kind);
    const cipher = this.cipher;
    const lane = laneOf(this.sending, kind);
    if (media === null || cipher === null || !this.open || lane.waiting >= LANE_MAX) {
      lane.broken = true;
      return false;
    }
    const size = payload.byteLength;
    const video = sourceOf(kind) !== null;
    const sealing = cipher.seal(media, payload).catch(() => null);
    this.pending += size;
    lane.waiting += 1;
    lane.tail = lane.tail.then(async () => {
      const sealed = await sealing;
      this.pending -= size;
      lane.waiting -= 1;
      const follows = !video || keyframe || !lane.broken;
      const sent =
        sealed !== null && follows && !this.closed && this.link.sendMedia(kind, keyframe, timestampUs, sealed);
      lane.broken = !sent;
      if (!sent && !this.closed) {
        lost?.();
      }
    }).catch(() => undefined);
    return true;
  }

  receive(frame: RelayFrame, deliver: (frame: RelayFrame) => void, missed: (sender: Id, kind: number) => void): void {
    const media = mediaOf(frame.kind);
    const cipher = this.cipher;
    if (media === null || cipher === null) {
      return;
    }
    const lane = laneOf(this.receiving, `${frame.sender}:${frame.kind}`);
    if (lane.waiting >= LANE_MAX) {
      missed(frame.sender, frame.kind);
      return;
    }
    const opening = cipher.open(media, frame.sender, frame.payload).catch((): Opened => ({ refused: "broken" }));
    lane.waiting += 1;
    lane.tail = lane.tail.then(async () => {
      const opened = await opening;
      lane.waiting -= 1;
      if (this.closed) {
        return;
      }
      if ("bytes" in opened) {
        const keyframe = sourceOf(frame.kind) !== null && (opened.bytes[0] & 1) === 0;
        deliver({ ...frame, keyframe, payload: opened.bytes });
      } else if (opened.refused !== "replayed" && opened.refused !== "foreign") {
        missed(frame.sender, frame.kind);
      }
    }).catch(() => undefined);
  }

  retain(present: ReadonlySet<Id>): void {
    for (const key of this.receiving.keys()) {
      if (!present.has(key.slice(0, key.indexOf(":")))) {
        this.receiving.delete(key);
      }
    }
  }
}

function laneOf<K>(lanes: Map<K, Lane>, key: K): Lane {
  const known = lanes.get(key);
  if (known !== undefined) {
    return known;
  }
  const lane = { tail: Promise.resolve(), waiting: 0, broken: false };
  lanes.set(key, lane);
  return lane;
}
