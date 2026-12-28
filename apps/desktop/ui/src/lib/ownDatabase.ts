import { lookOpen, lookOwner, ownName } from "./look";

export type OwnDatabase = "rcord-studio" | "rcord-mods" | "rcord-plugins" | "rcord-camera";

export const OWN_DATABASES: readonly OwnDatabase[] = ["rcord-studio", "rcord-mods", "rcord-plugins", "rcord-camera"];
export const STORE_WAIT_MS = 8_000;

const REFUSED = "La base locale de ce compte est inaccessible.";

export class SlowStore extends Error {}

export type StoreShape = readonly (readonly [string, string | null])[];

export function namesIn(storage: Storage): string[] {
  return Array.from({ length: storage.length }, (_, index) => storage.key(index)).filter((key): key is string => key !== null);
}

export function openNamed(name: string, version: number | undefined, prepare: (request: IDBOpenDBRequest, event: IDBVersionChangeEvent) => void): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    const request = version === undefined ? indexedDB.open(name) : indexedDB.open(name, version);
    let late = false;
    const timer = setTimeout(() => {
      late = true;
      reject(new SlowStore(REFUSED));
    }, STORE_WAIT_MS);
    request.onupgradeneeded = (event) => prepare(request, event);
    request.onsuccess = () => {
      clearTimeout(timer);
      if (late) {
        request.result.close();
      } else {
        resolve(request.result);
      }
    };
    request.onerror = () => {
      clearTimeout(timer);
      reject(request.error ?? new Error(REFUSED));
    };
  });
}

export function openShaped(name: string, stores: StoreShape): Promise<IDBDatabase> {
  return openNamed(name, 1, ({ result }) => {
    for (const [store, keyPath] of stores) {
      if (!result.objectStoreNames.contains(store)) {
        if (keyPath === null) {
          result.createObjectStore(store);
        } else {
          result.createObjectStore(store, { keyPath });
        }
      }
    }
  });
}

export function openOwn(name: OwnDatabase, stores: StoreShape, at = lookOwner()): Promise<IDBDatabase> {
  if (at === null || !lookOpen(at)) {
    return Promise.reject(new Error(REFUSED));
  }
  return openShaped(ownName(name, at), stores);
}
