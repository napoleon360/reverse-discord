export const OP_KEY_PACKAGE = 17;
export const OP_COMMIT = 18;
export const OP_GROUP_INFO = 19;
export const OP_FAILURE = 20;
export const OP_WITHDRAW = 21;
export const KEY_PACKAGE_BUDGET = 9;
export const KEY_PACKAGE_REFILL_MS = 10_000;
export const RETRY_MS = 15_000;
export const CRASH_RETRIES = 3;

export type MlsPhase = "idle" | "loading" | "founding" | "waiting" | "synced" | "committing" | "resyncing" | "unavailable";

export type MlsView = {
  phase: MlsPhase;
  channelId: string | null;
  epoch: number | null;
  members: string[];
  confirmed: boolean;
  retrying: boolean;
  authenticator: string | null;
  detail: string | null;
};

export const IDLE_MLS: MlsView = {
  phase: "idle",
  channelId: null,
  epoch: null,
  members: [],
  confirmed: false,
  retrying: false,
  authenticator: null,
  detail: null,
};

export type MlsReply = {
  readonly verdict: string;
  readonly group_info: string | undefined;
  readonly ratchet_tree: string | undefined;
  readonly commit: string | undefined;
  readonly welcome: string | undefined;
  free(): void;
};

export type MlsSenders = {
  readonly epoch: bigint;
  readonly own: number;
  readonly leaves: Uint32Array;
  readonly users: string[];
  readonly signers: Uint8Array;
  readonly authenticator: Uint8Array;
  take_keys(): Uint8Array;
  free(): void;
};

export type MlsEngine = {
  free(): void;
  key_package(): string;
  signature_key(): string;
  group_id(): string | undefined;
  epoch(): bigint | undefined;
  admission(): bigint | undefined;
  authenticator(): string | undefined;
  members(): string[];
  senders(): MlsSenders | undefined;
  external_sender(signatureKey: string, identity: string): MlsReply;
  create(groupId: string): MlsReply;
  welcome(groupId: string, epoch: bigint, welcome: string, confirmationTag: string): MlsReply;
  proposals(groupId: string, epoch: bigint, proposals: string[], committer: string, roster: string[]): MlsReply;
  commit(groupId: string, epoch: bigint, commit: string): MlsReply;
  rejected(): MlsReply;
};

export type MlsLink = {
  open(userId: string): MlsEngine | undefined;
  send(op: number, data: Record<string, unknown>): boolean;
  roster(channelId: string): string[];
  publish(view: MlsView): void;
  agreed(engine: MlsEngine): void;
  lost(): void;
  reserve: PackageReserve;
  now(): number;
  later(run: () => void, ms: number): ReturnType<typeof setTimeout>;
  cancel(handle: ReturnType<typeof setTimeout>): void;
};

export const MLS_NOTICES = {
  stage: "Les salons de conférence n'ont pas encore de groupe chiffré.",
  full: "Le groupe chiffré est complet : 64 participants au plus.",
  left: "Vous n'êtes plus dans ce salon vocal.",
  module: "Le module de chiffrement n'a pas pu être chargé.",
  session: "Le module de chiffrement n'a pas pu ouvrir de session.",
  crashed: "Le module de chiffrement s'est arrêté.",
  offline: "Le serveur est injoignable : nouvel essai à la reconnexion.",
} as const;

export class PackageReserve {
  private left = KEY_PACKAGE_BUDGET;
  private counted = 0;

  take(now: number): number {
    const elapsed = Math.max(0, now - this.counted);
    this.left = Math.min(KEY_PACKAGE_BUDGET, this.left + elapsed / KEY_PACKAGE_REFILL_MS);
    this.counted = now;
    if (this.left >= 1) {
      this.left -= 1;
      return 0;
    }
    return Math.ceil((1 - this.left) * KEY_PACKAGE_REFILL_MS);
  }
}

function text(value: unknown): string | null {
  return typeof value === "string" ? value : null;
}

function count(value: unknown): number | null {
  return typeof value === "number" && Number.isSafeInteger(value) && value >= 0 ? value : null;
}

function texts(value: unknown): string[] | null {
  return Array.isArray(value) && value.every((entry) => typeof entry === "string") ? (value as string[]) : null;
}

function release(engine: MlsEngine | null): void {
  try {
    engine?.free();
  } catch {
    return;
  }
}

export function shortAuthenticator(hex: string | null): string | null {
  if (hex === null || hex.length < 16) {
    return null;
  }
  return (hex.slice(0, 16).match(/.{4}/g) ?? []).join(" ");
}

export class MlsDriver {
  readonly channelId: string;
  private readonly userId: string;
  private readonly link: MlsLink;
  private engine: MlsEngine | null = null;
  private key: string | null = null;
  private phase: MlsPhase = "loading";
  private detail: string | null = null;
  private confirmed = false;
  private crashes = 0;
  private retrying = false;
  private timer: ReturnType<typeof setTimeout> | null = null;
  private stopped = false;

  constructor(link: MlsLink, channelId: string, userId: string) {
    this.link = link;
    this.channelId = channelId;
    this.userId = userId;
  }

  get active(): boolean {
    return !this.stopped;
  }

  view(): MlsView {
    const engine = this.engine;
    const epoch = engine?.epoch();
    return {
      phase: this.phase,
      channelId: this.channelId,
      epoch: epoch === undefined ? null : Number(epoch),
      members: engine?.members() ?? [],
      confirmed: this.confirmed,
      retrying: this.retrying,
      authenticator: engine?.authenticator() ?? null,
      detail: this.detail,
    };
  }

  start(): void {
    this.join();
  }

  restart(): void {
    if (!this.confirmed) {
      this.join();
    }
  }

  stop(): void {
    this.stopped = true;
    this.lose();
    this.clearTimer();
    release(this.engine);
    this.engine = null;
    this.key = null;
    this.link.publish(IDLE_MLS);
  }

  fail(detail: string, retrying = false): void {
    if (this.stopped) {
      return;
    }
    this.retrying = retrying;
    this.lose();
    this.clearTimer();
    release(this.engine);
    this.engine = null;
    this.key = null;
    this.phase = "unavailable";
    this.detail = detail;
    this.emit();
  }

  break(detail: string): void {
    if (this.stopped) {
      return;
    }
    this.crashes += 1;
    const again = this.crashes <= CRASH_RETRIES;
    this.fail(detail, again);
    this.link.send(OP_WITHDRAW, {});
    if (again) {
      this.timer = this.link.later(() => {
        this.timer = null;
        this.join();
      }, RETRY_MS);
    }
  }

  private lose(): void {
    if (this.confirmed) {
      this.confirmed = false;
      this.link.lost();
    }
  }

  receive(event: string, payload: Record<string, unknown>): void {
    if (this.stopped || this.engine === null) {
      return;
    }
    const to = text(payload.to);
    const channel = text(payload.channel_id);
    try {
      if (event === "VOICE_MLS_REJECTED" && to === null) {
        if (channel === null || channel === this.channelId) {
          this.refused(payload);
        }
        return;
      }
      if (to !== this.key || channel !== this.channelId) {
        return;
      }
      this.apply(this.engine, event, payload);
    } catch {
      this.break(MLS_NOTICES.crashed);
    }
  }

  private apply(engine: MlsEngine, event: string, payload: Record<string, unknown>): void {
    if (event === "VOICE_MLS_EXTERNAL_SENDER") {
      const key = text(payload.signature_key);
      const identity = text(payload.identity);
      if (key === null || identity === null || this.settle(engine.external_sender(key, identity)) !== "ok") {
        this.resync();
      }
    } else if (event === "VOICE_MLS_CREATE") {
      this.found(engine, text(payload.group_id));
    } else if (event === "VOICE_MLS_WELCOME") {
      const groupId = text(payload.group_id);
      const epoch = count(payload.epoch);
      const welcome = text(payload.welcome);
      const tag = text(payload.confirmation_tag);
      const verdict =
        groupId === null || epoch === null || welcome === null || tag === null
          ? null
          : this.settle(engine.welcome(groupId, BigInt(epoch), welcome, tag));
      this.settled(verdict, payload);
    } else if (event === "VOICE_MLS_PROPOSALS") {
      this.answer(engine, payload);
    } else if (event === "VOICE_MLS_COMMIT") {
      const groupId = text(payload.group_id);
      const epoch = count(payload.epoch);
      const commit = text(payload.commit);
      const verdict =
        groupId === null || epoch === null || commit === null
          ? null
          : this.settle(engine.commit(groupId, BigInt(epoch), commit));
      this.settled(verdict, payload);
    } else if (event === "VOICE_MLS_REJECTED") {
      this.refused(payload);
    } else if (event === "VOICE_MLS_RESET") {
      this.resync();
    }
  }

  private found(engine: MlsEngine, groupId: string | null): void {
    if (groupId === null) {
      this.resync();
      return;
    }
    this.lose();
    this.phase = "founding";
    this.emit();
    const reply = engine.create(groupId);
    const verdict = reply.verdict;
    const groupInfo = reply.group_info;
    const tree = reply.ratchet_tree;
    reply.free();
    if (verdict !== "ok" || groupInfo === undefined || tree === undefined) {
      this.resync();
      return;
    }
    this.phase = "synced";
    this.send(OP_GROUP_INFO, { group_id: groupId, group_info: groupInfo, ratchet_tree: tree });
    this.emit();
  }

  private answer(engine: MlsEngine, payload: Record<string, unknown>): void {
    const groupId = text(payload.group_id);
    const epoch = count(payload.epoch);
    const proposals = texts(payload.proposals);
    const committer = text(payload.committer);
    if (groupId === null || epoch === null || proposals === null || committer === null) {
      this.resync();
      return;
    }
    const reply = engine.proposals(groupId, BigInt(epoch), proposals, committer, this.link.roster(this.channelId));
    const verdict = reply.verdict;
    const commit = reply.commit;
    const welcome = reply.welcome;
    reply.free();
    if (verdict === "ignored") {
      return;
    }
    if (verdict === "corrupt") {
      this.send(OP_FAILURE, { group_id: groupId, epoch });
    }
    if (verdict !== "ok") {
      this.resync();
      return;
    }
    if (commit !== undefined) {
      this.phase = "committing";
      this.send(OP_COMMIT, welcome === undefined ? { epoch, commit } : { epoch, commit, welcome });
    }
    this.emit();
  }

  private settled(verdict: string | null, payload: Record<string, unknown>): void {
    if (verdict === "ignored") {
      return;
    }
    const groupId = text(payload.group_id);
    const epoch = count(payload.epoch);
    if (verdict === "corrupt" && groupId !== null && epoch !== null) {
      this.send(OP_FAILURE, { group_id: groupId, epoch });
    }
    if (verdict !== "ok") {
      this.resync();
      return;
    }
    this.clearTimer();
    this.phase = "synced";
    this.detail = null;
    if (this.engine !== null) {
      this.confirmed = true;
      this.link.agreed(this.engine);
    }
    this.emit();
  }

  private refused(payload: Record<string, unknown>): void {
    const op = count(payload.op);
    const reason = text(payload.reason);
    if (op === OP_FAILURE || op === OP_WITHDRAW) {
      return;
    }
    if (op === OP_KEY_PACKAGE) {
      if (reason === "unsupported") {
        this.fail(MLS_NOTICES.stage);
      } else if (reason === "group_full") {
        this.fail(MLS_NOTICES.full);
      } else if (reason === "not_in_voice") {
        this.fail(MLS_NOTICES.left);
      } else {
        this.retry(reason === "rate_limited" ? KEY_PACKAGE_REFILL_MS : RETRY_MS);
      }
      return;
    }
    if (op === OP_COMMIT && reason === "stale_epoch" && this.reached(count(payload.expected_epoch))) {
      return;
    }
    if (op === OP_COMMIT && (reason === "stale_epoch" || reason === "not_designated" || reason === "rate_limited")) {
      if (this.engine !== null) {
        this.settle(this.engine.rejected());
      }
      this.phase = this.engine?.epoch() === undefined ? "waiting" : "synced";
      this.emit();
      return;
    }
    if (op === OP_COMMIT && reason === "invalid" && this.phase === "committing") {
      const groupId = this.engine?.group_id();
      const admission = this.engine?.admission();
      if (groupId !== undefined && admission !== undefined) {
        this.send(OP_FAILURE, { group_id: groupId, epoch: Number(admission) });
      }
    }
    this.resync();
  }

  private reached(epoch: number | null): boolean {
    const current = this.engine?.epoch();
    return current !== undefined && Number(current) === epoch;
  }

  private settle(reply: MlsReply): string {
    const verdict = reply.verdict;
    reply.free();
    return verdict;
  }

  private resync(): void {
    this.phase = "resyncing";
    this.join();
  }

  private retry(ms: number): void {
    this.lose();
    this.clearTimer();
    this.phase = "resyncing";
    this.emit();
    this.timer = this.link.later(() => {
      this.timer = null;
      this.join();
    }, ms);
  }

  private join(): void {
    if (this.stopped) {
      return;
    }
    this.lose();
    const wait = this.link.reserve.take(this.link.now());
    if (wait > 0) {
      this.retry(wait);
      return;
    }
    this.clearTimer();
    release(this.engine);
    this.engine = null;
    this.key = null;
    try {
      this.engine = this.link.open(this.userId) ?? null;
    } catch {
      this.engine = null;
    }
    if (this.engine === null) {
      this.break(MLS_NOTICES.session);
      return;
    }
    this.key = this.engine.signature_key();
    this.phase = "waiting";
    this.detail = null;
    this.send(OP_KEY_PACKAGE, { key_package: this.engine.key_package() });
    this.emit();
  }

  private send(op: number, data: Record<string, unknown>): void {
    if (!this.link.send(op, data)) {
      this.detail = MLS_NOTICES.offline;
    }
  }

  private clearTimer(): void {
    if (this.timer !== null) {
      this.link.cancel(this.timer);
      this.timer = null;
    }
  }

  private emit(): void {
    if (!this.stopped) {
      this.link.publish(this.view());
    }
  }
}
