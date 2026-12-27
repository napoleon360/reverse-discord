import type { Id } from "./api";

export const LEASES_KEY = "rcord.transfers.live";
export const LEASE_MS = 90_000;
export const LEASE_RENEW_MS = 20_000;
export const LEASE_POLL_MS = 5_000;

const PREFIX = "rcord-transfer:";

const mine = new Map<Id, () => void>();
const watched = new Set<Id>();
const leaving = new Map<Id, Promise<unknown>>();
let renewal: ReturnType<typeof setInterval> | null = null;

function lockManager(): LockManager | null {
  return (navigator.locks as LockManager | undefined) ?? null;
}

function leases(): Record<string, number> {
  try {
    const parsed: unknown = JSON.parse(localStorage.getItem(LEASES_KEY) ?? "{}");
    const entries = typeof parsed === "object" && parsed !== null ? Object.entries(parsed) : [];
    const now = Date.now();
    return Object.fromEntries(entries.filter(([, until]) => typeof until === "number" && until > now && until <= now + LEASE_MS)) as Record<string, number>;
  } catch {
    return {};
  }
}

function writeLeases(next: Record<string, number>): void {
  try {
    if (Object.keys(next).length === 0) {
      localStorage.removeItem(LEASES_KEY);
    } else {
      localStorage.setItem(LEASES_KEY, JSON.stringify(next));
    }
  } catch {
    return;
  }
}

function renew(): void {
  const until = Date.now() + LEASE_MS;
  writeLeases({ ...leases(), ...Object.fromEntries([...mine.keys()].map((id) => [id, until])) });
}

function dropLeases(ids: Iterable<Id>): void {
  const next = leases();
  for (const id of ids) {
    delete next[id];
  }
  writeLeases(next);
}

function leave(): void {
  dropLeases(mine.keys());
}

function lease(id: Id): boolean {
  if (leases()[id] !== undefined) {
    return false;
  }
  mine.set(id, () => dropLeases([id]));
  renew();
  if (renewal === null) {
    renewal = setInterval(renew, LEASE_RENEW_MS);
    window.addEventListener("pagehide", leave);
    window.addEventListener("pageshow", renew);
  }
  return true;
}

export async function holdTransfer(id: Id): Promise<boolean> {
  if (mine.has(id)) {
    return true;
  }
  const locks = lockManager();
  if (locks === null) {
    return lease(id);
  }
  await leaving.get(id);
  return new Promise<boolean>((resolve) => {
    const held = locks
      .request(`${PREFIX}${id}`, { ifAvailable: true }, (lock) => {
        if (lock === null) {
          resolve(false);
          return undefined;
        }
        return new Promise<void>((free) => {
          mine.set(id, () => {
            leaving.set(id, held);
            free();
          });
          resolve(true);
        });
      })
      .catch(() => resolve(lease(id)))
      .finally(() => leaving.delete(id));
  });
}

export function letTransferGo(id: Id): void {
  const free = mine.get(id);
  mine.delete(id);
  free?.();
  if (mine.size === 0 && renewal !== null) {
    clearInterval(renewal);
    renewal = null;
    window.removeEventListener("pagehide", leave);
    window.removeEventListener("pageshow", renew);
  }
}

export function letAllTransfersGo(): void {
  for (const id of [...mine.keys()]) {
    letTransferGo(id);
  }
}

export async function heldElsewhere(): Promise<Set<Id>> {
  const held = Object.keys(leases());
  const snapshot = await lockManager()
    ?.query()
    .catch(() => null);
  for (const lock of snapshot?.held ?? []) {
    if (lock.mode === "exclusive" && lock.name?.startsWith(PREFIX)) {
      held.push(lock.name.slice(PREFIX.length));
    }
  }
  return new Set(held.filter((id) => !mine.has(id)));
}

function leaseEnd(id: Id): Promise<void> {
  return new Promise((done) => {
    const look = (): void => {
      if (leases()[id] === undefined) {
        clearInterval(timer);
        window.removeEventListener("storage", look);
        done();
      }
    };
    const timer = setInterval(look, LEASE_POLL_MS);
    window.addEventListener("storage", look);
    look();
  });
}

export function whenTransferFree(id: Id, then: () => void): void {
  if (watched.has(id)) {
    return;
  }
  watched.add(id);
  const locks = lockManager();
  const free = locks === null ? leaseEnd(id) : locks.request(`${PREFIX}${id}`, { mode: "shared" }, () => undefined).catch(() => leaseEnd(id));
  void free.then(() => {
    watched.delete(id);
    then();
  });
}
