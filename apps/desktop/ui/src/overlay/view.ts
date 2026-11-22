export const OVERLAY_EVENT = "rcord:overlay";
export const OVERLAY_TONES = 8;

export type OverlayRow = {
  id: string;
  name: string;
  avatar: string | null;
  speaking: boolean;
  muted: boolean;
  deafened: boolean;
  whispering: boolean;
};

export type OverlaySnapshot = { locked: boolean; participants: OverlayRow[] };

function flag(value: unknown): boolean {
  return value === true;
}

function readRow(value: unknown): OverlayRow | null {
  if (typeof value !== "object" || value === null) {
    return null;
  }
  const entry = value as Record<string, unknown>;
  if (typeof entry.id !== "string" || typeof entry.name !== "string") {
    return null;
  }
  return {
    id: entry.id,
    name: entry.name,
    avatar: typeof entry.avatar === "string" ? entry.avatar : null,
    speaking: flag(entry.speaking),
    muted: flag(entry.muted),
    deafened: flag(entry.deafened),
    whispering: flag(entry.whispering),
  };
}

export function readSnapshot(value: unknown): OverlaySnapshot {
  const entry = typeof value === "object" && value !== null ? (value as Record<string, unknown>) : {};
  const rows = Array.isArray(entry.participants) ? entry.participants : [];
  return {
    locked: entry.locked !== false,
    participants: rows.map(readRow).filter((row): row is OverlayRow => row !== null),
  };
}

export function initialsOf(name: string): string {
  const letters = name
    .split(/\s+/)
    .filter((word) => word !== "")
    .slice(0, 2)
    .map((word) => Array.from(word)[0]?.toUpperCase() ?? "")
    .join("");
  return letters === "" ? "?" : letters;
}

export function toneOf(id: string): number {
  let hash = 0;
  for (const character of id) {
    hash = (hash * 31 + character.charCodeAt(0)) % 9973;
  }
  return hash % OVERLAY_TONES;
}

export function describeRow(row: OverlayRow): string {
  const parts = [row.name];
  if (row.speaking) {
    parts.push("parle");
  }
  if (row.muted) {
    parts.push("micro coupé");
  }
  if (row.deafened) {
    parts.push("sourdine");
  }
  if (row.whispering) {
    parts.push("chuchote");
  }
  return parts.join(", ");
}
