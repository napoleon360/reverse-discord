import type { BackupPeer, BackupTrust, Identity, PublicJwk } from "./e2ee";
import type { PeerTrust } from "./secretGate";

type StoredIdentity = {
  userId: string;
  privateKey: CryptoKey;
  publicJwk: PublicJwk;
  keyId: string;
  savedAt: number;
};

type StoredPeer = {
  key: string;
  owner: string;
  peer: string;
  keyId: string;
  publicJwk: PublicJwk;
  seenAt: number;
};

type StoredTrust = {
  pair: string;
  owner: string;
  peer: string;
  keyId: string;
  verified: boolean;
  decidedAt: number;
};

export type KnownPeerKey = { keyId: string; publicJwk: PublicJwk };

const DATABASE = "rcord-e2ee";
const TRUST_DATABASE = "rcord-e2ee-trust";
const IDENTITIES = "identities";
const PEERS = "peers";
const TRUST = "trust";
const PEER_KEYS_KEPT = 8;

let opening: Promise<IDBDatabase> | null = null;
let trustOpening: Promise<IDBDatabase> | null = null;

function trustDatabase(): Promise<IDBDatabase> {
  if (trustOpening === null) {
    trustOpening = new Promise((resolve, reject) => {
      const request = indexedDB.open(TRUST_DATABASE, 1);
      request.onupgradeneeded = () => {
        if (!request.result.objectStoreNames.contains(TRUST)) {
          request.result.createObjectStore(TRUST, { keyPath: "pair" });
        }
      };
      request.onblocked = () => reject(new Error("Une autre fenêtre de rcord bloque le coffre de chiffrement : fermez-la puis rechargez."));
      request.onsuccess = () => {
        request.result.onversionchange = () => request.result.close();
        resolve(request.result);
      };
      request.onerror = () => reject(request.error ?? new Error("IndexedDB indisponible"));
    });
    trustOpening.catch(() => {
      trustOpening = null;
    });
  }
  return trustOpening;
}

function database(): Promise<IDBDatabase> {
  if (opening === null) {
    opening = new Promise((resolve, reject) => {
      const request = indexedDB.open(DATABASE, 1);
      request.onupgradeneeded = () => {
        const db = request.result;
        if (!db.objectStoreNames.contains(IDENTITIES)) {
          db.createObjectStore(IDENTITIES, { keyPath: "userId" });
        }
        if (!db.objectStoreNames.contains(PEERS)) {
          const peers = db.createObjectStore(PEERS, { keyPath: "key" });
          peers.createIndex("pair", ["owner", "peer"]);
        }
      };
      request.onsuccess = () => resolve(request.result);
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

export async function loadIdentity(userId: string): Promise<Identity | null> {
  const db = await database();
  const stored = (await settle(db.transaction(IDENTITIES).objectStore(IDENTITIES).get(userId))) as
    | StoredIdentity
    | undefined;
  if (stored === undefined) {
    return null;
  }
  return { privateKey: stored.privateKey, publicJwk: stored.publicJwk, keyId: stored.keyId };
}

export async function saveIdentity(userId: string, identity: Identity): Promise<void> {
  const db = await database();
  const record: StoredIdentity = {
    userId,
    privateKey: identity.privateKey,
    publicJwk: identity.publicJwk,
    keyId: identity.keyId,
    savedAt: Date.now(),
  };
  await settle(db.transaction(IDENTITIES, "readwrite").objectStore(IDENTITIES).put(record));
}

export async function peerKeys(owner: string, peer: string): Promise<KnownPeerKey[]> {
  const db = await database();
  const index = db.transaction(PEERS).objectStore(PEERS).index("pair");
  const stored = (await settle(index.getAll([owner, peer]))) as StoredPeer[];
  return stored
    .sort((left, right) => right.seenAt - left.seenAt)
    .map((entry) => ({ keyId: entry.keyId, publicJwk: entry.publicJwk }));
}

export async function rememberPeerKey(owner: string, peer: string, known: KnownPeerKey): Promise<void> {
  const db = await database();
  const store = db.transaction(PEERS, "readwrite").objectStore(PEERS);
  const record: StoredPeer = {
    key: `${owner}:${peer}:${known.keyId}`,
    owner,
    peer,
    keyId: known.keyId,
    publicJwk: known.publicJwk,
    seenAt: Date.now(),
  };
  await settle(store.put(record));
  const all = (await settle(store.index("pair").getAll([owner, peer]))) as StoredPeer[];
  const stale = all.sort((left, right) => right.seenAt - left.seenAt).slice(PEER_KEYS_KEPT);
  for (const entry of stale) {
    await settle(store.delete(entry.key));
  }
}

export async function peerTrust(owner: string, peer: string): Promise<PeerTrust | null> {
  const db = await trustDatabase();
  const stored = (await settle(db.transaction(TRUST).objectStore(TRUST).get(`${owner}:${peer}`))) as
    | StoredTrust
    | undefined;
  return stored === undefined ? null : { keyId: stored.keyId, verified: stored.verified };
}

export async function trustPeerKey(owner: string, peer: string, trust: PeerTrust): Promise<void> {
  const db = await trustDatabase();
  const record: StoredTrust = {
    pair: `${owner}:${peer}`,
    owner,
    peer,
    keyId: trust.keyId,
    verified: trust.verified,
    decidedAt: Date.now(),
  };
  await settle(db.transaction(TRUST, "readwrite").objectStore(TRUST).put(record));
}

export async function allPeerKeys(owner: string): Promise<BackupPeer[]> {
  const db = await database();
  const stored = (await settle(db.transaction(PEERS).objectStore(PEERS).getAll())) as StoredPeer[];
  return stored
    .filter((entry) => entry.owner === owner)
    .map((entry) => ({ peer: entry.peer, keyId: entry.keyId, publicJwk: entry.publicJwk, seenAt: entry.seenAt }));
}

export async function allTrust(owner: string): Promise<BackupTrust[]> {
  const db = await trustDatabase();
  const stored = (await settle(db.transaction(TRUST).objectStore(TRUST).getAll())) as StoredTrust[];
  return stored
    .filter((entry) => entry.owner === owner)
    .map((entry) => ({ peer: entry.peer, keyId: entry.keyId, verified: entry.verified, decidedAt: entry.decidedAt }));
}

export async function importPeerKey(owner: string, entry: BackupPeer): Promise<void> {
  const db = await database();
  const record: StoredPeer = {
    key: `${owner}:${entry.peer}:${entry.keyId}`,
    owner,
    peer: entry.peer,
    keyId: entry.keyId,
    publicJwk: entry.publicJwk,
    seenAt: entry.seenAt,
  };
  const store = db.transaction(PEERS, "readwrite").objectStore(PEERS);
  const existing = (await settle(store.get(record.key))) as StoredPeer | undefined;
  if (existing === undefined || existing.seenAt < record.seenAt) {
    await settle(store.put(record));
  }
}

export async function importTrust(owner: string, entry: BackupTrust): Promise<void> {
  const db = await trustDatabase();
  const record: StoredTrust = {
    pair: `${owner}:${entry.peer}`,
    owner,
    peer: entry.peer,
    keyId: entry.keyId,
    verified: entry.verified,
    decidedAt: entry.decidedAt,
  };
  await settle(db.transaction(TRUST, "readwrite").objectStore(TRUST).put(record));
}
