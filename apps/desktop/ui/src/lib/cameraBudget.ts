export const SEGMENT_FPS = 15;
export const FRAME_BUDGET_MS = 1000 / SEGMENT_FPS;
export const OVER_BUDGET_MS = 3000;
const WINDOW = 15;

export type BudgetVerdict = "ok" | "over" | "fallback";

export type BudgetLoad = { averageMs: number; percent: number };

export class BudgetWatch {
  private overSince: number | null = null;
  private readonly spent: number[] = [];
  private tripped = false;
  private readonly budgetMs: number;
  private readonly graceMs: number;

  constructor(budgetMs: number = FRAME_BUDGET_MS, graceMs: number = OVER_BUDGET_MS) {
    this.budgetMs = budgetMs;
    this.graceMs = graceMs;
  }

  record(spentMs: number, now: number): BudgetVerdict {
    const value = Number.isFinite(spentMs) && spentMs > 0 ? spentMs : 0;
    this.spent.push(value);
    if (this.spent.length > WINDOW) {
      this.spent.shift();
    }
    if (this.tripped) {
      return "fallback";
    }
    if (value <= this.budgetMs) {
      this.overSince = null;
      return "ok";
    }
    this.overSince ??= now;
    if (now - this.overSince >= this.graceMs) {
      this.tripped = true;
      return "fallback";
    }
    return "over";
  }

  stalled(sentAt: number, now: number): BudgetVerdict {
    return now - sentAt > this.budgetMs ? this.record(now - sentAt, now) : "ok";
  }

  load(): BudgetLoad | null {
    if (this.spent.length === 0) {
      return null;
    }
    const averageMs = this.spent.reduce((sum, value) => sum + value, 0) / this.spent.length;
    return {
      averageMs: Math.round(averageMs * 10) / 10,
      percent: Math.round((averageMs / this.budgetMs) * 100),
    };
  }

  reset(): void {
    this.overSince = null;
    this.tripped = false;
    this.spent.length = 0;
  }

  get fallen(): boolean {
    return this.tripped;
  }
}

export function describeLoad(load: BudgetLoad | null): string {
  if (load === null) {
    return "Charge : mesure en cours…";
  }
  const ms = load.averageMs.toLocaleString("fr-FR", { maximumFractionDigits: 1 });
  return `Charge : ${ms} ms par image, ${load.percent} % du budget de ${SEGMENT_FPS} images par seconde`;
}
