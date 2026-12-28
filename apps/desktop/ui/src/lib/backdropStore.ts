import { BACKDROP_KEY, readBackdrop } from "./cameraMask";
import { readOwn, writeOwn } from "./look";
import { openOwn } from "./ownDatabase";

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
  return openOwn("rcord-camera", [[STORE, null]]).catch(() => null);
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

export async function loadPersonalBackdrop(): Promise<string | null> {
  const stored = await withStore("readonly", (store) => store.get(PERSONAL) as IDBRequest<unknown>);
  const kept = typeof stored === "string" ? readBackdrop(stored) : null;
  if (kept !== null) {
    return kept;
  }
  const old = readBackdrop(readOwn(BACKDROP_KEY));
  if (old !== null && (await savePersonalBackdrop(old))) {
    writeOwn(BACKDROP_KEY, null);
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
  writeOwn(BACKDROP_KEY, null);
  const cleared = await withStore("readwrite", (store) => store.delete(PERSONAL));
  return cleared !== null || (await loadPersonalBackdrop()) === null;
}
