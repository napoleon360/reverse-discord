import type { RatchetSession } from "../../src/lib/e2ee.ts";
import type { ListFloor, OpenedRecord, OwnDeviceRecord, StoredPrekey, V3Store } from "./secretEngineBefore.ts";

type PrekeyRow = StoredPrekey & { key: string; owner: string };
type SessionRow = { key: string; owner: string; peer: string; device: string; sessions: RatchetSession[] };
type KeyedRow<T> = { key: string; owner: string; value: T };

const DATABASE = "rcord-e2ee-v3";
const DEVICES = "devices";
const PREKEYS = "prekeys";
const SESSIONS = "sessions";
const OPENED = "opened";
const REPLAYS = "replays";
const FLOORS = "floors";

let opening: Promise<IDBDatabase> | null = null;

function database(): Promise<IDBDatabase> {
  if (opening === null) {
    opening = new Promise((resolve, reject) => {
      const request = indexedDB.open(DATABASE, 1);
      request.onupgradeneeded = () => {
        const db = request.result;
        if (!db.objectStoreNames.contains(DEVICES)) {
          db.createObjectStore(DEVICES, { keyPath: "userId" });
        }
        if (!db.objectStoreNames.contains(PREKEYS)) {
          db.createObjectStore(PREKEYS, { keyPath: "key" }).createIndex("owner", "owner");
        }
        if (!db.objectStoreNames.contains(SESSIONS)) {
          const sessions = db.createObjectStore(SESSIONS, { keyPath: "key" });
          sessions.createIndex("pair", ["owner", "peer"]);
          sessions.createIndex("owner", "owner");
        }
        for (const name of [OPENED, REPLAYS, FLOORS]) {
          if (!db.objectStoreNames.contains(name)) {
            db.createObjectStore(name, { keyPath: "key" }).createIndex("owner", "owner");
          }
        }
      };
      request.onblocked = () => reject(new Error("Une autre fenêtre de rcord bloque le coffre de chiffrement : fermez-la puis rechargez."));
      request.onsuccess = () => {
        request.result.onversionchange = () => request.result.close();
        resolve(request.result);
      };
      request.onerror = () => reject(request.error ?? new Error("IndexedDB indisponible"));
    });
    opening.catch(() => {
      opening = null;
    });
  }
  return opening;
}

function settle<T>(request: IDBRequest<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error ?? new Error("IndexedDB a refusé l'opération"));
  });
}

function finished(transaction: IDBTransaction): Promise<void> {
  return new Promise((resolve, reject) => {
    transaction.oncomplete = () => resolve();
    transaction.onerror = () => reject(transaction.error ?? new Error("IndexedDB a refusé l'opération"));
    transaction.onabort = () => reject(transaction.error ?? new Error("IndexedDB a annulé l'opération"));
  });
}

async function read<T>(name: string, key: IDBValidKey): Promise<T | undefined> {
  const db = await database();
  return (await settle(db.transaction(name).objectStore(name).get(key))) as T | undefined;
}

async function write(name: string, value: unknown): Promise<void> {
  const db = await database();
  const transaction = db.transaction(name, "readwrite");
  transaction.objectStore(name).put(value);
  await finished(transaction);
}

async function remove(name: string, key: IDBValidKey): Promise<void> {
  const db = await database();
  const transaction = db.transaction(name, "readwrite");
  transaction.objectStore(name).delete(key);
  await finished(transaction);
}

async function ownedKeys(name: string, owner: string): Promise<IDBValidKey[]> {
  const db = await database();
  return settle(db.transaction(name).objectStore(name).index("owner").getAllKeys(owner));
}

export const browserStore: V3Store = {
  async device(userId) {
    return (await read<OwnDeviceRecord>(DEVICES, userId)) ?? null;
  },
  async saveDevice(record) {
    await write(DEVICES, record);
  },
  async reset(userId) {
    const prekeys = await ownedKeys(PREKEYS, userId);
    const sessions = await ownedKeys(SESSIONS, userId);
    const db = await database();
    const transaction = db.transaction([DEVICES, PREKEYS, SESSIONS], "readwrite");
    transaction.objectStore(DEVICES).delete(userId);
    for (const key of prekeys) {
      transaction.objectStore(PREKEYS).delete(key);
    }
    for (const key of sessions) {
      transaction.objectStore(SESSIONS).delete(key);
    }
    await finished(transaction);
  },
  async prekeys(userId) {
    const db = await database();
    const rows = (await settle(db.transaction(PREKEYS).objectStore(PREKEYS).index("owner").getAll(userId))) as PrekeyRow[];
    return rows.map((row) => ({ kind: row.kind, id: row.id, pair: row.pair, createdAt: row.createdAt }));
  },
  async savePrekeys(userId, prekeys) {
    const db = await database();
    const transaction = db.transaction(PREKEYS, "readwrite");
    const store = transaction.objectStore(PREKEYS);
    for (const prekey of prekeys) {
      const row: PrekeyRow = { ...prekey, key: `${userId}:${prekey.kind}:${prekey.id}`, owner: userId };
      store.put(row);
    }
    await finished(transaction);
  },
  async dropPrekey(userId, kind, id) {
    await remove(PREKEYS, `${userId}:${kind}:${id}`);
  },
  async sessions(userId, peerUser, peerDevice) {
    return (await read<SessionRow>(SESSIONS, `${userId}:${peerUser}:${peerDevice}`))?.sessions ?? [];
  },
  async saveSessions(userId, peerUser, peerDevice, sessions) {
    const key = `${userId}:${peerUser}:${peerDevice}`;
    if (sessions.length === 0) {
      await remove(SESSIONS, key);
      return;
    }
    const row: SessionRow = { key, owner: userId, peer: peerUser, device: peerDevice, sessions };
    await write(SESSIONS, row);
  },
  async sessionDevices(userId, peerUser) {
    const db = await database();
    const rows = (await settle(db.transaction(SESSIONS).objectStore(SESSIONS).index("pair").getAll([userId, peerUser]))) as SessionRow[];
    return rows.map((row) => row.device);
  },
  async opened(userId, key) {
    return (await read<KeyedRow<OpenedRecord>>(OPENED, `${userId}:${key}`))?.value ?? null;
  },
  async saveOpened(userId, key, record) {
    const row: KeyedRow<OpenedRecord> = { key: `${userId}:${key}`, owner: userId, value: record };
    await write(OPENED, row);
  },
  async forgetOpened(userId, key) {
    await remove(OPENED, `${userId}:${key}`);
  },
  async purgeOpened(userId, nowSecs) {
    const db = await database();
    const rows = (await settle(db.transaction(OPENED).objectStore(OPENED).index("owner").getAll(userId))) as KeyedRow<OpenedRecord>[];
    const stale = rows.filter((row) => row.value.expiresAt !== null && row.value.expiresAt <= nowSecs);
    if (stale.length === 0) {
      return 0;
    }
    const transaction = db.transaction(OPENED, "readwrite");
    for (const row of stale) {
      transaction.objectStore(OPENED).delete(row.key);
    }
    await finished(transaction);
    return stale.length;
  },
  async replay(userId, digest) {
    return (await read<KeyedRow<string>>(REPLAYS, `${userId}:${digest}`))?.value ?? null;
  },
  async saveReplay(userId, digest, messageId) {
    const row: KeyedRow<string> = { key: `${userId}:${digest}`, owner: userId, value: messageId };
    await write(REPLAYS, row);
  },
  async floor(userId, peer) {
    return (await read<KeyedRow<ListFloor>>(FLOORS, `${userId}:${peer}`))?.value ?? null;
  },
  async saveFloor(userId, peer, floor) {
    const row: KeyedRow<ListFloor> = { key: `${userId}:${peer}`, owner: userId, value: floor };
    await write(FLOORS, row);
  },
};

export function browserLock(userId: string): <T>(task: () => Promise<T>) => Promise<T> {
  const name = `rcord-e2ee-v3:${userId}`;
  let chain: Promise<unknown> = Promise.resolve();
  return <T>(task: () => Promise<T>): Promise<T> => {
    const locks = (globalThis.navigator as Navigator | undefined)?.locks;
    if (locks !== undefined) {
      return locks.request(name, task) as Promise<T>;
    }
    const next = chain.then(task, task);
    chain = next.catch(() => undefined);
    return next;
  };
}
