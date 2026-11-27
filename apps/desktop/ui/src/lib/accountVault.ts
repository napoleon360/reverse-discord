export type SavedAccount = {
  server: string;
  id: string;
  username: string;
  display_name: string | null;
  avatar_url: string | null;
  refresh: string | null;
  saved_at: number;
};

export const ACCOUNTS_MAX = 5;
export const VAULT_KEY = "rcord.accounts";
export const ACTIVE_KEY = "rcord.activeAccount";
export const ADDING_KEY = "rcord.addingAccount";

const DECIMAL = /^\d{1,20}$/;
const REFRESH = /^[0-9a-f]{64}$/i;

function readEntry(raw: unknown): SavedAccount | null {
  if (typeof raw !== "object" || raw === null) {
    return null;
  }
  const entry = raw as Record<string, unknown>;
  const { server, id, username } = entry;
  if (typeof server !== "string" || typeof id !== "string" || !DECIMAL.test(id) || typeof username !== "string" || username === "") {
    return null;
  }
  return {
    server,
    id,
    username,
    display_name: typeof entry.display_name === "string" ? entry.display_name : null,
    avatar_url: typeof entry.avatar_url === "string" ? entry.avatar_url : null,
    refresh: typeof entry.refresh === "string" && REFRESH.test(entry.refresh) ? entry.refresh : null,
    saved_at: typeof entry.saved_at === "number" && Number.isFinite(entry.saved_at) ? entry.saved_at : 0,
  };
}

export function readVault(raw: string | null): SavedAccount[] {
  if (raw === null) {
    return [];
  }
  try {
    const parsed: unknown = JSON.parse(raw);
    if (!Array.isArray(parsed)) {
      return [];
    }
    const kept: SavedAccount[] = [];
    for (const item of parsed) {
      const entry = readEntry(item);
      if (entry !== null && !kept.some((known) => isSame(known, entry.server, entry.id))) {
        kept.push(entry);
      }
    }
    return kept.slice(0, ACCOUNTS_MAX);
  } catch {
    return [];
  }
}

export function isSame(entry: SavedAccount, server: string, id: string): boolean {
  return entry.server === server && entry.id === id;
}

export function upsertAccount(list: readonly SavedAccount[], entry: SavedAccount): SavedAccount[] | null {
  const index = list.findIndex((known) => isSame(known, entry.server, entry.id));
  if (index >= 0) {
    return list.map((known, position) => (position === index ? { ...known, ...entry, saved_at: known.saved_at } : known));
  }
  if (list.length >= ACCOUNTS_MAX) {
    return null;
  }
  return [...list, entry];
}

export function removeAccount(list: readonly SavedAccount[], server: string, id: string): SavedAccount[] {
  return list.filter((known) => !isSame(known, server, id));
}

export function accountsOn(list: readonly SavedAccount[], server: string): SavedAccount[] {
  return list.filter((known) => known.server === server);
}

export function canAdd(list: readonly SavedAccount[], server: string, currentId: string | null): boolean {
  const saved = currentId !== null && list.some((known) => isSame(known, server, currentId));
  return list.length + (saved || currentId === null ? 0 : 1) < ACCOUNTS_MAX;
}
