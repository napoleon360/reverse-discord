import type { RatchetSession } from "./e2ee";
import { settle, storageRefused, writeTogether } from "./idbWrite";
import type { ListFloor, OpenedRecord, OwnDeviceRecord, StoredPrekey, V3Store } from "./secretEngine";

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
      request.onerror = () => reject(storageRefused(request.error));
    });
    opening.catch(() => {
      opening = null;
    });
  }
  return opening;
}

async function read<T>(name: string, key: IDBValidKey): Promise<T | undefined> {
  const db = await database();
  return (await settle(db.transaction(name).objectStore(name).get(key))) as T | undefined;
}

export const browserStore: V3Store = {
  async device(userId) {
    return (await read<OwnDeviceRecord>(DEVICES, userId)) ?? null;
  },
  async saveDevice(record) {
    await writeTogether(await database(), [DEVICES], "strict", (transaction) => {
      transaction.objectStore(DEVICES).put(record);
    });
  },
  async replaceDevice(record) {
    await writeTogether(await database(), [DEVICES, PREKEYS, SESSIONS], "strict", async (transaction) => {
      for (const name of [PREKEYS, SESSIONS]) {
        const store = transaction.objectStore(name);
        for (const key of await settle(store.index("owner").getAllKeys(record.userId))) {
          store.delete(key);
        }
      }
      transaction.objectStore(DEVICES).put(record);
    });
  },
  async prekeys(userId) {
    const db = await database();
    const rows = (await settle(db.transaction(PREKEYS).objectStore(PREKEYS).index("owner").getAll(userId))) as PrekeyRow[];
    return rows.map((row) => ({ kind: row.kind, id: row.id, pair: row.pair, createdAt: row.createdAt }));
  },
  async sessions(userId, peerUser, peerDevice) {
    return (await read<SessionRow>(SESSIONS, `${userId}:${peerUser}:${peerDevice}`))?.sessions ?? [];
  },
  async sessionDevices(userId, peerUser) {
    const db = await database();
    const rows = (await settle(db.transaction(SESSIONS).objectStore(SESSIONS).index("pair").getAll([userId, peerUser]))) as SessionRow[];
    return rows.map((row) => row.device);
  },
  async opened(userId, key) {
    return (await read<KeyedRow<OpenedRecord>>(OPENED, `${userId}:${key}`))?.value ?? null;
  },
  async purgeOpened(userId, nowSecs) {
    return writeTogether(await database(), [OPENED], "default", async (transaction) => {
      const store = transaction.objectStore(OPENED);
      const rows = (await settle(store.index("owner").getAll(userId))) as KeyedRow<OpenedRecord>[];
      const stale = rows.filter((row) => row.value.expiresAt !== null && row.value.expiresAt <= nowSecs);
      for (const row of stale) {
        store.delete(row.key);
      }
      return stale.length;
    });
  },
  async replay(userId, digest) {
    return (await read<KeyedRow<string>>(REPLAYS, `${userId}:${digest}`))?.value ?? null;
  },
  async raiseFloor(userId, peer, floor) {
    return writeTogether(await database(), [FLOORS], "default", async (transaction) => {
      const store = transaction.objectStore(FLOORS);
      const key = `${userId}:${peer}`;
      const known = ((await settle(store.get(key))) as KeyedRow<ListFloor> | undefined)?.value.version ?? null;
      if (known === null || floor.version > known) {
        const row: KeyedRow<ListFloor> = { key, owner: userId, value: floor };
        store.put(row);
      }
      return known === null || floor.version >= known;
    });
  },
  async commit(userId, change, flushed = false) {
    await writeTogether(await database(), [SESSIONS, PREKEYS, REPLAYS, OPENED], flushed ? "strict" : "default", (transaction) => {
      const sessions = transaction.objectStore(SESSIONS);
      for (const { peerUser, peerDevice, kept } of change.sessions ?? []) {
        const key = `${userId}:${peerUser}:${peerDevice}`;
        if (kept.length === 0) {
          sessions.delete(key);
        } else {
          const row: SessionRow = { key, owner: userId, peer: peerUser, device: peerDevice, sessions: kept };
          sessions.put(row);
        }
      }
      const prekeys = transaction.objectStore(PREKEYS);
      for (const prekey of change.newPrekeys ?? []) {
        const row: PrekeyRow = { ...prekey, key: `${userId}:${prekey.kind}:${prekey.id}`, owner: userId };
        prekeys.add(row);
      }
      for (const { kind, id } of change.erasedPrekeys ?? []) {
        prekeys.delete(`${userId}:${kind}:${id}`);
      }
      if (change.replay !== undefined) {
        const row: KeyedRow<string> = { key: `${userId}:${change.replay.digest}`, owner: userId, value: change.replay.messageId };
        transaction.objectStore(REPLAYS).put(row);
      }
      const opened = transaction.objectStore(OPENED);
      for (const { key, record } of change.opened ?? []) {
        const row: KeyedRow<OpenedRecord> = { key: `${userId}:${key}`, owner: userId, value: record };
        opened.put(row);
      }
      for (const key of change.forgotten ?? []) {
        opened.delete(`${userId}:${key}`);
      }
    });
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
