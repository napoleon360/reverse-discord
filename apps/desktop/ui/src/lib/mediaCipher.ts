import type { MediaKind } from "./frameCrypto";
import { emptyCounts } from "./frameVault";
import type { VaultCounts } from "./frameVault";
import { FAILURE_MS, MediaGate } from "./mediaGate";
import type { GateReason } from "./mediaGate";
import type { CipherLine, CipherNews, CipherOrder } from "./voiceCryptoWorker";
import type { MlsSenders } from "./voiceMlsDriver";

export type SealState = {
  sending: boolean;
  reason: GateReason | null;
  failed: boolean;
  agreed: boolean;
  outside: string[];
  counts: VaultCounts;
};

export type CipherHost = {
  post(order: CipherOrder, transfer?: Transferable[]): void;
  attach(target: RTCRtpSender | RTCRtpReceiver, line: CipherLine): void;
  close(): void;
  now(): number;
  later(run: () => void, ms: number): ReturnType<typeof setTimeout>;
  cancel(handle: ReturnType<typeof setTimeout>): void;
};

type Line = { line: number; told: string };

export const IDLE_SEAL: SealState = {
  sending: false,
  reason: "agreement",
  failed: false,
  agreed: false,
  outside: [],
  counts: emptyCounts(),
};

export class MediaCipher {
  private readonly host: CipherHost;
  private readonly selfId: string;
  private readonly onChange: (state: SealState) => void;
  private readonly gate = new MediaGate();
  private readonly lines = new WeakMap<RTCRtpSender | RTCRtpReceiver, Line>();
  private roster: readonly string[] = [];
  private members: readonly string[] = [];
  private nextLine = 1;
  private nextEpoch = 1;
  private granted: { id: number | null; until: number | null } = { id: null, until: null };
  private heldSince: number | null = null;
  private timer: ReturnType<typeof setTimeout> | null = null;
  private current: SealState = IDLE_SEAL;
  private closed = false;
  onHold: (() => void) | null = null;

  constructor(host: CipherHost, selfId: string, onChange: (state: SealState) => void) {
    this.host = host;
    this.selfId = selfId;
    this.onChange = onChange;
  }

  get state(): SealState {
    return this.current;
  }

  get withheld(): boolean {
    return !this.current.sending && this.current.reason !== "alone";
  }

  protect(target: RTCRtpSender | RTCRtpReceiver, side: "send" | "receive", kind: MediaKind, user: string | null): void {
    const line = this.cover(target, side);
    const told = `${kind}:${user ?? ""}`;
    if (line.told !== told) {
      line.told = told;
      this.host.post({ type: "assign", line: line.line, kind, user });
    }
  }

  guard(connection: RTCPeerConnection): void {
    for (const { sender, receiver } of connection.getTransceivers()) {
      this.cover(sender, "send");
      this.cover(receiver, "receive");
    }
  }

  private cover(target: RTCRtpSender | RTCRtpReceiver, side: "send" | "receive"): Line {
    const known = this.lines.get(target);
    if (known !== undefined) {
      return known;
    }
    const line = { line: this.nextLine, told: "" };
    this.nextLine += 1;
    this.host.attach(target, { line: line.line, side });
    this.lines.set(target, line);
    return line;
  }

  agreed(senders: MlsSenders): void {
    if (this.closed) {
      return;
    }
    const bytes = senders.take_keys();
    const users = senders.users;
    const width = users.length === 0 ? 0 : bytes.length / users.length;
    const listed = [...senders.leaves].map((leaf, index) => ({
      leaf,
      user: users[index],
      key: bytes.slice(index * width, (index + 1) * width),
    }));
    bytes.fill(0);
    const id = this.nextEpoch;
    this.nextEpoch += 1;
    this.host.post(
      { type: "install", keys: { id, epoch: Number(senders.epoch), own: senders.own, senders: listed } },
      listed.map((entry) => entry.key.buffer),
    );
    this.members = users;
    this.gate.agree(id, users, this.host.now());
    this.refresh();
  }

  lost(): void {
    this.members = [];
    this.gate.lose(this.host.now());
    this.refresh();
  }

  follow(roster: readonly string[], online: boolean): void {
    this.roster = roster;
    this.gate.connected(online, this.host.now());
    this.refresh();
  }

  heard(news: CipherNews): void {
    if (news.type === "counts") {
      this.publish({ ...this.current, counts: news.counts });
    }
  }

  close(): void {
    if (this.closed) {
      return;
    }
    this.closed = true;
    if (this.timer !== null) {
      this.host.cancel(this.timer);
      this.timer = null;
    }
    this.host.post({ type: "grant", id: null, lasts: null });
    this.host.close();
  }

  private refresh(): void {
    if (this.closed) {
      return;
    }
    const now = this.host.now();
    const { send, reason, until, expired, next } = this.gate.decide(this.roster, now);
    if (send !== this.granted.id || until !== this.granted.until) {
      this.granted = { id: send, until };
      this.host.post({ type: "grant", id: send, lasts: until === null ? null : until - now });
    }
    for (const id of expired) {
      this.host.post({ type: "forget", id });
    }
    const accompanied = this.roster.some((userId) => userId !== this.selfId);
    if (send !== null || !accompanied) {
      this.heldSince = null;
    } else {
      this.heldSince ??= now;
    }
    const overdue = this.heldSince === null ? null : this.heldSince + FAILURE_MS - now;
    this.schedule(overdue === null || overdue <= 0 ? next : Math.min(overdue, next ?? overdue));
    this.publish({
      sending: send !== null,
      reason: accompanied ? reason : "alone",
      failed: overdue !== null && overdue <= 0,
      agreed: this.members.length > 0,
      outside: this.roster.filter((userId) => userId !== this.selfId && !this.members.includes(userId)),
      counts: this.current.counts,
    });
  }

  private schedule(wait: number | null): void {
    if (this.timer !== null) {
      this.host.cancel(this.timer);
      this.timer = null;
    }
    if (wait !== null) {
      this.timer = this.host.later(() => {
        this.timer = null;
        this.refresh();
      }, wait);
    }
  }

  private publish(state: SealState): void {
    if (!this.closed) {
      const flowing = !this.withheld;
      this.current = state;
      this.onChange(state);
      if (flowing && this.withheld) {
        this.onHold?.();
      }
    }
  }
}
