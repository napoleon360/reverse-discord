import { get, writable } from "svelte/store";
import type { Id } from "../api";
import { COMPILED_VERSION_KEY } from "../cssBoot";
import type { MarketClass, MarketMod, ModUpdate } from "./marketplace";

export type InstalledEntry = {
  modId: Id;
  manifestId: string;
  kind: MarketClass;
  localId: string;
  versionId: Id;
  version: string;
  sha256: string;
  name: string;
  installedAt: number;
};

export type BlockEntry = { modId: Id; name: string; reason: string; revokedAt: number };

export type WornMod = { id: string; sha256: string | null };

export type MarketRegistry = {
  installed: Record<Id, InstalledEntry>;
  blocked: Record<string, BlockEntry>;
  revokedHashes: string[];
  cursors: Record<string, string>;
  updates: Record<Id, ModUpdate>;
  withdrawn: Id[];
  elsewhere: MarketMod[];
  checkedAt: number | null;
};

export const MARKET_REGISTRY_KEY = "rcord.market.v1";
export const UNKNOWN_REASON = "motif non conservé sur cet appareil";

type Stored = {
  installed: Record<Id, InstalledEntry>;
  blocked: Record<string, BlockEntry>;
  revokedHashes: string[];
  cursors: Record<string, string>;
};

const CURSORS_KEPT = 8;
const CURSOR = /^[0-9A-Za-z._-]{1,64}$/;
const SHA = /^[0-9a-f]{64}$/;

export function validSha(value: unknown): value is string {
  return typeof value === "string" && SHA.test(value);
}

function record<T>(value: unknown): Record<string, T> {
  return value !== null && typeof value === "object" && !Array.isArray(value) ? (value as Record<string, T>) : {};
}

function cursorsOf(value: unknown): Record<string, string> {
  return Object.fromEntries(Object.entries(record<unknown>(value)).filter((entry): entry is [string, string] => typeof entry[1] === "string" && CURSOR.test(entry[1])));
}

export function parseStored(raw: string | null): Stored {
  if (raw === null) {
    return { installed: {}, blocked: {}, revokedHashes: [], cursors: {} };
  }
  try {
    const parsed = JSON.parse(raw) as Partial<Record<keyof Stored, unknown>> | null;
    const hashes = Array.isArray(parsed?.revokedHashes) ? parsed.revokedHashes.filter(validSha) : [];
    return {
      installed: record<InstalledEntry>(parsed?.installed),
      blocked: record<BlockEntry>(parsed?.blocked),
      revokedHashes: hashes,
      cursors: cursorsOf(parsed?.cursors),
    };
  } catch {
    return { installed: {}, blocked: {}, revokedHashes: [], cursors: {} };
  }
}

function rawStored(): string | null | undefined {
  try {
    return localStorage.getItem(MARKET_REGISTRY_KEY);
  } catch {
    return undefined;
  }
}

let seen = rawStored() ?? null;
const initial = parseStored(seen);

export const marketRegistry = writable<MarketRegistry>({
  installed: initial.installed,
  blocked: initial.blocked,
  revokedHashes: initial.revokedHashes,
  cursors: initial.cursors,
  updates: {},
  withdrawn: [],
  elsewhere: [],
  checkedAt: null,
});

function written({ installed, blocked, revokedHashes, cursors }: Stored): string | null {
  const stored: Stored = { installed, blocked, revokedHashes, cursors };
  return Object.values(stored).every((part) => Object.keys(part).length === 0) ? null : JSON.stringify(stored);
}

function persist(next: MarketRegistry): void {
  const raw = written(next);
  try {
    if (raw === null) {
      localStorage.removeItem(MARKET_REGISTRY_KEY);
    } else {
      localStorage.setItem(MARKET_REGISTRY_KEY, raw);
    }
    seen = raw;
  } catch {
    return;
  }
}

function mergedRecord<T>(shared: Record<string, T>, page: Record<string, T>, disk: Record<string, T>): Record<string, T> {
  const merged = { ...disk };
  for (const key of new Set([...Object.keys(shared), ...Object.keys(page)])) {
    const mine = page[key];
    if (JSON.stringify(mine) === JSON.stringify(shared[key])) {
      continue;
    }
    if (mine === undefined) {
      delete merged[key];
    } else {
      merged[key] = mine;
    }
  }
  return merged;
}

export function mergedStored(shared: Stored, page: Stored, disk: Stored): Stored {
  return {
    installed: mergedRecord(shared.installed, page.installed, disk.installed),
    blocked: mergedRecord(shared.blocked, page.blocked, disk.blocked),
    revokedHashes: [...new Set([...disk.revokedHashes, ...page.revokedHashes])],
    cursors: mergedRecord(shared.cursors, page.cursors, disk.cursors),
  };
}

function latest(): MarketRegistry {
  const current = get(marketRegistry);
  const raw = rawStored();
  if (raw === undefined || raw === seen) {
    return current;
  }
  const next = { ...current, ...mergedStored(parseStored(seen), current, parseStored(raw)) };
  seen = raw;
  marketRegistry.set(next);
  if (written(next) !== raw) {
    persist(next);
  }
  return next;
}

if (typeof window !== "undefined" && typeof window.addEventListener === "function") {
  window.addEventListener("storage", (event) => {
    if (event.key === null || event.key === MARKET_REGISTRY_KEY) {
      latest();
    }
  });
}

export function currentRegistry(): MarketRegistry {
  return get(marketRegistry);
}

function change(update: (current: MarketRegistry) => MarketRegistry): void {
  const next = update(latest());
  marketRegistry.set(next);
  persist(next);
}

export function blockKey(kind: MarketClass, localId: string): string {
  return `${kind}:${localId}`;
}

export function blockedFor(registry: MarketRegistry, kind: MarketClass, localId: string): BlockEntry | null {
  return registry.blocked[blockKey(kind, localId)] ?? null;
}

export function installedFor(registry: MarketRegistry, modId: Id): InstalledEntry | null {
  return registry.installed[modId] ?? null;
}

export function recordInstalled(entry: InstalledEntry): void {
  change((current) => {
    const updates = { ...current.updates };
    delete updates[entry.modId];
    return {
      ...current,
      installed: { ...current.installed, [entry.modId]: entry },
      updates,
      elsewhere: current.elsewhere.filter((item) => item.id !== entry.modId),
    };
  });
}

export function block(kind: MarketClass, localId: string, entry: BlockEntry): void {
  change((current) => ({ ...current, blocked: { ...current.blocked, [blockKey(kind, localId)]: entry } }));
}

export function forgetLocal(kind: MarketClass, localId: string): Id | null {
  const current = get(marketRegistry);
  const entry = Object.values(current.installed).find((item) => item.kind === kind && item.localId === localId) ?? null;
  change((value) => {
    const blocked = { ...value.blocked };
    delete blocked[blockKey(kind, localId)];
    const installed = { ...value.installed };
    const updates = { ...value.updates };
    if (entry !== null) {
      delete installed[entry.modId];
      delete updates[entry.modId];
    }
    return { ...value, blocked, installed, updates, withdrawn: value.withdrawn.filter((id) => id !== entry?.modId) };
  });
  return entry?.modId ?? null;
}

export function forgetLocalInstall(kind: MarketClass, localId: string): void {
  const modId = forgetLocal(kind, localId);
  if (modId !== null) {
    void import("./marketplace").then((market) => market.forgetInstall(modId)).catch(() => undefined);
  }
}

export function storeSync(updates: readonly ModUpdate[], withdrawn: readonly Id[], elsewhere: readonly MarketMod[], now: number): void {
  change((current) => ({
    ...current,
    updates: Object.fromEntries(updates.filter((update) => current.installed[update.id] !== undefined).map((update) => [update.id, update])),
    withdrawn: withdrawn.filter((id) => current.installed[id] !== undefined),
    elsewhere: [...elsewhere],
    checkedAt: now,
  }));
}

function recompileThemes(): void {
  try {
    localStorage.removeItem(COMPILED_VERSION_KEY);
  } catch {
    return;
  }
}

export function rememberRevoked(hashes: readonly string[]): void {
  const fresh = [...new Set(hashes.filter(validSha))];
  change((current) => {
    const known = new Set(current.revokedHashes);
    const added = fresh.filter((hash) => !known.has(hash));
    if (added.length === 0) {
      return current;
    }
    recompileThemes();
    return { ...current, revokedHashes: [...current.revokedHashes, ...added] };
  });
}

export function revocationCursor(who: string): string | null {
  return latest().cursors[who] ?? null;
}

export function passRevocations(who: string, cursor: string): void {
  if (!CURSOR.test(cursor)) {
    return;
  }
  change((current) => {
    const others = Object.entries(current.cursors).filter(([name]) => name !== who);
    return { ...current, cursors: Object.fromEntries([...others.slice(1 - CURSORS_KEPT), [who, cursor]]) };
  });
}

export function revokedHash(sha256: string): boolean {
  return get(marketRegistry).revokedHashes.includes(sha256);
}

export function wearsRevoked(kind: MarketClass, worn: readonly WornMod[]): boolean {
  const registry = get(marketRegistry);
  return worn.some((mod) => blockedFor(registry, kind, mod.id) !== null || (mod.sha256 !== null && registry.revokedHashes.includes(mod.sha256)));
}

export function heldRevoked(kind: MarketClass, localId: string, name: string, sha256: string | null): BlockEntry | null {
  const held = blockedFor(get(marketRegistry), kind, localId);
  if (held !== null || sha256 === null || !revokedHash(sha256)) {
    return held;
  }
  const entry: BlockEntry = { modId: "", name, reason: UNKNOWN_REASON, revokedAt: 0 };
  block(kind, localId, entry);
  return entry;
}
