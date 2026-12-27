export type Remembered = { id: string; place: string; guildId: string | null; spoiler?: boolean; turn?: number };

function isRemembered(entry: unknown): entry is Remembered {
  if (typeof entry !== "object" || entry === null) {
    return false;
  }
  const known = entry as Record<string, unknown>;
  return (
    typeof known.id === "string" &&
    typeof known.place === "string" &&
    (known.spoiler === undefined || typeof known.spoiler === "boolean")
  );
}

export function readRemembered(raw: string | null): Remembered[] {
  try {
    const parsed: unknown = JSON.parse(raw ?? "[]");
    return Array.isArray(parsed) ? parsed.filter(isRemembered) : [];
  } catch {
    return [];
  }
}

export function withSpoiler(list: Remembered[], id: string, spoiler: boolean): Remembered[] {
  return list.map((entry) => (entry.id === id ? { ...entry, spoiler } : entry));
}

export function withTurn(list: Remembered[], id: string, turn: number): Remembered[] {
  return list.map((entry) => (entry.id === id ? { ...entry, turn } : entry));
}

export function restoredSpoiler(memory: Remembered, declared: boolean, attachment: { spoiler?: boolean } | null): boolean {
  return memory.spoiler ?? (declared || attachment?.spoiler === true);
}

export function prunedRemembered(current: Remembered[], known: Remembered[], alive: ReadonlySet<string>): Remembered[] {
  const checked = new Set(known.map((entry) => entry.id));
  return current.filter((entry) => alive.has(entry.id) || !checked.has(entry.id));
}
