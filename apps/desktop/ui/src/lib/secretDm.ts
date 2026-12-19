import { get, writable } from "svelte/store";
import { ApiError, UPLOAD_MAX_BYTES, absoluteUrl, request, uploadFile } from "./api";
import type { Attachment, DmChannel, DmMessage, Id, SealedPayload, SendOptions, UploadHandle } from "./api";
import { saveBlob } from "./download";
import { SEALED_BROKEN, SealedReader, sealedLength } from "./chunkCrypto";
import {
  SECRET_FILE_TAG_BYTES,
  SECRET_TYPE_MAX_CHARS,
  associatedData,
  decodeBase64url,
  deriveConversationKey,
  envelopeData,
  exportKeyring,
  generateIdentity,
  importKeyring,
  importRecovery,
  inlineMedia,
  keyIdOf,
  mergeTrust,
  openFile,
  openText,
  publicJwkOf,
  readBackupFile,
  readEnvelope,
  safeFileName,
  safetyCode,
  sealEnvelope,
  sealFile,
  sealText,
} from "./e2ee";
import type { Identity, PublicJwk, SafetyCode, SecretFile } from "./e2ee";
import {
  allPeerKeys,
  allTrust,
  importPeerKey,
  importTrust,
  loadIdentity,
  peerKeys,
  peerTrust,
  rememberPeerKey,
  saveIdentity,
  trustPeerKey,
} from "./e2eeVault";
import type { KnownPeerKey } from "./e2eeVault";
import { onDispatch } from "./panels";
import { peerKeyChanged, secretSendBlock } from "./secretGate";
import type { SecretVaultStatus } from "./secretGate";
import { app, uploadLimit } from "./store";
import { adoptDirectMessage, showDmChannel } from "./dmActions";
import type { UploadOutcome, UploadTask } from "./store";
import { displayName, formatBytes } from "./format";

export type VaultStatus = SecretVaultStatus;

export type SecretState = {
  status: VaultStatus;
  keyId: string | null;
  error: string | null;
  changed: Record<Id, boolean>;
  verified: Record<Id, boolean>;
};

export type OpenedFile = { url: string; inline: string | null; release: () => void };

export type RestoreOutcome = { error: string | null; peers: number; trusted: number };

type ServerKey = { user_id: Id; public_key_jwk: PublicJwk; key_id: string; updated_at: number };

type Opened = { text: string; files: SecretFile[] };

type BlobEntry = { url: string; inline: string | null; count: number };

export const UNREADABLE = "🔒 Message illisible : clé inconnue ou contenu altéré.";
export const DECRYPTING = "🔒 Déchiffrement…";

export const secretState = writable<SecretState>({
  status: "loading",
  keyId: null,
  error: null,
  changed: {},
  verified: {},
});
export const plaintexts = writable<Record<Id, string | null>>({});
export const secretFiles = writable<Record<Id, SecretFile[]>>({});

let identity: Identity | null = null;
let owner: Id | null = null;
let preparing: Promise<VaultStatus> | null = null;
const conversationKeys = new Map<string, Promise<CryptoKey>>();
const currentPeerKeys = new Map<Id, Promise<KnownPeerKey | null>>();
const safetyCodes = new Map<string, Promise<SafetyCode>>();
const attempted = new Set<Id>();
const sealedUploads = new Map<Id, Omit<SecretFile, "id">>();
const blobs = new Map<string, Promise<BlobEntry>>();

function patchState(change: Partial<SecretState>): void {
  secretState.update((state) => ({ ...state, ...change }));
}

function describe(failure: unknown): string {
  if (failure instanceof ApiError && failure.status === 413) {
    return "Fichier trop volumineux pour l'instance ou pour votre quota.";
  }
  return failure instanceof Error ? failure.message : "Opération impossible.";
}

function selfId(): Id | null {
  return get(app).user?.id ?? null;
}

async function serverKey(path: string): Promise<ServerKey | null> {
  try {
    const key = await request<ServerKey | null>("GET", path);
    if (key === null) {
      return null;
    }
    const jwk = publicJwkOf(key.public_key_jwk);
    return jwk === null ? null : { ...key, public_key_jwk: jwk };
  } catch (failure) {
    if (failure instanceof ApiError && failure.status === 404) {
      return null;
    }
    throw failure;
  }
}

async function publish(own: Identity): Promise<void> {
  await request<ServerKey>("PUT", "/users/@me/e2ee-key", { public_key_jwk: own.publicJwk });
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
  safetyCodes.clear();
  attempted.clear();
  sealedUploads.clear();
  revokeBlobs();
  plaintexts.set({});
  secretFiles.set({});
}

async function adopt(next: Identity, publishIt: boolean): Promise<VaultStatus> {
  const user = selfId();
  if (user === null) {
    throw new Error("Session expirée.");
  }
  await saveIdentity(user, next);
  if (publishIt) {
    await publish(next);
  }
  identity = next;
  owner = user;
  resetCaches();
  patchState({ status: "ready", keyId: next.keyId, error: null });
  return "ready";
}

async function examine(): Promise<VaultStatus> {
  const user = selfId();
  if (user === null) {
    patchState({ status: "error", error: "Session expirée." });
    return "error";
  }
  if (owner !== user) {
    identity = null;
    owner = user;
    resetCaches();
  }
  const local = await loadIdentity(user);
  const published = await serverKey("/users/@me/e2ee-key");
  if (local !== null && published !== null && published.key_id === local.keyId) {
    identity = local;
    patchState({ status: "ready", keyId: local.keyId, error: null });
    return "ready";
  }
  if (local !== null && published === null) {
    return adopt(local, true);
  }
  identity = null;
  const status: VaultStatus = local !== null ? "conflict" : published !== null ? "needs-recovery" : "missing";
  patchState({ status, keyId: local?.keyId ?? published?.key_id ?? null, error: null });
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

export async function createIdentity(): Promise<VaultStatus> {
  try {
    return await adopt(await generateIdentity(), true);
  } catch (failure) {
    patchState({ error: describe(failure) });
    return "error";
  }
}

export async function provisionIdentity(): Promise<VaultStatus> {
  const status = await prepareIdentity();
  return status === "missing" ? createIdentity() : status;
}

export async function keepLocalIdentity(): Promise<VaultStatus> {
  const user = selfId();
  const local = user === null ? null : await loadIdentity(user);
  if (local === null) {
    return createIdentity();
  }
  try {
    return await adopt(local, true);
  } catch (failure) {
    patchState({ error: describe(failure) });
    return "error";
  }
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
    if (parsed.v === 1) {
      const restored = await importRecovery(parsed, passphrase);
      const published = await serverKey("/users/@me/e2ee-key");
      await adopt(restored, published?.key_id !== restored.keyId);
      return { error: null, peers: 0, trusted: 0 };
    }
    const keyring = await importKeyring(parsed, passphrase, user);
    for (const peer of keyring.peers) {
      await importPeerKey(user, peer);
    }
    let trusted = 0;
    const known = new Map((await allTrust(user).catch(() => [])).map((entry) => [entry.peer, entry]));
    for (const entry of keyring.trust) {
      const merged = mergeTrust(known.get(entry.peer) ?? null, entry);
      if (merged === entry) {
        await importTrust(user, entry);
        trusted += 1;
      }
    }
    const published = await serverKey("/users/@me/e2ee-key");
    await adopt(keyring.identity, published?.key_id !== keyring.identity.keyId);
    return { error: null, peers: keyring.peers.length, trusted };
  } catch (failure) {
    return { error: describe(failure), peers: 0, trusted: 0 };
  }
}

export async function downloadKeyring(passphrase: string): Promise<string | null> {
  const user = selfId();
  if (identity === null || user === null || owner !== user) {
    return "Aucune clé sur cet appareil.";
  }
  try {
    const file = await exportKeyring(
      {
        userId: user,
        identity,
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

async function fetchPeerKey(peer: Id): Promise<KnownPeerKey | null> {
  const key = await serverKey(`/users/${peer}/e2ee-key`);
  if (key === null) {
    return null;
  }
  const keyId = await keyIdOf(key.public_key_jwk);
  if (keyId !== key.key_id) {
    return null;
  }
  const known = { keyId, publicJwk: key.public_key_jwk };
  if (owner !== null) {
    const mine = owner;
    const remembered = await peerKeys(mine, peer).catch((): KnownPeerKey[] => []);
    const trust = await peerTrust(mine, peer).catch(() => null);
    const previous = remembered[0]?.keyId ?? null;
    const changed = peerKeyChanged(trust, previous, keyId);
    if (trust === null) {
      await trustPeerKey(mine, peer, { keyId: changed && previous !== null ? previous : keyId, verified: false }).catch(
        () => undefined,
      );
    }
    markPeer(peer, [], changed, !changed && trust?.verified === true);
    await rememberPeerKey(mine, peer, known).catch(() => undefined);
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

function flagChanged(peer: Id, announced: Id[]): void {
  markPeer(peer, announced, true, false);
}

function currentPeerKey(peer: Id): Promise<KnownPeerKey | null> {
  let pending = currentPeerKeys.get(peer);
  if (pending === undefined) {
    const fetched = fetchPeerKey(peer).catch(() => null);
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

async function candidatePeerKeys(peer: Id): Promise<KnownPeerKey[]> {
  const current = await currentPeerKey(peer);
  const remembered = owner === null ? [] : await peerKeys(owner, peer).catch(() => []);
  const all = current === null ? remembered : [current, ...remembered];
  return all.filter((entry, index) => all.findIndex((other) => other.keyId === entry.keyId) === index);
}

function conversationKey(own: Identity, peer: KnownPeerKey, dmId: Id): Promise<CryptoKey> {
  const cacheKey = `${dmId}:${own.keyId}:${peer.keyId}`;
  let pending = conversationKeys.get(cacheKey);
  if (pending === undefined) {
    pending = deriveConversationKey(own.privateKey, own.publicJwk, peer.publicJwk, dmId);
    conversationKeys.set(cacheKey, pending);
  }
  return pending;
}

async function ready(): Promise<Identity> {
  if (identity === null || owner !== selfId()) {
    await prepareIdentity();
  }
  if (identity === null) {
    throw new Error("Votre clé de chiffrement n'est pas prête sur cet appareil.");
  }
  return identity;
}

async function openWith(key: CryptoKey, channel: DmChannel, message: DmMessage, sealed: SealedPayload): Promise<Opened | null> {
  const attached = (message.attachments ?? []).length > 0;
  const tries = attached ? ["v2", "v1"] : ["v1", "v2"];
  for (const format of tries) {
    try {
      if (format === "v1") {
        return { text: await openText(key, sealed, associatedData(channel.id, message.author_id, sealed.sender_key_id)), files: [] };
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

export async function decryptMessages(channel: DmChannel, messages: DmMessage[]): Promise<void> {
  if (channel.is_encrypted !== true) {
    return;
  }
  const pending = messages.filter(
    (message) => message.dm_id === channel.id && message.encrypted && !attempted.has(message.id),
  );
  if (pending.length === 0) {
    return;
  }
  let own: Identity;
  try {
    own = await ready();
  } catch {
    return;
  }
  for (const message of pending) {
    attempted.add(message.id);
  }
  const opened: Record<Id, string | null> = {};
  const files: Record<Id, SecretFile[]> = {};
  for (const message of pending) {
    const read = message.encrypted ? await openOne(own, channel, message, message.encrypted) : null;
    opened[message.id] = read?.text ?? null;
    if (read !== null && read.files.length > 0) {
      files[message.id] = read.files;
    }
  }
  plaintexts.update((known) => ({ ...known, ...opened }));
  if (Object.keys(files).length > 0) {
    secretFiles.update((known) => ({ ...known, ...files }));
  }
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
      handle = uploadFile({ dmId: channel.id }, new File([sealed.bytes], "encrypted.bin"), onProgress, null, false, true);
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
  const missing = attachmentIds.find((id) => !sealedUploads.has(id));
  if (missing !== undefined) {
    return "Un fichier chiffré n'est plus disponible sur cet appareil : retirez-le puis ajoutez-le de nouveau.";
  }
  const peerName = displayName(channel.recipients.find((user) => user.id === peer) ?? null, peer);
  try {
    const status = await prepared();
    const early = secretSendBlock(status, false, peerName);
    if (early !== null) {
      return early;
    }
    const own = await ready();
    const target = await currentPeerKey(peer);
    if (target === null) {
      throw new Error(`${peerName} n'a pas encore de clé de chiffrement : demandez-lui d'ouvrir rcord.`);
    }
    const blocked = secretSendBlock("ready", get(secretState).changed[channel.id] === true, peerName);
    if (blocked !== null) {
      return blocked;
    }
    const self = selfId() ?? "";
    const key = await conversationKey(own, target, channel.id);
    const files: SecretFile[] = attachmentIds.flatMap((id) => {
      const meta = sealedUploads.get(id);
      return meta === undefined ? [] : [{ id, ...meta }];
    });
    const sealed =
      files.length === 0
        ? await sealText(key, text, associatedData(channel.id, self, own.keyId), own.keyId)
        : await sealEnvelope(key, { v: 2, text, files }, envelopeData(channel.id, self, own.keyId), own.keyId);
    const state = get(app);
    const replyTo = state.dmReplyTo !== null && state.dmReplyTo.dm_id === channel.id ? state.dmReplyTo.id : null;
    const message = await request<DmMessage>("POST", `/dms/${channel.id}/messages`, {
      content: "",
      encrypted: sealed,
      attachment_ids: attachmentIds,
      reply_to: replyTo,
      silent: options.silent === true,
      ttl_secs: options.ttlSecs ?? undefined,
    });
    attempted.add(message.id);
    for (const id of attachmentIds) {
      sealedUploads.delete(id);
    }
    plaintexts.update((known) => ({ ...known, [message.id]: text }));
    if (files.length > 0) {
      secretFiles.update((known) => ({ ...known, [message.id]: files }));
    }
    adoptDirectMessage({ ...message, encrypted: sealed });
    return true;
  } catch (failure) {
    if (failure instanceof ApiError && failure.code === 40038) {
      currentPeerKeys.delete(peer);
      void prepareIdentity();
      return "Votre clé ou celle de votre correspondant vient de changer : vérifiez le panneau ci-dessus puis renvoyez le message.";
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
  if (identity !== null && owner === selfId()) {
    return "ready";
  }
  return prepareIdentity();
}

export async function inspectPeer(channel: DmChannel): Promise<void> {
  const peer = peerOf(channel);
  if (peer === null || channel.is_encrypted !== true) {
    return;
  }
  if ((await prepared()) !== "ready") {
    return;
  }
  await currentPeerKey(peer);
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
    await trustPeerKey(owner, peer, { keyId: target.keyId, verified });
  } catch (failure) {
    return describe(failure);
  }
  markPeer(peer, [channel.id], false, verified);
  return null;
}

export async function startSecretConversation(userId: Id): Promise<boolean> {
  let status = await prepareIdentity();
  if (status === "missing") {
    status = await createIdentity();
  }
  if (status !== "ready") {
    patchState({
      error:
        status === "needs-recovery"
          ? "Importez votre sauvegarde de clés ou créez une nouvelle clé dans le panneau de la conversation secrète."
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
  const own = await ready();
  const target = await currentPeerKey(peer);
  if (target === null) {
    return null;
  }
  const cacheKey = `${own.keyId}:${target.keyId}`;
  let pending = safetyCodes.get(cacheKey);
  if (pending === undefined) {
    pending = safetyCode(self, own.publicJwk, peer, target.publicJwk);
    safetyCodes.set(cacheKey, pending);
  }
  return pending;
}

onDispatch((event, payload) => {
  if (event !== "E2EE_KEY_UPDATE") {
    return;
  }
  const userId = typeof payload.user_id === "string" ? payload.user_id : null;
  const keyId = typeof payload.key_id === "string" ? payload.key_id : null;
  if (userId === null) {
    return;
  }
  if (userId === selfId()) {
    if (keyId !== identity?.keyId) {
      void prepareIdentity();
    }
    return;
  }
  currentPeerKeys.delete(userId);
  safetyCodes.clear();
  attempted.clear();
  const dmIds = Array.isArray(payload.dm_ids) ? payload.dm_ids.filter((entry): entry is string => typeof entry === "string") : [];
  flagChanged(userId, dmIds);
});
