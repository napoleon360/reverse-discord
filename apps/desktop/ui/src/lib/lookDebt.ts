import { CLEAR_KEY, LOOKS_KEY, recall, remember } from "./look";

const ERASE_KEY = "rcord.looks.erase";
const DONE = "1";
const DONE_WITH_ERASURES = "1+";

export function movedMark(): string {
  return owedErasures().length + owedClears().length === 0 ? DONE : DONE_WITH_ERASURES;
}

export function lookMoved(): boolean {
  return recall(LOOKS_KEY)?.[0] === DONE;
}

function owed(key: string): string[] {
  try {
    const listed: unknown = JSON.parse(recall(key) ?? "[]");
    return Array.isArray(listed) ? listed.filter((entry): entry is string => typeof entry === "string") : [];
  } catch {
    return [];
  }
}

function keep(key: string, owners: readonly string[]): void {
  remember(key, owners.length === 0 ? null : JSON.stringify([...new Set(owners)]));
  if (lookMoved()) {
    remember(LOOKS_KEY, movedMark());
  }
}

export function owedErasures(): string[] {
  return owed(ERASE_KEY);
}

export function keepErasures(owners: readonly string[]): void {
  keep(ERASE_KEY, owners);
}

export function oweErasure(owner: string): void {
  keepErasures([...owedErasures(), owner]);
  dropClears([owner]);
}

export function owedClears(): string[] {
  return owed(CLEAR_KEY);
}

export function oweClear(owner: string): void {
  keep(CLEAR_KEY, [...owedClears(), owner]);
}

export function dropClears(owners: readonly string[]): void {
  const held = owedClears();
  if (held.some((owner) => owners.includes(owner))) {
    keep(CLEAR_KEY, held.filter((owner) => !owners.includes(owner)));
  }
}
