export const DRAFTS_STORAGE_PREFIX = "rcord.drafts.";
export const DRAFTS_MAX = 100;
export const DRAFT_MAX_CHARS = 4000;

export type DraftBook = Record<string, { text: string; at: number }>;

export type DraftStore = Pick<Storage, "getItem" | "setItem" | "removeItem">;

function storage(): DraftStore | null {
  try {
    return typeof localStorage === "undefined" ? null : localStorage;
  } catch {
    return null;
  }
}

function keyOf(userId: string): string {
  return `${DRAFTS_STORAGE_PREFIX}${userId}`;
}

export function readBook(raw: string | null): DraftBook {
  if (raw === null) {
    return {};
  }
  try {
    const parsed: unknown = JSON.parse(raw);
    if (typeof parsed !== "object" || parsed === null) {
      return {};
    }
    const book: DraftBook = {};
    for (const [key, value] of Object.entries(parsed)) {
      const entry = value as { text?: unknown; at?: unknown };
      if (typeof entry?.text === "string" && typeof entry.at === "number" && entry.text !== "") {
        book[key] = { text: entry.text.slice(0, DRAFT_MAX_CHARS), at: entry.at };
      }
    }
    return book;
  } catch {
    return {};
  }
}

export function withDraft(book: DraftBook, key: string, text: string, at: number): DraftBook {
  const next: DraftBook = { ...book };
  if (text.trim() === "") {
    delete next[key];
    return next;
  }
  next[key] = { text: text.slice(0, DRAFT_MAX_CHARS), at };
  const keys = Object.keys(next);
  if (keys.length > DRAFTS_MAX) {
    keys
      .sort((left, right) => next[left].at - next[right].at)
      .slice(0, keys.length - DRAFTS_MAX)
      .forEach((stale) => delete next[stale]);
  }
  return next;
}

export function loadDraft(userId: string, key: string, store: DraftStore | null = storage()): string {
  try {
    return readBook(store?.getItem(keyOf(userId)) ?? null)[key]?.text ?? "";
  } catch {
    return "";
  }
}

export function saveDraft(
  userId: string,
  key: string,
  text: string,
  store: DraftStore | null = storage(),
): void {
  if (store === null) {
    return;
  }
  try {
    const book = withDraft(readBook(store.getItem(keyOf(userId))), key, text, Date.now());
    if (Object.keys(book).length === 0) {
      store.removeItem(keyOf(userId));
    } else {
      store.setItem(keyOf(userId), JSON.stringify(book));
    }
  } catch {
    return;
  }
}
