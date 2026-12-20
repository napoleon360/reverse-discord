import type { BackupPeer, BackupTrust, Identity, PublicJwk, SigningIdentity, WrappedIdentity } from "./e2ee";
import type { PeerTrust } from "./secretGate";

type StoredIdentity = {
  userId: string;
  privateKey: CryptoKey;
  publicJwk: PublicJwk;
  keyId: string;
  savedAt: number;
  signing?: SigningIdentity | null;
  wrapped?: WrappedIdentity | null;
};

export type LocalKeys = { identity: Identity; signing: SigningIdentity | null; wrapped: WrappedIdentity | null };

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
  signingKeyId?: string | null;
  devices?: string[];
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

export async function loadKeys(userId: string): Promise<LocalKeys | null> {
  const db = await database();
  const stored = (await settle(db.transaction(IDENTITIES).objectStore(IDENTITIES).get(userId))) as
    | StoredIdentity
    | undefined;
  if (stored === undefined) {
    return null;
  }
  return {
    identity: { privateKey: stored.privateKey, publicJwk: stored.publicJwk, keyId: stored.keyId },
    signing: stored.signing ?? null,
    wrapped: stored.wrapped ?? null,
  };
}

export async function saveKeys(userId: string, keys: LocalKeys): Promise<void> {
  const db = await database();
  const record: StoredIdentity = {
    userId,
    privateKey: keys.identity.privateKey,
    publicJwk: keys.identity.publicJwk,
    keyId: keys.identity.keyId,
    savedAt: Date.now(),
    signing: keys.signing,
    wrapped: keys.wrapped,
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
  return stored === undefined
    ? null
    : {
        keyId: stored.keyId,
        verified: stored.verified,
        signingKeyId: stored.signingKeyId ?? null,
        ...(stored.devices === undefined ? {} : { devices: stored.devices }),
      };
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
    signingKeyId: trust.signingKeyId ?? null,
    ...(trust.devices === undefined ? {} : { devices: trust.devices }),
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
    .map((entry) => ({
      peer: entry.peer,
      keyId: entry.keyId,
      verified: entry.verified,
      decidedAt: entry.decidedAt,
      ...(entry.signingKeyId === undefined || entry.signingKeyId === null ? {} : { signingKeyId: entry.signingKeyId }),
      ...(entry.devices === undefined ? {} : { devices: entry.devices }),
    }));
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
    signingKeyId: entry.signingKeyId ?? null,
    ...(entry.devices === undefined ? {} : { devices: entry.devices }),
  };
  await settle(db.transaction(TRUST, "readwrite").objectStore(TRUST).put(record));
}
