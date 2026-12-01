import { get, writable } from "svelte/store";
import { ApiError, request } from "./api";
import type { DmChannel, DmMessage, Id, SealedPayload, SendOptions } from "./api";
import { saveBlob } from "./download";
import {
  associatedData,
  deriveConversationKey,
  exportRecovery,
  generateIdentity,
  importRecovery,
  keyIdOf,
  openText,
  publicJwkOf,
  readRecoveryFile,
  safetyCode,
  sealText,
} from "./e2ee";
import type { Identity, PublicJwk, SafetyCode } from "./e2ee";
import { loadIdentity, peerKeys, peerTrust, rememberPeerKey, saveIdentity, trustPeerKey } from "./e2eeVault";
import type { KnownPeerKey } from "./e2eeVault";
import { onDispatch } from "./panels";
import { peerKeyChanged, secretSendBlock } from "./secretGate";
import type { SecretVaultStatus } from "./secretGate";
import { adoptDirectMessage, app, showDmChannel } from "./store";
import { displayName } from "./format";

export type VaultStatus = SecretVaultStatus;

export type SecretState = {
  status: VaultStatus;
  keyId: string | null;
  error: string | null;
  changed: Record<Id, boolean>;
  verified: Record<Id, boolean>;
};

type ServerKey = { user_id: Id; public_key_jwk: PublicJwk; key_id: string; updated_at: number };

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

let identity: Identity | null = null;
let owner: Id | null = null;
let preparing: Promise<VaultStatus> | null = null;
const conversationKeys = new Map<string, Promise<CryptoKey>>();
const currentPeerKeys = new Map<Id, Promise<KnownPeerKey | null>>();
const safetyCodes = new Map<string, Promise<SafetyCode>>();
const attempted = new Set<Id>();

function patchState(change: Partial<SecretState>): void {
  secretState.update((state) => ({ ...state, ...change }));
}

function describe(failure: unknown): string {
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

function resetCaches(): void {
  conversationKeys.clear();
  currentPeerKeys.clear();
  safetyCodes.clear();
  attempted.clear();
  plaintexts.set({});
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

export async function restoreRecovery(file: File, passphrase: string): Promise<string | null> {
  const parsed = readRecoveryFile(await file.text());
  if (parsed === null) {
    return "Ce fichier n'est pas une clé de récupération rcord.";
  }
  try {
    const restored = await importRecovery(parsed, passphrase);
    const published = await serverKey("/users/@me/e2ee-key");
    await adopt(restored, published?.key_id !== restored.keyId);
    return null;
  } catch (failure) {
    return describe(failure);
  }
}

export async function downloadRecovery(passphrase: string): Promise<string | null> {
  if (identity === null) {
    return "Aucune clé sur cet appareil.";
  }
  try {
    const file = await exportRecovery(identity, passphrase);
    const user = get(app).user;
    const name = (user?.username ?? "compte").replace(/[^A-Za-z0-9_-]/g, "_");
    saveBlob(
      new Blob([JSON.stringify(file, null, 2)], { type: "application/json" }),
      `rcord-cle-de-recuperation-${name}.json`,
    );
    return null;
  } catch (failure) {
    return describe(failure);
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

async function openOne(own: Identity, channel: DmChannel, message: DmMessage, sealed: SealedPayload): Promise<string | null> {
  const peer = peerOf(channel);
  if (peer === null) {
    return null;
  }
  const aad = associatedData(channel.id, message.author_id, sealed.sender_key_id);
  const candidates = await candidatePeerKeys(peer);
  const usable =
    message.author_id === peer
      ? candidates.filter((entry) => entry.keyId === sealed.sender_key_id)
      : sealed.sender_key_id === own.keyId
        ? candidates
        : [];
  for (const candidate of usable) {
    try {
      return await openText(await conversationKey(own, candidate, channel.id), sealed, aad);
    } catch {
      continue;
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
  for (const message of pending) {
    opened[message.id] = message.encrypted ? await openOne(own, channel, message, message.encrypted) : null;
  }
  plaintexts.update((known) => ({ ...known, ...opened }));
}

export async function sendSecretMessage(
  channel: DmChannel,
  content: string,
  options: SendOptions = {},
): Promise<boolean | string> {
  const text = content.trim();
  const peer = peerOf(channel);
  if (text === "" || peer === null) {
    return false;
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
    const sealed = await sealText(key, text, associatedData(channel.id, self, own.keyId), own.keyId);
    const state = get(app);
    const replyTo = state.dmReplyTo !== null && state.dmReplyTo.dm_id === channel.id ? state.dmReplyTo.id : null;
    const message = await request<DmMessage>("POST", `/dms/${channel.id}/messages`, {
      content: "",
      encrypted: sealed,
      reply_to: replyTo,
      silent: options.silent === true,
      ttl_secs: options.ttlSecs ?? undefined,
    });
    attempted.add(message.id);
    plaintexts.update((known) => ({ ...known, [message.id]: text }));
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
          ? "Importez votre clé de récupération ou créez une nouvelle clé dans le panneau de la conversation secrète."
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
