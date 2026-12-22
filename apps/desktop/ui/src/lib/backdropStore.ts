import { BACKDROP_KEY, readBackdrop } from "./cameraMask";

const DATABASE = "rcord-camera";
const STORE = "backdrops";
const PERSONAL = "personal";

function request<T>(pending: IDBRequest<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    pending.onsuccess = () => resolve(pending.result);
    pending.onerror = () => reject(pending.error ?? new Error("indexeddb"));
  });
}

function openDatabase(): Promise<IDBDatabase | null> {
  if (typeof indexedDB === "undefined") {
    return Promise.resolve(null);
  }
  return new Promise((resolve) => {
    let opened: IDBOpenDBRequest;
    try {
      opened = indexedDB.open(DATABASE, 1);
    } catch {
      resolve(null);
      return;
    }
    opened.onupgradeneeded = () => {
      if (!opened.result.objectStoreNames.contains(STORE)) {
        opened.result.createObjectStore(STORE);
      }
    };
    opened.onsuccess = () => resolve(opened.result);
    opened.onerror = () => resolve(null);
    opened.onblocked = () => resolve(null);
  });
}

async function withStore<T>(mode: IDBTransactionMode, act: (store: IDBObjectStore) => IDBRequest<T>): Promise<T | null> {
  const database = await openDatabase();
  if (database === null) {
    return null;
  }
  try {
    const transaction = database.transaction(STORE, mode);
    const ended = new Promise<void>((resolve, reject) => {
      transaction.oncomplete = () => resolve();
      transaction.onabort = () => reject(transaction.error ?? new Error("indexeddb"));
    });
    const [result] = await Promise.all([request(act(transaction.objectStore(STORE))), ended]);
    return result;
  } catch {
    return null;
  } finally {
    database.close();
  }
}

function legacy(): string | null {
  try {
    return readBackdrop(localStorage.getItem(BACKDROP_KEY));
  } catch {
    return null;
  }
}

function forgetLegacy(): void {
  try {
    localStorage.removeItem(BACKDROP_KEY);
  } catch {
    return;
  }
}

export async function loadPersonalBackdrop(): Promise<string | null> {
  const stored = await withStore("readonly", (store) => store.get(PERSONAL) as IDBRequest<unknown>);
  const kept = typeof stored === "string" ? readBackdrop(stored) : null;
  if (kept !== null) {
    return kept;
  }
  const old = legacy();
  if (old !== null && (await savePersonalBackdrop(old))) {
    forgetLegacy();
  }
  return old;
}

export async function savePersonalBackdrop(dataUrl: string): Promise<boolean> {
  if (readBackdrop(dataUrl) === null) {
    return false;
  }
  const saved = await withStore("readwrite", (store) => store.put(dataUrl, PERSONAL));
  return saved !== null;
}

export async function clearPersonalBackdrop(): Promise<boolean> {
  forgetLegacy();
  const cleared = await withStore("readwrite", (store) => store.delete(PERSONAL));
  return cleared !== null || (await loadPersonalBackdrop()) === null;
}
