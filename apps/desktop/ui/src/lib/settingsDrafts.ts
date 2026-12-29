type Kept = { base: string; draft: unknown };

const kept = new Map<string, Kept>();

export const DRAFT_BACK = "Vos modifications non enregistrées sont toujours là.";
export const DRAFT_STALE = "Ces réglages ont changé entre-temps : vos modifications non enregistrées n'ont pas été reprises.";

export function keepSettingsDraft(key: string, base: unknown, draft: unknown): void {
  const [before, after] = [JSON.stringify(base), JSON.stringify(draft)];
  if (before === after) {
    kept.delete(key);
  } else {
    kept.set(key, { base: before, draft: JSON.parse(after) as unknown });
  }
}

export function takeSettingsDraft<T>(key: string, base: T): { draft: T | null; notice: string | null } {
  const found = kept.get(key);
  kept.delete(key);
  if (found === undefined) {
    return { draft: null, notice: null };
  }
  return found.base === JSON.stringify(base)
    ? { draft: found.draft as T, notice: DRAFT_BACK }
    : { draft: null, notice: DRAFT_STALE };
}

export function dropSettingsDrafts(): void {
  kept.clear();
}
