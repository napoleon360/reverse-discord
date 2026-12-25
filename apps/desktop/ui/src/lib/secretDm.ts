import { get, writable } from "svelte/store";
import { ApiError, SEALED_FILE_NAME, UPLOAD_MAX_BYTES, UnreachableError, absoluteUrl, request, uploadFile } from "./api";
import type { Attachment, DmChannel, DmMessage, Id, SealedPayload, SendOptions, UploadHandle } from "./api";
import { saveBlob } from "./download";
import { SEALED_BROKEN, SealedReader, sealedLength } from "./chunkCrypto";
import * as kit from "./e2ee";
import {
  PLAINTEXT_MAX_CHARS,
  SECRET_FILE_TAG_BYTES,
  SECRET_TYPE_MAX_CHARS,
  associatedData,
  changeIdentityPassphrase,
  createIdentityKeys,
  decodeBase64url,
  deriveConversationKey,
  deviceFingerprint,
  envelopeData,
  exportKeyring,
  fieldText,
  identitySafetyCode,
  importKeyring,
  importRecovery,
  inlineMedia,
  keyIdOf,
  openFile,
  openText,
  privateJwkOf,
  publicJwkOf,
  readBackupFile,
  readEnvelope,
  readSealedV3,
  safeFileName,
  safetyCode,
  sealFile,
  sealIdentity,
  unwrapIdentity,
  upgradeIdentity,
  wrapIdentity,
} from "./e2ee";
import type {
  DeviceList,
  Identity,
  IdentitySecrets,
  PrekeyBundle,
  PrivateJwk,
  PublicJwk,
  SafetyCode,
  SecretFile,
  SignedDeviceList,
  SigningIdentity,
} from "./e2ee";
import {
  allPeerKeys,
  allTrust,
  importPeerKeys,
  importTrust,
  loadKeys,
  peerKeys,
  peerTrust,
  rememberPeerKey,
  saveKeys,
  trustPeerKey,
} from "./e2eeVault";
import type { LocalKeys } from "./e2eeVault";
import {
  DeviceLimitError,
  DeviceRevokedError,
  doubtSent,
  dropSent,
  forgetMessages,
  maintainPrekeys,
  openV3,
  ownList,
  pruneSessions,
  recordSent,
  removeDevice,
  sealV3,
  setUpDevice,
  verifiedList,
} from "./secretEngine";
import type { Engine, OwnDeviceRecord, PrekeyUpload, ServerList, ServerStock, V3Api } from "./secretEngine";
import { browserLock, browserStore } from "./secretStore";
import { onDispatch } from "./panels";
import {
  adoptedTrust,
  describeV3,
  deviceAlert,
  deviceChanges,
  identityChanged,
  secretSendBlock,
  v3Placeholder,
} from "./secretGate";
import type { PeerTrust, SecretVaultStatus } from "./secretGate";
import { app, uploadLimit } from "./store";
import { adoptDirectMessage, showDmChannel } from "./dmActions";
import type { UploadOutcome, UploadTask } from "./store";
import { displayName, formatBytes } from "./format";

export type VaultStatus = SecretVaultStatus;

export type DeviceView = { id: string; fingerprint: string; addedAt: number; current: boolean; fresh: boolean };

export type SecretState = {
  status: VaultStatus;
  keyId: string | null;
  signingKeyId: string | null;
  deviceId: string | null;
  protectedKeys: boolean;
  devices: DeviceView[];
  error: string | null;
  changed: Record<Id, boolean>;
  verified: Record<Id, boolean>;
  forward: Record<Id, boolean>;
  deviceAlerts: Record<Id, string | null>;
  peerDevices: Record<Id, DeviceView[]>;
};

export type OpenedFile = { url: string; inline: string | null; release: () => void };

export type RestoreOutcome = { error: string | null; peers: number; trusted: number };

type ServerKey = {
  user_id: Id;
  public_key_jwk: PublicJwk;
  key_id: string;
  updated_at: number;
  signing_key_jwk?: PublicJwk;
  signing_key_id?: string;
};

type PeerKey = { keyId: string; publicJwk: PublicJwk; signingJwk: PublicJwk | null; signingKeyId: string | null };

type Opened = { text: string; files: SecretFile[] };

type BlobEntry = { url: string; inline: string | null; count: number };

export const UNREADABLE = "🔒 Message illisible : clé inconnue ou contenu altéré.";
export const DECRYPTING = "🔒 Déchiffrement…";
export const UNSAVED = "🔒 Message reçu, mais cet appareil n'a pas pu l'enregistrer. Libérez de l'espace de stockage : rcord réessaie tout seul.";
export const WAITING = "🔒 Message en attente : les clés n'ont pas pu être vérifiées. rcord réessaie tout seul.";
export const SENT_UNSURE = "Connexion perdue pendant l'envoi : le message est peut-être parti. Regardez s'il apparaît dans la conversation avant de le renvoyer.";

const RETRY_FIRST_MS = 5_000;
const RETRY_MAX_MS = 300_000;

export const secretState = writable<SecretState>({
  status: "loading",
  keyId: null,
  signingKeyId: null,
  deviceId: null,
  protectedKeys: false,
  devices: [],
  error: null,
  changed: {},
  verified: {},
  forward: {},
  deviceAlerts: {},
  peerDevices: {},
});
export const plaintexts = writable<Record<Id, string | null>>({});
export const secretFiles = writable<Record<Id, SecretFile[]>>({});

let keys: LocalKeys | null = null;
let device: OwnDeviceRecord | null = null;
let owner: Id | null = null;
let preparing: Promise<VaultStatus> | null = null;
let engineCache: Engine | null = null;
const conversationKeys = new Map<string, Promise<CryptoKey>>();
const currentPeerKeys = new Map<Id, Promise<PeerKey | null>>();
const peerLists = new Map<Id, Promise<DeviceList | null>>();
const safetyCodes = new Map<string, Promise<SafetyCode>>();
const attempted = new Set<Id>();
const failedV3 = new Set<Id>();
const postponed = new Set<Id>();
const deleted = new Set<Id>();
const unreachable = new Set<Id>();
let displayed: { channel: DmChannel; messages: DmMessage[] } | null = null;
let retryTimer: ReturnType<typeof setTimeout> | null = null;
let retryDelay = RETRY_FIRST_MS;
const sealedUploads = new Map<Id, Omit<SecretFile, "id">>();
const blobs = new Map<string, Promise<BlobEntry>>();

const v3Api: V3Api = {
  ownList: () => optional(request<ServerList | null>("GET", "/users/@me/e2ee-devices")),
  peerList: (userId) => optional(request<ServerList | null>("GET", `/users/${userId}/e2ee-devices`)),
  publishList: (signed: SignedDeviceList) => request<ServerList>("PUT", "/users/@me/e2ee-devices", signed),
  stock: (deviceId) => optional(request<ServerStock>("GET", `/users/@me/e2ee-devices/${deviceId}/prekeys`)),
  publishPrekeys: (deviceId, body: PrekeyUpload) => request<ServerStock>("PUT", `/users/@me/e2ee-devices/${deviceId}/prekeys`, body),
  claim: (userId, deviceIds) =>
    request<{ bundles: PrekeyBundle[]; missing: string[] }>("POST", `/users/${userId}/e2ee-bundles`, { device_ids: deviceIds }),
};

async function optional<T>(pending: Promise<T | null>): Promise<T | null> {
  try {
    return await pending;
  } catch (failure) {
    if (failure instanceof ApiError && failure.status === 404) {
      return null;
    }
    throw failure;
  }
}

function engineFor(user: Id): Engine {
  if (engineCache === null || engineCache.userId !== user) {
    engineCache = { kit, store: browserStore, api: v3Api, userId: user, lock: browserLock(user), now: () => Date.now() };
  }
  return engineCache;
}

function patchState(change: Partial<SecretState>): void {
  secretState.update((state) => ({ ...state, ...change }));
}

function describe(failure: unknown): string {
  if (failure instanceof ApiError && failure.status === 413) {
    return "Fichier trop volumineux pour l'instance ou pour votre quota.";
  }
  if (failure instanceof ApiError && failure.status === 429) {
    return "Trop de demandes de clés en peu de temps : patientez quelques minutes puis réessayez.";
  }
  return failure instanceof Error ? failure.message : "Opération impossible.";
}

function selfId(): Id | null {
  return get(app).user?.id ?? null;
}

function deviceViews(list: DeviceList, current: string | null, known: string[] | undefined): DeviceView[] {
  return list.devices.map((entry) => ({
    id: entry.id,
    fingerprint: deviceFingerprint(entry.id),
    addedAt: entry.added_at,
    current: entry.id === current,
    fresh: known !== undefined && !known.includes(entry.id),
  }));
}

async function serverKey(path: string): Promise<ServerKey | null> {
  const key = await optional(request<ServerKey | null>("GET", path));
  if (key === null) {
    return null;
  }
  const jwk = publicJwkOf(key.public_key_jwk);
  if (jwk === null) {
    return null;
  }
  const signing = key.signing_key_jwk === undefined ? null : publicJwkOf(key.signing_key_jwk);
  return signing === null
    ? { user_id: key.user_id, public_key_jwk: jwk, key_id: key.key_id, updated_at: key.updated_at }
    : { ...key, public_key_jwk: jwk, signing_key_jwk: signing };
}

async function publish(local: LocalKeys): Promise<void> {
  await request<ServerKey>("PUT", "/users/@me/e2ee-key", {
    public_key_jwk: local.identity.publicJwk,
    ...(local.signing === null ? {} : { signing_key_jwk: local.signing.publicJwk }),
  });
}

function revokeBlobs(): void {
  for (const pending of blobs.values()) {
    void pending.then((entry) => URL.revokeObjectURL(entry.url)).catch(() => undefined);
  }
  blobs.clear();
}

function resetCaches(): void {
  conversationKeys.clear();
  currentPeerKeys.clear();
  peerLists.clear();
  safetyCodes.clear();
  attempted.clear();
  failedV3.clear();
  postponed.clear();
  deleted.clear();
  unreachable.clear();
  retryDelay = RETRY_FIRST_MS;
  sealedUploads.clear();
  revokeBlobs();
  plaintexts.set({});
  secretFiles.set({});
  patchState({ forward: {}, deviceAlerts: {}, peerDevices: {} });
}

function keyState(local: LocalKeys | null): Partial<SecretState> {
  return {
    keyId: local?.identity.keyId ?? null,
    signingKeyId: local?.signing?.keyId ?? null,
    protectedKeys: local?.wrapped !== null && local?.wrapped !== undefined,
  };
}

async function activate(user: Id, local: LocalKeys, readd = false): Promise<VaultStatus> {
  if (local.signing === null) {
    patchState({ status: "needs-upgrade", ...keyState(local), deviceId: null, devices: [], error: null });
    return "needs-upgrade";
  }
  try {
    const ready = await setUpDevice(engineFor(user), local.signing, local.identity.keyId, readd);
    void browserStore.purgeOpened(user, Math.floor(Date.now() / 1000)).catch(() => 0);
    const changedDevice = device?.id !== ready.device.id;
    device = ready.device;
    if (changedDevice) {
      resetCaches();
    }
    patchState({
      status: "ready",
      ...keyState(local),
      deviceId: ready.device.id,
      devices: deviceViews(ready.list, ready.device.id, undefined),
      error: null,
    });
    if (changedDevice && displayed !== null) {
      void decryptMessages(displayed.channel, displayed.messages);
    }
    return "ready";
  } catch (failure) {
    if (failure instanceof DeviceRevokedError) {
      device = await browserStore.device(user);
      patchState({ status: "revoked", ...keyState(local), deviceId: device?.id ?? null, error: null });
      return "revoked";
    }
    if (failure instanceof DeviceLimitError) {
      device = null;
      patchState({ status: "devices-full", ...keyState(local), deviceId: null, error: failure.message });
      return "devices-full";
    }
    device ??= await browserStore.device(user).catch(() => null);
    throw failure;
  }
}

async function adopt(next: LocalKeys, publishIt: boolean): Promise<VaultStatus> {
  const user = selfId();
  if (user === null) {
    throw new Error("Session expirée.");
  }
  await saveKeys(user, next);
  if (publishIt) {
    await publish(next);
  }
  keys = next;
  owner = user;
  device = null;
  resetCaches();
  return activate(user, next);
}

async function examine(): Promise<VaultStatus> {
  const user = selfId();
  if (user === null) {
    patchState({ status: "error", error: "Session expirée." });
    return "error";
  }
  if (owner !== user) {
    keys = null;
    device = null;
    owner = user;
    displayed = null;
    resetCaches();
  }
  const local = await loadKeys(user);
  const published = await serverKey("/users/@me/e2ee-key");
  if (local !== null && published !== null && published.key_id === local.identity.keyId) {
    keys = local;
    const publishedSigning = published.signing_key_id ?? null;
    if (publishedSigning === null) {
      return activate(user, { ...local, signing: null });
    }
    if (local.signing === null || local.signing.keyId !== publishedSigning) {
      keys = null;
      patchState({
        status: "needs-recovery",
        ...keyState(local),
        error: "La clé de signature de votre identité est sur un autre appareil : importez une sauvegarde récente de vos clés.",
      });
      return "needs-recovery";
    }
    return activate(user, local);
  }
  if (local !== null && published === null) {
    if (local.signing !== null) {
      return adopt(local, true);
    }
    if (local.wrapped === null) {
      const upgraded = await upgradeIdentity(user, local.identity, null);
      return adopt({ identity: upgraded.identity, signing: upgraded.signing, wrapped: null }, true);
    }
    keys = local;
    patchState({ status: "needs-upgrade", ...keyState(local), deviceId: null, devices: [], error: null });
    return "needs-upgrade";
  }
  keys = null;
  device = null;
  const status: VaultStatus = local !== null ? "conflict" : published !== null ? "needs-recovery" : "missing";
  patchState({ status, keyId: local?.identity.keyId ?? published?.key_id ?? null, error: null });
  return status;
}

export function prepareIdentity(): Promise<VaultStatus> {
  if (preparing === null) {
    preparing = examine()
      .catch((failure: unknown) => {
        patchState({ status: "error", error: describe(failure) });
        return "error" as VaultStatus;
      })
      .finally(() => {
        preparing = null;
      });
  }
  return preparing;
}

export async function createIdentity(passphrase: string | null = null): Promise<VaultStatus> {
  const user = selfId();
  if (user === null) {
    patchState({ error: "Session expirée." });
    return "error";
  }
  try {
    const created = await createIdentityKeys(user, passphrase);
    return await adopt({ identity: created.identity, signing: created.signing, wrapped: created.wrapped }, true);
  } catch (failure) {
    patchState({ error: describe(failure) });
    return "error";
  }
}

export async function provisionIdentity(): Promise<VaultStatus> {
  const status = await prepareIdentity();
  return status === "missing" ? createIdentity(null) : status;
}

export async function keepLocalIdentity(): Promise<VaultStatus> {
  const user = selfId();
  const local = user === null ? null : await loadKeys(user);
  if (local === null) {
    return createIdentity(null);
  }
  try {
    return await adopt(local, true);
  } catch (failure) {
    patchState({ error: describe(failure) });
    return "error";
  }
}

export async function upgradeKeys(passphrase: string | null): Promise<string | null> {
  const user = selfId();
  if (user === null || keys === null || owner !== user) {
    return "Aucune clé sur cet appareil.";
  }
  try {
    if (keys.signing !== null) {
      const unprotected = passphrase !== null && keys.wrapped === null;
      await adopt(keys, true);
      return unprotected
        ? "Confidentialité persistante activée, mais cette identité ne peut plus être protégée après coup : créez une identité protégée depuis Paramètres, Chiffrement."
        : null;
    }
    let dhSecret: PrivateJwk | null = null;
    if (keys.wrapped !== null) {
      if (passphrase === null) {
        return "Saisissez la phrase de récupération qui protège déjà votre identité.";
      }
      const secrets = await unwrapIdentity(keys.wrapped, passphrase, user);
      if (secrets.sig !== null) {
        const sealed = await sealIdentity(secrets);
        await adopt({ identity: sealed.identity, signing: sealed.signing, wrapped: keys.wrapped }, true);
        return null;
      }
      dhSecret = secrets.dh;
    }
    const upgraded = await upgradeIdentity(user, keys.identity, passphrase, dhSecret);
    await adopt({ identity: upgraded.identity, signing: upgraded.signing, wrapped: upgraded.wrapped }, true);
    return null;
  } catch (failure) {
    return describe(failure);
  }
}

export async function readdThisDevice(): Promise<string | null> {
  const user = selfId();
  if (user === null || keys === null || owner !== user) {
    return "Aucune clé sur cet appareil.";
  }
  try {
    await activate(user, keys, true);
    return null;
  } catch (failure) {
    return describe(failure);
  }
}

export async function removeOwnDevice(deviceId: string): Promise<string | null> {
  const user = selfId();
  if (user === null || keys === null || keys.signing === null || owner !== user) {
    return "Aucune clé sur cet appareil.";
  }
  if (deviceId === device?.id) {
    return "Retirez cet appareil depuis un autre de vos appareils.";
  }
  try {
    const list = await removeDevice(engineFor(user), keys.signing, keys.identity.keyId, deviceId);
    patchState({ devices: deviceViews(list, device?.id ?? null, undefined) });
    return null;
  } catch (failure) {
    return describe(failure);
  }
}

async function refreshOwnDevices(): Promise<void> {
  const user = selfId();
  if (user === null || keys === null || keys.signing === null || owner !== user) {
    return;
  }
  const list = await ownList(engineFor(user), keys.signing);
  if (list === null) {
    return;
  }
  if (device !== null && !list.devices.some((entry) => entry.id === device?.id)) {
    patchState({ status: "revoked", devices: deviceViews(list, device.id, undefined) });
    return;
  }
  patchState({ devices: deviceViews(list, device?.id ?? null, undefined) });
}

async function secretsFor(local: LocalKeys, passphrase: string, user: Id): Promise<IdentitySecrets> {
  if (local.wrapped !== null) {
    return unwrapIdentity(local.wrapped, passphrase, user);
  }
  if (local.identity.privateKey.extractable && local.signing === null) {
    const dh = privateJwkOf(await crypto.subtle.exportKey("jwk", local.identity.privateKey));
    if (dh !== null) {
      return { dh, sig: null };
    }
  }
  throw new Error(
    "Cette identité a été créée sans phrase de récupération : elle ne peut pas être sauvegardée. Protégez-la par une phrase (une nouvelle identité sera créée).",
  );
}

export async function restoreBackup(file: File, passphrase: string): Promise<RestoreOutcome> {
  const user = selfId();
  if (user === null) {
    return { error: "Session expirée.", peers: 0, trusted: 0 };
  }
  const parsed = readBackupFile(await file.text());
  if (parsed === null) {
    return { error: "Ce fichier n'est pas une sauvegarde de clés rcord (600 000 itérations au moins).", peers: 0, trusted: 0 };
  }
  try {
    const published = await serverKey("/users/@me/e2ee-key");
    if (parsed.v === 1) {
      const restored = await importRecovery(parsed, passphrase);
      const local: LocalKeys = {
        identity: { privateKey: restored.privateKey, publicJwk: restored.publicJwk, keyId: restored.keyId },
        signing: null,
        wrapped: await wrapIdentity(user, restored.secrets, passphrase),
      };
      const outcome = await restoreKeys(user, local, published);
      return { error: outcome, peers: 0, trusted: 0 };
    }
    const keyring = await importKeyring(parsed, passphrase, user);
    await importPeerKeys(user, keyring.peers);
    const trusted = await importTrust(user, keyring.trust);
    const local: LocalKeys = {
      identity: keyring.identity,
      signing: keyring.signing,
      wrapped: await wrapIdentity(user, keyring.secrets, passphrase),
    };
    const outcome = await restoreKeys(user, local, published);
    return { error: outcome, peers: keyring.peers.length, trusted };
  } catch (failure) {
    return { error: describe(failure), peers: 0, trusted: 0 };
  }
}

async function restoreKeys(user: Id, local: LocalKeys, published: ServerKey | null): Promise<string | null> {
  const sameIdentity = published?.key_id === local.identity.keyId;
  const publishedSigning = published?.signing_key_id ?? null;
  if (sameIdentity && local.signing === null && publishedSigning !== null) {
    return "Cette sauvegarde est antérieure à la confidentialité persistante et ne contient pas votre clé de signature : importez une sauvegarde plus récente.";
  }
  const signingMatches = local.signing === null ? publishedSigning === null : local.signing.keyId === publishedSigning;
  await adopt(local, !sameIdentity || !signingMatches);
  return null;
}

export async function downloadKeyring(passphrase: string): Promise<string | null> {
  const user = selfId();
  if (keys === null || user === null || owner !== user) {
    return "Aucune clé sur cet appareil.";
  }
  try {
    const file = await exportKeyring(
      {
        userId: user,
        secrets: await secretsFor(keys, passphrase, user),
        peers: await allPeerKeys(user),
        trust: await allTrust(user),
        createdAt: Math.floor(Date.now() / 1000),
      },
      passphrase,
    );
    const name = (get(app).user?.username ?? "compte").replace(/[^A-Za-z0-9_-]/g, "_");
    saveBlob(
      new Blob([JSON.stringify(file, null, 2)], { type: "application/json" }),
      `rcord-trousseau-chiffre-${name}.json`,
    );
    return null;
  } catch (failure) {
    return describe(failure);
  }
}

export async function changePassphrase(previous: string, next: string): Promise<string | null> {
  const user = selfId();
  if (keys === null || user === null || owner !== user) {
    return "Aucune clé sur cet appareil.";
  }
  if (keys.wrapped === null) {
    return "Cette identité n'a pas encore de phrase de récupération.";
  }
  try {
    const wrapped = await changeIdentityPassphrase(keys.wrapped, previous, next, user);
    keys = { ...keys, wrapped };
    await saveKeys(user, keys);
    patchState(keyState(keys));
    return null;
  } catch (failure) {
    return describe(failure);
  }
}

export async function keyringSize(): Promise<{ peers: number; trusted: number } | null> {
  const user = selfId();
  if (user === null) {
    return null;
  }
  try {
    const [peers, trust] = await Promise.all([allPeerKeys(user), allTrust(user)]);
    return { peers: new Set(peers.map((entry) => entry.peer)).size, trusted: trust.filter((entry) => entry.verified).length };
  } catch {
    return null;
  }
}

export function peerOf(channel: DmChannel): Id | null {
  const self = selfId();
  return channel.recipients.find((user) => user.id !== self)?.id ?? null;
}

function peerName(peer: Id): string {
  for (const channel of get(app).dms) {
    const user = channel.recipients.find((entry) => entry.id === peer);
    if (user !== undefined) {
      return displayName(user, peer);
    }
  }
  return peer;
}

async function fetchPeerKey(peer: Id): Promise<PeerKey | null> {
  const key = await serverKey(`/users/${peer}/e2ee-key`);
  if (key === null) {
    return null;
  }
  const keyId = await keyIdOf(key.public_key_jwk);
  if (keyId !== key.key_id) {
    return null;
  }
  const signingJwk = key.signing_key_jwk ?? null;
  const signingKeyId = signingJwk === null ? null : await keyIdOf(signingJwk);
  if (signingJwk !== null && signingKeyId !== key.signing_key_id) {
    return null;
  }
  const known: PeerKey = { keyId, publicJwk: key.public_key_jwk, signingJwk, signingKeyId };
  if (owner !== null) {
    const mine = owner;
    const remembered = await peerKeys(mine, peer).catch(() => []);
    const trust = await peerTrust(mine, peer).catch(() => null);
    const previous = remembered[0]?.keyId ?? null;
    const changed = identityChanged(trust, previous, { keyId, signingKeyId });
    if (trust === null) {
      const first: PeerTrust = { keyId: changed && previous !== null ? previous : keyId, verified: false, signingKeyId };
      await trustPeerKey(mine, peer, first).catch(() => undefined);
    }
    markPeer(peer, [], changed, !changed && trust?.verified === true);
    await rememberPeerKey(mine, peer, { keyId, publicJwk: key.public_key_jwk }).catch(() => undefined);
  }
  return known;
}

function secretDmsWith(peer: Id): Id[] {
  return get(app)
    .dms.filter((channel) => channel.is_encrypted === true && channel.recipients.some((user) => user.id === peer))
    .map((channel) => channel.id);
}

function markPeer(peer: Id, announced: Id[], changed: boolean, verified: boolean): void {
  const dmIds = [...announced, ...secretDmsWith(peer)];
  secretState.update((state) => {
    const nextChanged = { ...state.changed };
    const nextVerified = { ...state.verified };
    for (const dmId of dmIds) {
      nextChanged[dmId] = changed;
      nextVerified[dmId] = verified;
    }
    return { ...state, changed: nextChanged, verified: nextVerified };
  });
}

function currentPeerKey(peer: Id): Promise<PeerKey | null> {
  let pending = currentPeerKeys.get(peer);
  if (pending === undefined) {
    const fetched = fetchPeerKey(peer).then(
      (known) => {
        unreachable.delete(peer);
        return known;
      },
      () => {
        unreachable.add(peer);
        return null;
      },
    );
    currentPeerKeys.set(peer, fetched);
    void fetched.then((known) => {
      if (known === null && currentPeerKeys.get(peer) === fetched) {
        currentPeerKeys.delete(peer);
      }
    });
    pending = fetched;
  }
  return pending;
}

function peerDeviceList(peer: Id, target: PeerKey): Promise<DeviceList | null> {
  const user = owner;
  const signingJwk = target.signingJwk;
  if (user === null || signingJwk === null) {
    return Promise.resolve(null);
  }
  let pending = peerLists.get(peer);
  if (pending === undefined) {
    const engine = engineFor(user);
    const fetched = (async () => {
      const list = await verifiedList(engine, peer, await v3Api.peerList(peer), signingJwk);
      if (list === null || list.identity_key_id !== target.keyId || list.signing_key_id !== target.signingKeyId) {
        return null;
      }
      await pruneSessions(engine, peer, list);
      return list;
    })();
    peerLists.set(peer, fetched);
    fetched.then(
      (list) => {
        if (list === null && peerLists.get(peer) === fetched) {
          peerLists.delete(peer);
        }
      },
      () => {
        if (peerLists.get(peer) === fetched) {
          peerLists.delete(peer);
        }
      },
    );
    pending = fetched;
  }
  return pending;
}

async function reviewDevices(peer: Id, target: PeerKey, list: DeviceList | null): Promise<void> {
  const mine = owner;
  if (mine === null) {
    return;
  }
  const dmIds = secretDmsWith(peer);
  if (list === null) {
    secretState.update((state) => {
      const forward = { ...state.forward };
      const alerts = { ...state.deviceAlerts };
      const views = { ...state.peerDevices };
      for (const dmId of dmIds) {
        forward[dmId] = false;
        alerts[dmId] = null;
        views[dmId] = [];
      }
      return { ...state, forward, deviceAlerts: alerts, peerDevices: views };
    });
    return;
  }
  const ids = list.devices.map((entry) => entry.id);
  const trust = await peerTrust(mine, peer).catch(() => null);
  const adopted = adoptedTrust(trust, { keyId: target.keyId, signingKeyId: target.signingKeyId }, ids);
  if (adopted !== null) {
    await trustPeerKey(mine, peer, adopted).catch(() => undefined);
  }
  const effective = adopted ?? trust;
  const sameIdentity = effective !== null && effective.keyId === target.keyId && (effective.signingKeyId ?? null) === target.signingKeyId;
  const acknowledged = sameIdentity ? effective.devices : undefined;
  const alert = deviceAlert(peerName(peer), deviceChanges(acknowledged, ids));
  const views = deviceViews(list, null, acknowledged);
  secretState.update((state) => {
    const forward = { ...state.forward };
    const alerts = { ...state.deviceAlerts };
    const peerViews = { ...state.peerDevices };
    for (const dmId of dmIds) {
      forward[dmId] = state.status === "ready";
      alerts[dmId] = alert;
      peerViews[dmId] = views;
    }
    return { ...state, forward, deviceAlerts: alerts, peerDevices: peerViews };
  });
}

function conversationKey(own: Identity, peer: { keyId: string; publicJwk: PublicJwk }, dmId: Id): Promise<CryptoKey> {
  const cacheKey = `${dmId}:${own.keyId}:${peer.keyId}`;
  let pending = conversationKeys.get(cacheKey);
  if (pending === undefined) {
    pending = deriveConversationKey(own.privateKey, own.publicJwk, peer.publicJwk, dmId);
    conversationKeys.set(cacheKey, pending);
  }
  return pending;
}

async function candidatePeerKeys(peer: Id): Promise<{ keyId: string; publicJwk: PublicJwk }[]> {
  const current = await currentPeerKey(peer);
  const remembered = owner === null ? [] : await peerKeys(owner, peer).catch(() => []);
  const all = current === null ? remembered : [{ keyId: current.keyId, publicJwk: current.publicJwk }, ...remembered];
  return all.filter((entry, index) => all.findIndex((other) => other.keyId === entry.keyId) === index);
}

async function ready(): Promise<LocalKeys> {
  if (keys === null || owner !== selfId() || get(secretState).status === "error") {
    await prepareIdentity();
  }
  if (keys === null) {
    throw new Error("Votre clé de chiffrement n'est pas prête sur cet appareil.");
  }
  return keys;
}

async function openWith(key: CryptoKey, channel: DmChannel, message: DmMessage, sealed: SealedPayload): Promise<Opened | null> {
  const attached = (message.attachments ?? []).length > 0;
  const tries = attached ? ["v2", "v1"] : ["v1", "v2"];
  for (const format of tries) {
    try {
      if (format === "v1") {
        const text = fieldText(await openText(key, sealed, associatedData(channel.id, message.author_id, sealed.sender_key_id)), PLAINTEXT_MAX_CHARS);
        return text === null ? null : { text, files: [] };
      }
      const envelope = readEnvelope(
        await openText(key, sealed, envelopeData(channel.id, message.author_id, sealed.sender_key_id)),
      );
      if (envelope !== null) {
        return { text: envelope.text, files: envelope.files };
      }
    } catch {
      continue;
    }
  }
  return null;
}

async function openOne(own: Identity, channel: DmChannel, message: DmMessage, sealed: SealedPayload): Promise<Opened | null> {
  const peer = peerOf(channel);
  if (peer === null) {
    return null;
  }
  const candidates = await candidatePeerKeys(peer);
  const usable =
    message.author_id === peer
      ? candidates.filter((entry) => entry.keyId === sealed.sender_key_id)
      : sealed.sender_key_id === own.keyId
        ? candidates
        : [];
  for (const candidate of usable) {
    const opened = await openWith(await conversationKey(own, candidate, channel.id), channel, message, sealed);
    if (opened !== null) {
      return opened;
    }
  }
  return null;
}

async function authorList(author: Id, self: Id, local: LocalKeys): Promise<DeviceList | null> {
  if (author === self) {
    return local.signing === null ? null : ownList(engineFor(self), local.signing);
  }
  const target = await currentPeerKey(author);
  if (target === null && unreachable.has(author)) {
    throw new UnreachableError(null);
  }
  return target === null ? null : peerDeviceList(author, target);
}

function retryPostponed(): void {
  if (retryTimer !== null) {
    clearTimeout(retryTimer);
    retryTimer = null;
  }
  for (const id of postponed) {
    attempted.delete(id);
  }
  postponed.clear();
  if (displayed !== null) {
    void decryptMessages(displayed.channel, displayed.messages);
  }
}

function planRetry(): void {
  if (postponed.size === 0) {
    retryDelay = RETRY_FIRST_MS;
  } else if (retryTimer === null) {
    retryTimer = setTimeout(retryPostponed, retryDelay);
    retryDelay = Math.min(retryDelay * 2, RETRY_MAX_MS);
  }
}

function compareIds(left: DmMessage, right: DmMessage): number {
  const a = BigInt(left.id);
  const b = BigInt(right.id);
  return a < b ? -1 : a > b ? 1 : 0;
}

export async function decryptMessages(channel: DmChannel, messages: DmMessage[]): Promise<void> {
  if (channel.is_encrypted !== true) {
    return;
  }
  displayed = { channel, messages };
  const pending = messages
    .filter((message) => message.dm_id === channel.id && message.encrypted && !attempted.has(message.id) && !deleted.has(message.id))
    .filter((message, index, all) => all.findIndex((other) => other.id === message.id) === index)
    .sort(compareIds);
  const self = selfId();
  if (pending.length === 0 || self === null) {
    return;
  }
  const local = await ready().catch(() => null);
  const unchecked = get(secretState).status === "error";
  if (selfId() !== self || (local === null && !unchecked)) {
    return;
  }
  displayed ??= { channel, messages };
  for (const message of pending) {
    attempted.add(message.id);
  }
  const opened: Record<Id, string | null> = {};
  const postpone = (id: Id, text: string): void => {
    postponed.add(id);
    opened[id] = text;
  };
  const files: Record<Id, SecretFile[]> = {};
  const lists = new Map<Id, Promise<DeviceList | null | "unreachable" | "unsaved">>();
  for (const message of pending) {
    if (deleted.has(message.id)) {
      continue;
    }
    if (local === null) {
      postpone(message.id, WAITING);
      continue;
    }
    const sealed = message.encrypted ?? null;
    const v3 = sealed !== null && sealed.v === 3 ? readSealedV3(sealed) : null;
    if (sealed !== null && sealed.v === 3) {
      if (v3 === null) {
        opened[message.id] = v3Placeholder("unreadable");
        continue;
      }
      const own = device;
      if (own === null) {
        if (unchecked) {
          postpone(message.id, WAITING);
        } else {
          opened[message.id] = v3Placeholder("elsewhere");
        }
        continue;
      }
      let list = lists.get(message.author_id);
      if (list === undefined) {
        list = authorList(message.author_id, self, local).catch((failure: unknown) =>
          failure instanceof UnreachableError || failure instanceof ApiError ? ("unreachable" as const) : ("unsaved" as const),
        );
        lists.set(message.author_id, list);
      }
      const known = await list;
      const outcome = await openV3(engineFor(self), {
        dmId: channel.id,
        messageId: message.id,
        authorId: message.author_id,
        sealed: v3,
        own,
        authorList: typeof known === "string" ? null : known,
        expiresAt: message.expires_at ?? null,
      }).catch(() => ({ status: "unsaved" as const }));
      if (outcome.status === "ok") {
        opened[message.id] = outcome.text;
        if (outcome.files.length > 0) {
          files[message.id] = outcome.files;
        }
        failedV3.delete(message.id);
        continue;
      }
      if (outcome.status === "unsaved" || (outcome.status === "failed" && typeof known === "string")) {
        postpone(message.id, outcome.status === "unsaved" || known === "unsaved" ? UNSAVED : WAITING);
        continue;
      }
      if (outcome.status === "failed") {
        failedV3.add(message.id);
      }
      opened[message.id] = v3Placeholder(describeV3(outcome.status, message.id, own.addedAt));
      continue;
    }
    const read = sealed !== null ? await openOne(local.identity, channel, message, sealed) : null;
    opened[message.id] = read?.text ?? null;
    if (read !== null && read.files.length > 0) {
      files[message.id] = read.files;
    }
  }
  plaintexts.update((known) => ({ ...known, ...opened }));
  if (Object.keys(files).length > 0) {
    secretFiles.update((known) => ({ ...known, ...files }));
  }
  planRetry();
}

function retryFailed(): void {
  for (const id of failedV3) {
    attempted.delete(id);
  }
  failedV3.clear();
}

function chunkedSecretUpload(channel: DmChannel, file: File, onProgress: (fraction: number) => void): UploadTask {
  const engine = import("./transfers");
  const started = engine.then((loaded) => loaded.startTransfer({ target: { dmId: channel.id }, file, sealFor: channel.id, onProgress, held: true }));
  const done = Promise.all([engine, started]).then(([loaded, run]) =>
    run.done.then(
      (outcome): UploadOutcome => {
        if (outcome.sealed === null) {
          return { attachment: null, error: "Fichier chiffré illisible." };
        }
        sealedUploads.set(outcome.attachment.id, {
          ...outcome.sealed,
          name: safeFileName(file.name),
          type: Array.from(file.type).slice(0, SECRET_TYPE_MAX_CHARS).join(""),
        });
        return { attachment: outcome.attachment, error: null };
      },
      (failure: unknown): UploadOutcome => ({ attachment: null, error: loaded.describeTransferFailure(failure) }),
    ),
  ).catch((failure: unknown): UploadOutcome => ({ attachment: null, error: describe(failure) }));
  return {
    done,
    abort: () => void Promise.all([engine, started]).then(([loaded, run]) => loaded.cancelTransfer(run.key)),
    transfer: started.then((run) => run.key),
  };
}

export function startSecretUpload(channel: DmChannel, file: File, onProgress: (fraction: number) => void): UploadTask {
  const chunked = file.size + SECRET_FILE_TAG_BYTES > UPLOAD_MAX_BYTES;
  if ((chunked ? sealedLength(file.size) : file.size + SECRET_FILE_TAG_BYTES) > uploadLimit()) {
    return { done: Promise.resolve({ attachment: null, error: `Fichier trop volumineux (${formatBytes(uploadLimit())} au maximum).` }), abort: () => undefined };
  }
  if (chunked) {
    return chunkedSecretUpload(channel, file, onProgress);
  }
  let aborted = false;
  let handle: UploadHandle | null = null;
  const done = (async (): Promise<UploadOutcome> => {
    if (file.size === 0) {
      return { attachment: null, error: "Fichier vide" };
    }
    try {
      const sealed = await sealFile(await file.arrayBuffer(), channel.id, file.name, file.type);
      if (aborted) {
        return { attachment: null, error: "Envoi annulé" };
      }
      handle = uploadFile({ dmId: channel.id }, new File([sealed.bytes], SEALED_FILE_NAME), onProgress, null, false, true);
      const uploaded: Attachment = await handle.done;
      sealedUploads.set(uploaded.id, sealed.meta);
      return { attachment: uploaded, error: null };
    } catch (failure) {
      return { attachment: null, error: describe(failure) };
    }
  })();
  return {
    done,
    abort: () => {
      aborted = true;
      handle?.abort();
    },
  };
}

function blockedDevice(userId: Id, deviceId: string, self: Id, name: string): string {
  return userId === self
    ? `Un de vos appareils (empreinte ${deviceFingerprint(deviceId)}) n'a aucune pré-clé valide : ouvrez rcord sur cet appareil ou retirez-le dans Paramètres, Chiffrement. Le message n'a pas été envoyé.`
    : `Un appareil de ${name} (empreinte ${deviceFingerprint(deviceId)}) n'a aucune pré-clé valide : demandez-lui d'ouvrir rcord sur cet appareil. Le message n'a pas été envoyé.`;
}

const LOST_FILE = "Un fichier chiffré n'est plus disponible sur cet appareil : retirez-le puis ajoutez-le de nouveau.";

export async function sendSecretMessage(
  channel: DmChannel,
  content: string,
  options: SendOptions = {},
  attachmentIds: Id[] = [],
): Promise<boolean | string> {
  const text = content.trim();
  const peer = peerOf(channel);
  if ((text === "" && attachmentIds.length === 0) || peer === null) {
    return false;
  }
  if (attachmentIds.some((id) => !sealedUploads.has(id))) {
    return LOST_FILE;
  }
  const name = displayName(channel.recipients.find((user) => user.id === peer) ?? null, peer);
  let sealedSend: { engine: Engine; digest: string } | null = null;
  try {
    const status = await prepared();
    const early = secretSendBlock(status, false, name);
    if (early !== null) {
      return early;
    }
    const local = await ready();
    const self = selfId();
    const own = device;
    if (self === null || own === null || local.signing === null) {
      return "Votre appareil n'est pas prêt pour la confidentialité persistante : rechargez la page.";
    }
    const target = await currentPeerKey(peer);
    if (target === null) {
      return `${name} n'a pas encore de clé de chiffrement : demandez-lui d'ouvrir rcord.`;
    }
    const blocked = secretSendBlock("ready", get(secretState).changed[channel.id] === true, name);
    if (blocked !== null) {
      return blocked;
    }
    if (target.signingJwk === null) {
      return `${name} n'a pas encore activé la confidentialité persistante : demandez-lui d'ouvrir rcord pour l'activer. Le message n'a pas été envoyé.`;
    }
    const engine = engineFor(self);
    const [peerList, mine] = await Promise.all([peerDeviceList(peer, target), ownList(engine, local.signing)]);
    if (peerList === null) {
      return `${name} n'a encore aucun appareil prêt pour la confidentialité persistante : demandez-lui d'ouvrir rcord. Le message n'a pas été envoyé.`;
    }
    if (mine === null || !mine.devices.some((entry) => entry.id === own.id)) {
      void refreshOwnDevices();
      return "Cet appareil ne figure plus dans votre liste d'appareils : ajoutez-le de nouveau (panneau ci-dessus) avant d'écrire.";
    }
    const files: SecretFile[] = attachmentIds.flatMap((id) => {
      const meta = sealedUploads.get(id);
      return meta === undefined ? [] : [{ id, ...meta }];
    });
    if (files.length !== attachmentIds.length) {
      return LOST_FILE;
    }
    const outcome = await sealV3(engine, {
      dmId: channel.id,
      text,
      files,
      senderKeyId: local.identity.keyId,
      own,
      participants: [
        { userId: self, list: mine, signing: local.signing.publicJwk },
        { userId: peer, list: peerList, signing: target.signingJwk },
      ],
      ttlSecs: options.ttlSecs ?? null,
    });
    if (outcome.status === "blocked") {
      return blockedDevice(outcome.userId, outcome.deviceId, self, name);
    }
    sealedSend = { engine, digest: outcome.digest };
    const state = get(app);
    const replyTo = state.dmReplyTo !== null && state.dmReplyTo.dm_id === channel.id ? state.dmReplyTo.id : null;
    const message = await request<DmMessage>("POST", `/dms/${channel.id}/messages`, {
      content: "",
      encrypted: outcome.sealed,
      attachment_ids: attachmentIds,
      reply_to: replyTo,
      silent: options.silent === true,
      ttl_secs: options.ttlSecs ?? undefined,
    });
    attempted.add(message.id);
    sealedSend = null;
    await recordSent(engine, outcome.digest, message.id, message.expires_at ?? null).catch(() => undefined);
    for (const id of attachmentIds) {
      sealedUploads.delete(id);
    }
    plaintexts.update((known) => ({ ...known, [message.id]: text }));
    if (files.length > 0) {
      secretFiles.update((known) => ({ ...known, [message.id]: files }));
    }
    adoptDirectMessage({ ...message, encrypted: outcome.sealed });
    return true;
  } catch (failure) {
    if (sealedSend !== null) {
      if (!(failure instanceof ApiError) || failure.status >= 500) {
        void doubtSent(sealedSend.engine, sealedSend.digest).catch(() => undefined);
        return SENT_UNSURE;
      }
      void dropSent(sealedSend.engine, sealedSend.digest).catch(() => undefined);
    }
    if (failure instanceof ApiError && failure.code === 40038) {
      currentPeerKeys.delete(peer);
      peerLists.delete(peer);
      void prepareIdentity();
      return "Votre clé ou celle de votre correspondant vient de changer : vérifiez le panneau ci-dessus puis renvoyez le message.";
    }
    if (failure instanceof ApiError && failure.code === 40152) {
      peerLists.clear();
      void prepareIdentity();
      return "Votre liste d'appareils vient de changer : patientez un instant puis renvoyez le message.";
    }
    const reason = describe(failure);
    patchState({ error: reason });
    return reason;
  }
}

async function fetched(file: SecretFile, attachment: Attachment): Promise<Response> {
  const url = absoluteUrl(attachment.url);
  if (url === null || attachment.encrypted !== true || attachment.id !== file.id) {
    throw new Error("Fichier chiffré introuvable.");
  }
  const response = await fetch(url, { credentials: "omit", cache: "no-store" });
  if (!response.ok) {
    throw new Error(response.status === 404 ? "Fichier chiffré supprimé." : "Téléchargement impossible.");
  }
  return response;
}

async function decrypted(channel: DmChannel, file: SecretFile, attachment: Attachment): Promise<Uint8Array<ArrayBuffer>> {
  return openFile(await (await fetched(file, attachment)).arrayBuffer(), file, channel.id);
}

async function streamed(
  channel: DmChannel,
  file: SecretFile,
  attachment: Attachment,
  sink: (part: Uint8Array<ArrayBuffer>) => Promise<void> | void,
): Promise<void> {
  const key = decodeBase64url(file.key);
  const iv = decodeBase64url(file.iv);
  const fid = decodeBase64url(file.fid ?? "");
  const digest = decodeBase64url(file.digest);
  if (key === null || iv === null || fid === null || digest === null || file.chunk === undefined) {
    throw new Error(SEALED_BROKEN);
  }
  const reader = new SealedReader({ key, iv, fid, digest, record: file.chunk, dmId: channel.id, size: file.size });
  const body = (await fetched(file, attachment)).body;
  if (body === null) {
    throw new Error("Téléchargement impossible.");
  }
  const source = body.getReader();
  for (;;) {
    const { done, value } = await source.read();
    if (done) {
      break;
    }
    for (const part of await reader.push(value)) {
      await sink(part);
    }
  }
  await reader.finish();
}

async function assembled(channel: DmChannel, file: SecretFile, attachment: Attachment): Promise<{ blob: Blob; inline: string | null }> {
  if (file.format !== 2) {
    const bytes = await decrypted(channel, file, attachment);
    const inline = inlineMedia(bytes);
    return { blob: new Blob([bytes], { type: inline ?? "application/octet-stream" }), inline };
  }
  let blob = new Blob([]);
  let inline: string | null = null;
  await streamed(channel, file, attachment, (part) => {
    if (blob.size === 0 && part.length > 0) {
      inline = inlineMedia(part);
    }
    blob = new Blob([blob, part]);
  });
  return { blob: inline === null ? blob : new Blob([blob], { type: inline }), inline };
}

export async function openSecretFile(
  channel: DmChannel,
  messageId: Id,
  file: SecretFile,
  attachment: Attachment,
): Promise<OpenedFile> {
  const cacheKey = `${messageId}:${file.id}`;
  let pending = blobs.get(cacheKey);
  if (pending === undefined) {
    pending = assembled(channel, file, attachment).then(({ blob, inline }) => ({
      url: URL.createObjectURL(blob),
      inline,
      count: 0,
    }));
    blobs.set(cacheKey, pending);
    pending.catch(() => {
      if (blobs.get(cacheKey) === pending) {
        blobs.delete(cacheKey);
      }
    });
  }
  const entry = await pending;
  entry.count += 1;
  let released = false;
  return {
    url: entry.url,
    inline: entry.inline,
    release: () => {
      if (released) {
        return;
      }
      released = true;
      entry.count -= 1;
      if (entry.count <= 0 && blobs.get(cacheKey) === pending) {
        blobs.delete(cacheKey);
        URL.revokeObjectURL(entry.url);
      }
    },
  };
}

type SavePicker = (options: { suggestedName: string }) => Promise<{
  createWritable: () => Promise<{ write: (data: Uint8Array<ArrayBuffer>) => Promise<void>; close: () => Promise<void>; abort: () => Promise<void> }>;
}>;

export async function saveSecretFile(channel: DmChannel, file: SecretFile, attachment: Attachment): Promise<string | null> {
  const picker = (globalThis as { showSaveFilePicker?: SavePicker }).showSaveFilePicker;
  if (file.format === 2 && picker !== undefined) {
    let writable: Awaited<ReturnType<Awaited<ReturnType<SavePicker>>["createWritable"]>> | null = null;
    try {
      writable = await (await picker({ suggestedName: safeFileName(file.name) })).createWritable();
    } catch (failure) {
      if (failure instanceof DOMException && failure.name === "AbortError") {
        return null;
      }
    }
    if (writable !== null) {
      const sink = writable;
      try {
        await streamed(channel, file, attachment, (part) => sink.write(part));
        await sink.close();
        return null;
      } catch (failure) {
        await sink.abort().catch(() => undefined);
        return describe(failure);
      }
    }
  }
  try {
    const { blob } = await assembled(channel, file, attachment);
    saveBlob(new Blob([blob], { type: "application/octet-stream" }), safeFileName(file.name));
    return null;
  } catch (failure) {
    return describe(failure);
  }
}

export function forgetSecretUpload(attachmentId: Id): void {
  sealedUploads.delete(attachmentId);
}

async function prepared(): Promise<VaultStatus> {
  const { status } = get(secretState);
  return keys !== null && owner === selfId() && status !== "error" ? status : prepareIdentity();
}

export async function inspectPeer(channel: DmChannel): Promise<void> {
  const peer = peerOf(channel);
  if (peer === null || channel.is_encrypted !== true) {
    return;
  }
  const status = await prepared();
  if (status !== "ready" && status !== "needs-upgrade" && status !== "revoked") {
    return;
  }
  const target = await currentPeerKey(peer);
  if (target === null) {
    return;
  }
  const list = await peerDeviceList(peer, target).catch(() => null);
  await reviewDevices(peer, target, list);
}

export async function confirmPeerKey(channel: DmChannel, verified: boolean): Promise<string | null> {
  const peer = peerOf(channel);
  if (peer === null || owner === null) {
    return "Conversation introuvable.";
  }
  const target = await currentPeerKey(peer);
  if (target === null) {
    return "Clé de votre correspondant introuvable.";
  }
  try {
    const list = await peerDeviceList(peer, target).catch(() => null);
    const previous = await peerTrust(owner, peer).catch(() => null);
    const sameIdentity =
      previous !== null && previous.keyId === target.keyId && (previous.signingKeyId ?? null) === target.signingKeyId;
    const devices = list === null ? (sameIdentity ? previous.devices : undefined) : sameIdentity && previous.devices !== undefined ? previous.devices : list.devices.map((entry) => entry.id);
    await trustPeerKey(owner, peer, {
      keyId: target.keyId,
      verified,
      signingKeyId: target.signingKeyId,
      ...(devices === undefined ? {} : { devices }),
    });
    markPeer(peer, [channel.id], false, verified);
    await reviewDevices(peer, target, list);
  } catch (failure) {
    return describe(failure);
  }
  return null;
}

export async function acknowledgeDevices(channel: DmChannel): Promise<string | null> {
  const peer = peerOf(channel);
  if (peer === null || owner === null) {
    return "Conversation introuvable.";
  }
  const target = await currentPeerKey(peer);
  if (target === null) {
    return "Clé de votre correspondant introuvable.";
  }
  try {
    const list = await peerDeviceList(peer, target);
    const trust = await peerTrust(owner, peer);
    if (list === null || trust === null || trust.keyId !== target.keyId) {
      return "Liste d'appareils introuvable.";
    }
    await trustPeerKey(owner, peer, { ...trust, signingKeyId: target.signingKeyId, devices: list.devices.map((entry) => entry.id) });
    await reviewDevices(peer, target, list);
    return null;
  } catch (failure) {
    return describe(failure);
  }
}

export async function startSecretConversation(userId: Id): Promise<boolean> {
  let status = await prepareIdentity();
  if (status === "missing") {
    status = await createIdentity(null);
  }
  if (status !== "ready") {
    patchState({
      error:
        status === "needs-recovery"
          ? "Importez votre sauvegarde de clés ou créez une nouvelle clé dans le panneau de la conversation secrète."
          : status === "needs-upgrade"
            ? "Activez la confidentialité persistante dans le panneau de la conversation secrète pour y écrire."
            : "Votre clé de chiffrement n'est pas prête sur cet appareil.",
    });
  }
  try {
    const channel = await request<DmChannel>("POST", "/dms/secret", { recipient_id: userId });
    return showDmChannel({ ...channel, is_encrypted: true });
  } catch (failure) {
    patchState({
      error:
        failure instanceof ApiError && failure.code === 40038
          ? "Votre ami doit d'abord ouvrir rcord pour publier sa clé de chiffrement."
          : describe(failure),
    });
    return false;
  }
}

export async function safetyFor(channel: DmChannel): Promise<SafetyCode | null> {
  const peer = peerOf(channel);
  const self = selfId();
  if (peer === null || self === null) {
    return null;
  }
  const local = await ready();
  const target = await currentPeerKey(peer);
  if (target === null) {
    return null;
  }
  const signed = local.signing !== null && target.signingJwk !== null;
  const cacheKey = `${local.identity.keyId}:${signed ? (local.signing?.keyId ?? "") : ""}:${target.keyId}:${signed ? (target.signingKeyId ?? "") : ""}`;
  let pending = safetyCodes.get(cacheKey);
  if (pending === undefined) {
    pending =
      local.signing !== null && target.signingJwk !== null
        ? identitySafetyCode(
            { user: self, dh: local.identity.publicJwk, sig: local.signing.publicJwk },
            { user: peer, dh: target.publicJwk, sig: target.signingJwk },
          )
        : safetyCode(self, local.identity.publicJwk, peer, target.publicJwk);
    safetyCodes.set(cacheKey, pending);
  }
  return pending;
}

async function topUpPrekeys(): Promise<void> {
  const user = selfId();
  if (user === null || keys === null || keys.signing === null || device === null || owner !== user) {
    return;
  }
  await maintainPrekeys(engineFor(user), device, keys.signing);
}

function stringsOf(value: unknown): Id[] {
  return Array.isArray(value) ? value.filter((entry): entry is string => typeof entry === "string") : [];
}

function forgetOpened(ids: Id[]): void {
  const user = owner;
  if (ids.length === 0 || user === null) {
    return;
  }
  for (const id of ids) {
    deleted.add(id);
    postponed.delete(id);
  }
  void forgetMessages(engineFor(user), ids).catch(() => undefined);
  plaintexts.update((known) => {
    const next = { ...known };
    for (const id of ids) {
      delete next[id];
    }
    return next;
  });
  secretFiles.update((known) => {
    const next = { ...known };
    for (const id of ids) {
      delete next[id];
    }
    return next;
  });
}

onDispatch((event, payload) => {
  if (event === "READY" || event === "RESUMED") {
    retryDelay = RETRY_FIRST_MS;
    if (postponed.size > 0) {
      retryPostponed();
    } else if (get(secretState).status === "error") {
      void prepareIdentity();
    }
    return;
  }
  if (event === "DM_MESSAGE_DELETE") {
    forgetOpened(typeof payload.id === "string" ? [payload.id] : []);
    return;
  }
  if (event === "MESSAGE_DELETE_BULK") {
    forgetOpened(typeof payload.dm_id === "string" ? stringsOf(payload.ids) : []);
    return;
  }
  if (event === "E2EE_PREKEYS_LOW") {
    if (typeof payload.device_id === "string" && payload.device_id === device?.id) {
      void topUpPrekeys().catch(() => undefined);
    }
    return;
  }
  if (event !== "E2EE_KEY_UPDATE" && event !== "E2EE_DEVICES_UPDATE") {
    return;
  }
  const userId = typeof payload.user_id === "string" ? payload.user_id : null;
  if (userId === null) {
    return;
  }
  if (userId === selfId()) {
    if (event === "E2EE_DEVICES_UPDATE") {
      retryFailed();
      void refreshOwnDevices().catch(() => undefined);
      return;
    }
    const keyId = typeof payload.key_id === "string" ? payload.key_id : null;
    if (keyId !== keys?.identity.keyId || keys?.signing === null) {
      void prepareIdentity();
    }
    return;
  }
  peerLists.delete(userId);
  safetyCodes.clear();
  retryFailed();
  const dmIds = stringsOf(payload.dm_ids);
  if (event === "E2EE_KEY_UPDATE") {
    currentPeerKeys.delete(userId);
    attempted.clear();
    markPeer(userId, dmIds, true, false);
  }
  void currentPeerKey(userId)
    .then(async (target) => {
      if (target !== null) {
        await reviewDevices(userId, target, await peerDeviceList(userId, target).catch(() => null));
      }
    })
    .catch(() => undefined);
});
