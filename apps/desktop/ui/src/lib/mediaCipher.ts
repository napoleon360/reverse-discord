import type { MediaKind } from "./frameCrypto";
import { emptyCounts } from "./frameVault";
import type { Opened, VaultCounts } from "./frameVault";
import { FAILURE_MS, MediaGate } from "./mediaGate";
import type { GateReason } from "./mediaGate";
import type { CipherLine, CipherNews, CipherOrder } from "./voiceCryptoWorker";
import type { MlsSenders } from "./voiceMlsDriver";

export type SealHolder = { leaf: number; user: string; key: Uint8Array; own: boolean };

export type SealProof = { authenticator: Uint8Array; holders: readonly SealHolder[] };

export type SealState = {
  sending: boolean;
  reason: GateReason | null;
  failed: boolean;
  agreed: boolean;
  outside: string[];
  holders: readonly SealHolder[];
  strangers: string[];
  doubled: string[];
  proof: SealProof | null;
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
  holders: [],
  strangers: [],
  doubled: [],
  proof: null,
  counts: emptyCounts(),
};

export class MediaCipher {
  private readonly host: CipherHost;
  private readonly selfId: string;
  private readonly onChange: (state: SealState) => void;
  private readonly gate = new MediaGate();
  private readonly lines = new WeakMap<RTCRtpSender | RTCRtpReceiver, Line>();
  private roster: readonly string[] = [];
  private latest: { id: number; proof: SealProof } | null = null;
  private nextLine = 1;
  private nextEpoch = 1;
  private granted: { id: number | null; until: number | null } = { id: null, until: null };
  private heldSince: number | null = null;
  private timer: ReturnType<typeof setTimeout> | null = null;
  private current: SealState = IDLE_SEAL;
  private closed = false;
  private nextTicket = 1;
  private readonly sealing = new Map<number, (sealed: Uint8Array | null) => void>();
  private readonly opening = new Map<number, (opened: Opened) => void>();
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

  seal(kind: MediaKind, payload: Uint8Array): Promise<Uint8Array | null> {
    if (this.closed) {
      return Promise.resolve(null);
    }
    const ticket = this.nextTicket;
    this.nextTicket += 1;
    return new Promise((resolve) => {
      this.sealing.set(ticket, resolve);
      this.host.post({ type: "seal", ticket, kind, bytes: payload }, [payload.buffer]);
    });
  }

  open(kind: MediaKind, user: string, payload: Uint8Array): Promise<Opened> {
    if (this.closed) {
      return Promise.resolve({ refused: "unknown" });
    }
    const ticket = this.nextTicket;
    this.nextTicket += 1;
    return new Promise((resolve) => {
      this.opening.set(ticket, resolve);
      this.host.post({ type: "open", ticket, kind, user, bytes: payload }, [payload.buffer]);
    });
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
    const signers = senders.signers;
    const span = users.length === 0 ? 0 : signers.length / users.length;
    const holders = listed.map(({ leaf, user }, index) => ({
      leaf,
      user,
      key: signers.slice(index * span, (index + 1) * span),
      own: leaf === senders.own,
    }));
    this.latest = { id, proof: { authenticator: senders.authenticator, holders } };
    this.gate.agree(id, users, this.host.now());
    this.refresh();
  }

  lost(): void {
    this.latest = null;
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
    } else if (news.type === "sealed") {
      this.sealing.get(news.ticket)?.(news.bytes);
      this.sealing.delete(news.ticket);
    } else if (news.type === "opened") {
      this.opening.get(news.ticket)?.(news.opened);
      this.opening.delete(news.ticket);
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
    this.sealing.forEach((settle) => settle(null));
    this.sealing.clear();
    this.opening.forEach((settle) => settle({ refused: "unknown" }));
    this.opening.clear();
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
    const holders = this.latest?.proof.holders ?? [];
    const members = holders.map((holder) => holder.user);
    const settled = send !== null && until === null && send === this.latest?.id;
    this.publish({
      sending: send !== null,
      reason: accompanied ? reason : "alone",
      failed: overdue !== null && overdue <= 0,
      agreed: members.length > 0,
      outside: this.roster.filter((userId) => userId !== this.selfId && !members.includes(userId)),
      holders,
      strangers: [...new Set(members.filter((userId) => userId !== this.selfId && !this.roster.includes(userId)))],
      doubled: [...new Set(members.filter((userId, index) => members.indexOf(userId) !== index))],
      proof: settled ? (this.latest?.proof ?? null) : null,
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
