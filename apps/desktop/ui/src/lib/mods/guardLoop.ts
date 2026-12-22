export type GuardTrouble = "module" | "version" | "network" | "server" | "busy";

export type GuardVerdict =
  | { kind: "done"; againMs?: number }
  | { kind: "wait"; ms: number }
  | { kind: "failed"; trouble: GuardTrouble; ms?: number };

export type GuardPhase = "idle" | "checking" | "checked" | "failed";

export type GuardView = {
  phase: GuardPhase;
  verified: boolean;
  trouble: GuardTrouble | null;
  failures: number;
  nextAt: number | null;
};

export type GuardEnv = {
  attempt: (urgent: boolean) => Promise<GuardVerdict>;
  identity: () => string | null;
  now: () => number;
  later: (run: () => void, ms: number) => () => void;
  publish: (view: GuardView) => void;
};

export const RETRY_MS: readonly number[] = [3_000, 10_000, 30_000, 60_000, 120_000, 300_000];
export const NOTICE_AFTER = 2;
export const IDLE_VIEW: GuardView = { phase: "idle", verified: false, trouble: null, failures: 0, nextAt: null };
export const ATTEMPT_LIMIT_MS = 45_000;
const WAIT_MIN_MS = 250;

export function retryDelay(failures: number): number {
  return RETRY_MS[Math.min(Math.max(failures, 1), RETRY_MS.length) - 1];
}

export class GuardLoop {
  private readonly env: GuardEnv;
  private view: GuardView = IDLE_VIEW;
  private who: string | null = null;
  private cancel: (() => void) | null = null;
  private running: Promise<void> | null = null;

  constructor(env: GuardEnv) {
    this.env = env;
  }

  wake(urgent = false): Promise<void> {
    const who = this.env.identity();
    if (who !== this.who) {
      this.who = who;
      this.unplan();
      this.show(IDLE_VIEW);
    }
    if (who === null) {
      return Promise.resolve();
    }
    if (this.running !== null) {
      return this.running;
    }
    this.unplan();
    this.running = this.run(who, urgent).finally(() => {
      this.running = null;
      if (this.who !== who) {
        void this.wake(true);
      }
    });
    return this.running;
  }

  verified(): boolean {
    return this.view.verified && this.who !== null && this.who === this.env.identity();
  }

  report(trouble: GuardTrouble): void {
    if (this.who === null) {
      return;
    }
    this.fail(trouble, Math.max(this.view.failures + 1, NOTICE_AFTER), undefined);
  }

  private async run(who: string, urgent: boolean): Promise<void> {
    this.show({ ...this.view, phase: "checking", nextAt: null });
    const verdict = await this.bounded(urgent);
    if (this.who === who) {
      this.settle(verdict);
    }
  }

  private bounded(urgent: boolean): Promise<GuardVerdict> {
    return new Promise((resolve) => {
      const cancel = this.env.later(() => resolve({ kind: "failed", trouble: "network" }), ATTEMPT_LIMIT_MS);
      const end = (verdict: GuardVerdict): void => {
        cancel();
        resolve(verdict);
      };
      this.env.attempt(urgent).then(end, () => end({ kind: "failed", trouble: "server" }));
    });
  }

  private settle(verdict: GuardVerdict): void {
    if (verdict.kind === "failed") {
      this.fail(verdict.trouble, this.view.failures + 1, verdict.ms);
      return;
    }
    if (verdict.kind === "wait") {
      const phase = this.view.failures > 0 ? "failed" : this.view.verified ? "checked" : "checking";
      this.show({ ...this.view, phase, nextAt: this.env.now() + verdict.ms });
      this.plan(verdict.ms);
      return;
    }
    this.show({ phase: "checked", verified: true, trouble: null, failures: 0, nextAt: null });
    if (verdict.againMs !== undefined) {
      this.plan(verdict.againMs);
    }
  }

  private fail(trouble: GuardTrouble, failures: number, wanted: number | undefined): void {
    const ms = wanted ?? retryDelay(failures);
    this.show({ phase: "failed", verified: false, trouble, failures, nextAt: this.env.now() + ms });
    this.plan(ms);
  }

  private show(view: GuardView): void {
    this.view = view;
    this.env.publish(view);
  }

  private plan(ms: number): void {
    this.unplan();
    this.cancel = this.env.later(() => {
      this.cancel = null;
      void this.wake(true);
    }, Math.max(ms, WAIT_MIN_MS));
  }

  private unplan(): void {
    this.cancel?.();
    this.cancel = null;
  }
}
