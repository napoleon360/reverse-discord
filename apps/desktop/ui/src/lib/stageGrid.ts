export const STAGE_MAX_STREAMS = 4;

export type StageLayoutChoice = "focus" | "grid";

export type StageSlot = { key: string; main: boolean };

export function evictedForWatch(
  keys: readonly string[],
  focused: string | null,
  adding: string,
  limit: number = STAGE_MAX_STREAMS,
): string | null {
  if (keys.includes(adding) || keys.length < limit) {
    return null;
  }
  return keys.find((key) => key !== focused) ?? keys[0] ?? null;
}

export function gridColumns(count: number): number {
  return count <= 1 ? 1 : 2;
}

export function mainKey(keys: readonly string[], focused: string | null): string | null {
  if (focused !== null && keys.includes(focused)) {
    return focused;
  }
  return keys[0] ?? null;
}

export function stageSlots(keys: readonly string[], focused: string | null, layout: StageLayoutChoice): StageSlot[] {
  if (keys.length <= 1) {
    return keys.map((key) => ({ key, main: true }));
  }
  if (layout === "grid") {
    return keys.map((key) => ({ key, main: false }));
  }
  const main = mainKey(keys, focused);
  return [...keys]
    .sort((left, right) => Number(right === main) - Number(left === main))
    .map((key) => ({ key, main: key === main }));
}

export function pipFeatures(
  screen: { availLeft: number; availTop: number; availWidth: number; availHeight: number },
  width: number = 480,
  height: number = 270,
  margin: number = 24,
): string {
  const left = Math.max(screen.availLeft, screen.availLeft + screen.availWidth - width - margin);
  const top = Math.max(screen.availTop, screen.availTop + screen.availHeight - height - margin);
  return `popup=yes,width=${width},height=${height},left=${Math.round(left)},top=${Math.round(top)}`;
}

export function toggledVolume(current: number, remembered: number | undefined, fallback: number = 100): { next: number; remember: number | undefined } {
  if (current > 0) {
    return { next: 0, remember: current };
  }
  return { next: remembered !== undefined && remembered > 0 ? remembered : fallback, remember: undefined };
}
