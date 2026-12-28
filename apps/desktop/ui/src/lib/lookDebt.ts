import { LOOKS_KEY, recall, remember } from "./look";

const ERASE_KEY = "rcord.looks.erase";
const DONE = "1";
const DONE_WITH_ERASURES = "1+";

export function movedMark(): string {
  return owedErasures().length === 0 ? DONE : DONE_WITH_ERASURES;
}

export function lookMoved(): boolean {
  return recall(LOOKS_KEY)?.[0] === DONE;
}

export function owedErasures(): string[] {
  try {
    const listed: unknown = JSON.parse(recall(ERASE_KEY) ?? "[]");
    return Array.isArray(listed) ? listed.filter((entry): entry is string => typeof entry === "string") : [];
  } catch {
    return [];
  }
}

export function keepErasures(owners: readonly string[]): void {
  remember(ERASE_KEY, owners.length === 0 ? null : JSON.stringify(owners));
  if (lookMoved()) {
    remember(LOOKS_KEY, movedMark());
  }
}

export function oweErasure(owner: string): void {
  keepErasures([...new Set([...owedErasures(), owner])]);
}
