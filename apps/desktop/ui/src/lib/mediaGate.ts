export type GateReason = "agreement" | "alone" | "departed" | "offline";

export type GateEpoch = { id: number; members: string[]; since: number };

type Choice = { send: number | null; reason: GateReason | null; until: number | null };

export type GateDecision = Choice & { expired: number[]; next: number | null };

export const SWITCH_DELAY_MS = 500;
export const DEPARTURE_MS = 2_000;
export const RECEIVE_KEEP_MS = 5_000;
export const FAILURE_MS = 5_000;

export class MediaGate {
  private epochs: GateEpoch[] = [];
  private sendable = new Set<number>();
  private superseded = new Map<number, number>();
  private absent = new Map<string, number>();
  private offline: number | null = null;

  agree(id: number, members: string[], now: number): void {
    const previous = this.epochs.at(-1);
    if (previous !== undefined) {
      this.superseded.set(previous.id, now);
    }
    this.epochs.push({ id, members: [...members], since: now });
    this.sendable.add(id);
  }

  lose(now: number): void {
    this.sendable.clear();
    const last = this.epochs.at(-1);
    if (last !== undefined && !this.superseded.has(last.id)) {
      this.superseded.set(last.id, now);
    }
  }

  connected(online: boolean, now: number): void {
    this.offline = online ? null : (this.offline ?? now);
  }

  decide(roster: readonly string[], now: number): GateDecision {
    const here = new Set(roster);
    const known = new Set(this.epochs.flatMap((epoch) => epoch.members));
    for (const member of known) {
      if (here.has(member)) {
        this.absent.delete(member);
      } else if (!this.absent.has(member)) {
        this.absent.set(member, now);
      }
    }
    for (const member of [...this.absent.keys()]) {
      if (!known.has(member)) {
        this.absent.delete(member);
      }
    }
    const waits: number[] = [];
    const expired: number[] = [];
    this.epochs = this.epochs.filter((epoch) => {
      const since = this.superseded.get(epoch.id);
      if (since === undefined) {
        return true;
      }
      if (now - since >= RECEIVE_KEEP_MS) {
        expired.push(epoch.id);
        this.superseded.delete(epoch.id);
        this.sendable.delete(epoch.id);
        return false;
      }
      waits.push(since + RECEIVE_KEEP_MS);
      return true;
    });
    const decided = this.choose(now, waits);
    return { ...decided, expired, next: waits.length === 0 ? null : Math.max(0, Math.min(...waits) - now) };
  }

  private choose(now: number, waits: number[]): Choice {
    const usable = this.epochs.filter((epoch) => this.sendable.has(epoch.id));
    if (usable.length === 0) {
      return { send: null, reason: "agreement", until: null };
    }
    const silent = this.offline === null ? null : this.offline + DEPARTURE_MS;
    if (silent !== null) {
      if (now >= silent) {
        return { send: null, reason: "offline", until: null };
      }
      waits.push(silent);
    }
    const settled = usable.map((epoch) => now - epoch.since >= SWITCH_DELAY_MS).lastIndexOf(true);
    for (const epoch of usable.slice(Math.max(settled, 0))) {
      const limit = this.limitOf(epoch);
      if (limit !== null && now >= limit) {
        continue;
      }
      if (limit !== null) {
        waits.push(limit);
      }
      const newer = usable.at(usable.indexOf(epoch) + 1);
      if (newer !== undefined) {
        waits.push(newer.since + SWITCH_DELAY_MS);
      }
      if (epoch.members.length < 2) {
        return { send: null, reason: "alone", until: null };
      }
      const until = limit === null || silent === null ? (limit ?? silent) : Math.min(limit, silent);
      return { send: epoch.id, reason: null, until };
    }
    return { send: null, reason: "departed", until: null };
  }

  private limitOf(epoch: GateEpoch): number | null {
    const since = epoch.members.flatMap((member) => this.absent.get(member) ?? []);
    return since.length === 0 ? null : Math.min(...since) + DEPARTURE_MS;
  }
}
