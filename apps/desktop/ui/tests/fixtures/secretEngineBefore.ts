import type * as Kit from "../../src/lib/e2ee.ts";
import type {
  ContentV3,
  DeviceList,
  DhPair,
  OwnDevice,
  PrekeyBundle,
  PublicJwk,
  RatchetSession,
  SealedV3,
  SecretFile,
  SignedDeviceList,
  SigningIdentity,
  VerifiedBundle,
} from "../../src/lib/e2ee.ts";

export type OwnDeviceRecord = { userId: string; id: string; pair: DhPair; addedAt: number; identityKeyId: string; listed: boolean };

export type StoredPrekey = { kind: "spk" | "opk"; id: number; pair: DhPair; createdAt: number };

export type OpenedRecord = { status: "ok" | "replayed"; text: string; files: SecretFile[]; sentAt: number; expiresAt: number | null };

export type ListFloor = { version: number; signingKeyId: string };

export type ServerList = { user_id: string; version: number; payload: string; signature: string; updated_at: number };

export type ServerStock = {
  device_id: string;
  signed_prekey_id: number | null;
  signed_prekey_created_at: number | null;
  one_time_prekeys: number;
  highest_one_time_prekey_id: number;
};

export type PrekeyUpload = {
  signed_prekey?: { id: number; public_key_jwk: PublicJwk; signature: string };
  one_time_prekeys?: { id: number; public_key_jwk: PublicJwk }[];
};

export interface V3Store {
  device(userId: string): Promise<OwnDeviceRecord | null>;
  saveDevice(record: OwnDeviceRecord): Promise<void>;
  reset(userId: string): Promise<void>;
  prekeys(userId: string): Promise<StoredPrekey[]>;
  savePrekeys(userId: string, prekeys: StoredPrekey[]): Promise<void>;
  dropPrekey(userId: string, kind: "spk" | "opk", id: number): Promise<void>;
  sessions(userId: string, peerUser: string, peerDevice: string): Promise<RatchetSession[]>;
  saveSessions(userId: string, peerUser: string, peerDevice: string, sessions: RatchetSession[]): Promise<void>;
  sessionDevices(userId: string, peerUser: string): Promise<string[]>;
  opened(userId: string, key: string): Promise<OpenedRecord | null>;
  saveOpened(userId: string, key: string, record: OpenedRecord): Promise<void>;
  forgetOpened(userId: string, key: string): Promise<void>;
  purgeOpened(userId: string, nowSecs: number): Promise<number>;
  replay(userId: string, digest: string): Promise<string | null>;
  saveReplay(userId: string, digest: string, messageId: string): Promise<void>;
  floor(userId: string, peer: string): Promise<ListFloor | null>;
  saveFloor(userId: string, peer: string, floor: ListFloor): Promise<void>;
}

export interface V3Api {
  ownList(): Promise<ServerList | null>;
  peerList(userId: string): Promise<ServerList | null>;
  publishList(signed: SignedDeviceList): Promise<ServerList>;
  stock(deviceId: string): Promise<ServerStock | null>;
  publishPrekeys(deviceId: string, body: PrekeyUpload): Promise<ServerStock>;
  claim(userId: string, deviceIds: string[]): Promise<{ bundles: PrekeyBundle[]; missing: string[] }>;
}

export type Engine = {
  kit: typeof Kit;
  store: V3Store;
  api: V3Api;
  userId: string;
  lock: <T>(task: () => Promise<T>) => Promise<T>;
  now: () => number;
};

export type Participant = { userId: string; list: DeviceList; signing: PublicJwk };

export type SealOutcome =
  | { status: "sealed"; sealed: SealedV3; digest: string }
  | { status: "blocked"; userId: string; deviceId: string };

export type OpenOutcome =
  | { status: "ok"; text: string; files: SecretFile[]; sentAt: number }
  | { status: "replayed" }
  | { status: "absent" }
  | { status: "failed" };

export class DeviceLimitError extends Error {}

export class DeviceRevokedError extends Error {}

function hexOf(bytes: Uint8Array): string {
  return Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
}

export function floorSlot(peer: string, signingKeyId: string): string {
  return `${peer}:${signingKeyId}`;
}

export function ownDevice(record: OwnDeviceRecord): OwnDevice {
  return { userId: record.userId, deviceId: record.id, device: record.pair };
}

export async function verifiedList(
  engine: Engine,
  peer: string,
  server: ServerList | null,
  signing: PublicJwk,
): Promise<DeviceList | null> {
  if (server === null) {
    return null;
  }
  const list = await engine.kit.readDeviceList({ payload: server.payload, signature: server.signature }, signing, peer);
  if (list === null) {
    return null;
  }
  const slot = floorSlot(peer, list.signing_key_id);
  const floor = await engine.store.floor(engine.userId, slot);
  if (floor !== null && list.version < floor.version) {
    return null;
  }
  if (floor === null || list.version > floor.version) {
    await engine.store.saveFloor(engine.userId, slot, { version: list.version, signingKeyId: list.signing_key_id });
  }
  return list;
}

export async function pruneSessions(engine: Engine, peer: string, list: DeviceList): Promise<void> {
  await engine.lock(async () => {
    for (const deviceId of await engine.store.sessionDevices(engine.userId, peer)) {
      if (!list.devices.some((entry) => entry.id === deviceId)) {
        await engine.store.saveSessions(engine.userId, peer, deviceId, []);
      }
    }
  });
}

async function publishedList(
  engine: Engine,
  signing: SigningIdentity,
  identityKeyId: string,
  devices: DeviceList["devices"],
  previous: DeviceList | null,
): Promise<DeviceList> {
  const list: DeviceList = {
    v: 3,
    kind: "rcord-e2ee-devices",
    user_id: engine.userId,
    version: (previous?.version ?? 0) + 1,
    issued_at: Math.floor(engine.now() / 1000),
    identity_key_id: identityKeyId,
    signing_key_id: signing.keyId,
    devices,
  };
  await engine.api.publishList(await engine.kit.signDeviceList(list, signing.privateKey));
  await engine.store.saveFloor(engine.userId, floorSlot(engine.userId, signing.keyId), { version: list.version, signingKeyId: signing.keyId });
  return list;
}

export async function ownList(engine: Engine, signing: SigningIdentity): Promise<DeviceList | null> {
  return verifiedList(engine, engine.userId, await engine.api.ownList(), signing.publicJwk);
}

export async function setUpDevice(
  engine: Engine,
  signing: SigningIdentity,
  identityKeyId: string,
  readd = false,
): Promise<{ device: OwnDeviceRecord; list: DeviceList }> {
  return engine.lock(async () => {
    const current = await ownList(engine, signing);
    const fresh = current === null || current.identity_key_id !== identityKeyId || current.signing_key_id !== signing.keyId;
    const stored = await engine.store.device(engine.userId);
    const dropped =
      stored !== null &&
      stored.identityKeyId === identityKeyId &&
      stored.listed &&
      !fresh &&
      !current.devices.some((entry) => entry.id === stored.id);
    if (dropped && !readd) {
      throw new DeviceRevokedError("Cet appareil a été retiré de votre liste d'appareils depuis un autre appareil.");
    }
    let device = stored;
    if (device === null || device.identityKeyId !== identityKeyId || dropped) {
      await engine.store.reset(engine.userId);
      const pair = await engine.kit.generateDhPair(false);
      device = {
        userId: engine.userId,
        id: await engine.kit.keyIdOf(pair.publicJwk),
        pair,
        addedAt: Math.floor(engine.now() / 1000),
        identityKeyId,
        listed: false,
      };
      await engine.store.saveDevice(device);
    }
    const mine = device;
    let list = current;
    if (fresh || !current.devices.some((entry) => entry.id === mine.id)) {
      const kept = fresh ? [] : current.devices;
      if (kept.length >= engine.kit.DEVICES_MAX) {
        throw new DeviceLimitError(
          "Votre compte a déjà 5 appareils : retirez-en un depuis un appareil déjà autorisé, puis réessayez.",
        );
      }
      list = await publishedList(
        engine,
        signing,
        identityKeyId,
        [...kept, { id: mine.id, key: mine.pair.publicJwk, added_at: mine.addedAt }],
        current,
      );
    }
    if (list === null) {
      throw new Error("Liste d'appareils introuvable.");
    }
    if (!device.listed) {
      device = { ...device, listed: true };
      await engine.store.saveDevice(device);
    }
    await maintainPrekeys(engine, device, signing);
    return { device, list };
  });
}

export async function removeDevice(
  engine: Engine,
  signing: SigningIdentity,
  identityKeyId: string,
  deviceId: string,
): Promise<DeviceList> {
  return engine.lock(async () => {
    const current = await ownList(engine, signing);
    if (current === null || !current.devices.some((entry) => entry.id === deviceId)) {
      throw new Error("Cet appareil ne figure plus dans votre liste.");
    }
    const kept = current.devices.filter((entry) => entry.id !== deviceId);
    if (kept.length === 0) {
      throw new Error("Gardez au moins un appareil dans votre liste.");
    }
    return publishedList(engine, signing, identityKeyId, kept, current);
  });
}

export async function maintainPrekeys(engine: Engine, device: OwnDeviceRecord, signing: SigningIdentity): Promise<ServerStock> {
  const { kit } = engine;
  const now = engine.now();
  const local = await engine.store.prekeys(engine.userId);
  const signedLocal = local.filter((entry) => entry.kind === "spk").sort((a, b) => b.createdAt - a.createdAt);
  let stock = await engine.api.stock(device.id);
  const currentSpk = signedLocal.find((entry) => entry.id === stock?.signed_prekey_id) ?? null;
  const body: PrekeyUpload = {};
  const created: StoredPrekey[] = [];
  if (stock === null || currentSpk === null || now - currentSpk.createdAt >= kit.SPK_ROTATION_MS) {
    const highest = Math.max(0, stock?.signed_prekey_id ?? 0, ...signedLocal.map((entry) => entry.id));
    const id = highest >= kit.PREKEY_ID_MAX ? 1 : highest + 1;
    const pair = await kit.generateDhPair(false);
    body.signed_prekey = {
      id,
      public_key_jwk: pair.publicJwk,
      signature: await kit.signPrekey(signing.privateKey, engine.userId, device.id, id, pair.publicJwk),
    };
    created.push({ kind: "spk", id, pair, createdAt: now });
  }
  const remaining = stock?.one_time_prekeys ?? 0;
  if (remaining < kit.PREKEYS_LOW) {
    const localHigh = Math.max(0, ...local.filter((entry) => entry.kind === "opk").map((entry) => entry.id));
    let next = Math.max(stock?.highest_one_time_prekey_id ?? 0, localHigh) + 1;
    const wanted = Math.min(kit.PREKEYS_TARGET - remaining, kit.PREKEY_ID_MAX - next + 1);
    const uploads: { id: number; public_key_jwk: PublicJwk }[] = [];
    for (let index = 0; index < wanted; index += 1) {
      const pair = await kit.generateDhPair(false);
      uploads.push({ id: next, public_key_jwk: pair.publicJwk });
      created.push({ kind: "opk", id: next, pair, createdAt: now });
      next += 1;
    }
    if (uploads.length > 0) {
      body.one_time_prekeys = uploads;
    }
  }
  if (created.length > 0) {
    await engine.store.savePrekeys(engine.userId, created);
    stock = await engine.api.publishPrekeys(device.id, body);
  }
  const keep = new Set<number>();
  const signedAll = [...created.filter((entry) => entry.kind === "spk"), ...signedLocal];
  for (const [index, entry] of signedAll.entries()) {
    if (index === 0 || now - entry.createdAt < kit.SPK_GRACE_MS) {
      keep.add(entry.id);
    }
  }
  for (const entry of signedLocal) {
    if (!keep.has(entry.id)) {
      await engine.store.dropPrekey(engine.userId, "spk", entry.id);
    }
  }
  if (stock === null) {
    throw new Error("Pré-clés introuvables.");
  }
  return stock;
}

async function targetsFor(
  engine: Engine,
  own: OwnDeviceRecord,
  participants: Participant[],
): Promise<{ targets: Kit.DeviceTarget[]; blocked: { userId: string; deviceId: string } | null }> {
  const targets: Kit.DeviceTarget[] = [];
  for (const participant of participants) {
    const devices = participant.list.devices.filter((entry) => !(participant.userId === engine.userId && entry.id === own.id));
    const lacking: string[] = [];
    for (const device of devices) {
      const sessions = await engine.store.sessions(engine.userId, participant.userId, device.id);
      if (sessions.length > 0) {
        targets.push({ userId: participant.userId, deviceId: device.id, session: sessions[0], bundle: null });
      } else {
        lacking.push(device.id);
      }
    }
    if (lacking.length === 0) {
      continue;
    }
    const claimed = await engine.api.claim(participant.userId, lacking);
    for (const deviceId of lacking) {
      const bundle = claimed.bundles.find((entry) => entry.device_id === deviceId);
      const verified: VerifiedBundle | null =
        bundle === undefined ? null : await engine.kit.verifyBundle(bundle, participant.list, participant.signing);
      if (verified === null) {
        return { targets, blocked: { userId: participant.userId, deviceId } };
      }
      targets.push({ userId: participant.userId, deviceId, session: null, bundle: verified });
    }
  }
  return { targets, blocked: null };
}

export async function sealV3(
  engine: Engine,
  input: { dmId: string; text: string; files: SecretFile[]; senderKeyId: string; own: OwnDeviceRecord; participants: Participant[] },
): Promise<SealOutcome> {
  return engine.lock(async () => {
    const { kit } = engine;
    const prepared = await targetsFor(engine, input.own, input.participants);
    if (prepared.blocked !== null) {
      return { status: "blocked", ...prepared.blocked };
    }
    const content: ContentV3 = { v: 3, text: input.text, files: input.files, id: kit.newContentId(), sent_at: engine.now() };
    const outcome = await kit.sealForDevices({
      content,
      dmId: input.dmId,
      senderKeyId: input.senderKeyId,
      own: ownDevice(input.own),
      targets: prepared.targets,
      keys: () => kit.generateDhPair(false),
      now: engine.now(),
    });
    for (const target of prepared.targets) {
      const session = outcome.sessions.get(target.deviceId);
      if (session === undefined) {
        continue;
      }
      const known = await engine.store.sessions(engine.userId, target.userId, target.deviceId);
      const rest = known.filter((entry) => entry.baseKey !== session.baseKey);
      await engine.store.saveSessions(engine.userId, target.userId, target.deviceId, [session, ...rest].slice(0, kit.SESSIONS_KEPT));
    }
    const nonce = kit.decodeBase64url(outcome.sealed.nonce);
    const ciphertext = kit.decodeBase64url(outcome.sealed.ciphertext);
    if (nonce === null || ciphertext === null) {
      throw new Error("Chiffrement impossible.");
    }
    const digest = hexOf(await kit.contentDigest(nonce, ciphertext));
    await engine.store.saveOpened(engine.userId, `d:${digest}`, {
      status: "ok",
      text: input.text,
      files: input.files,
      sentAt: content.sent_at,
      expiresAt: null,
    });
    return { status: "sealed", sealed: outcome.sealed, digest };
  });
}

export async function recordSent(engine: Engine, digest: string, messageId: string, expiresAt: number | null): Promise<void> {
  await engine.lock(async () => {
    const key = `d:${digest}`;
    const sent = await engine.store.opened(engine.userId, key);
    if (sent !== null) {
      await engine.store.saveOpened(engine.userId, `m:${messageId}`, { ...sent, expiresAt });
      await engine.store.forgetOpened(engine.userId, key);
    }
  });
}

export async function dropSent(engine: Engine, digest: string): Promise<void> {
  await engine.lock(() => engine.store.forgetOpened(engine.userId, `d:${digest}`));
}

export async function forgetMessages(engine: Engine, ids: string[]): Promise<void> {
  await engine.lock(async () => {
    for (const id of ids) {
      await engine.store.forgetOpened(engine.userId, `m:${id}`);
    }
  });
}

export async function openV3(
  engine: Engine,
  input: {
    dmId: string;
    messageId: string;
    authorId: string;
    sealed: SealedV3;
    own: OwnDeviceRecord;
    authorList: DeviceList | null;
    expiresAt: number | null;
  },
): Promise<OpenOutcome> {
  return engine.lock(async () => {
    const { kit, store } = engine;
    const messageKey = `m:${input.messageId}`;
    const cached = await store.opened(engine.userId, messageKey);
    if (cached !== null) {
      return cached.status === "ok" ? { status: "ok", text: cached.text, files: cached.files, sentAt: cached.sentAt } : { status: "replayed" };
    }
    const nonce = kit.decodeBase64url(input.sealed.nonce);
    const ciphertext = kit.decodeBase64url(input.sealed.ciphertext);
    if (nonce === null || ciphertext === null) {
      return { status: "failed" };
    }
    if (input.authorId === engine.userId && input.sealed.sender_device_id === input.own.id) {
      const sentKey = `d:${hexOf(await kit.contentDigest(nonce, ciphertext))}`;
      const sent = await store.opened(engine.userId, sentKey);
      if (sent !== null && sent.status === "ok") {
        await store.saveOpened(engine.userId, messageKey, { ...sent, expiresAt: input.expiresAt });
        await store.forgetOpened(engine.userId, sentKey);
        return { status: "ok", text: sent.text, files: sent.files, sentAt: sent.sentAt };
      }
      return { status: "absent" };
    }
    const entry = input.sealed.keys.find((candidate) => candidate.device_id === input.own.id);
    if (entry === undefined) {
      return { status: "absent" };
    }
    const replayKey = await kit.entryDigest(input.sealed.sender_device_id, entry);
    const seen = await store.replay(engine.userId, replayKey);
    if (seen !== null && seen !== input.messageId) {
      await store.saveOpened(engine.userId, messageKey, { status: "replayed", text: "", files: [], sentAt: 0, expiresAt: input.expiresAt });
      return { status: "replayed" };
    }
    const sender = input.authorList?.devices.find((device) => device.id === input.sealed.sender_device_id) ?? null;
    if (sender === null || input.authorList?.user_id !== input.authorId) {
      return { status: "failed" };
    }
    const prekeys = await store.prekeys(engine.userId);
    const sessions = await store.sessions(engine.userId, input.authorId, sender.id);
    const opened = await kit.openForDevice({
      sealed: input.sealed,
      dmId: input.dmId,
      authorId: input.authorId,
      own: ownDevice(input.own),
      sessions,
      sender: { userId: input.authorId, deviceId: sender.id, raw: kit.rawPoint(sender.key) },
      spk: (id) => prekeys.find((candidate) => candidate.kind === "spk" && candidate.id === id)?.pair ?? null,
      opk: (id) => prekeys.find((candidate) => candidate.kind === "opk" && candidate.id === id)?.pair ?? null,
      keys: () => kit.generateDhPair(false),
      now: engine.now(),
    });
    if (opened.status !== "ok") {
      return { status: opened.status === "absent" ? "absent" : "failed" };
    }
    await store.saveSessions(engine.userId, input.authorId, sender.id, opened.sessions);
    if (opened.usedOpk !== 0) {
      await store.dropPrekey(engine.userId, "opk", opened.usedOpk);
    }
    await store.saveReplay(engine.userId, replayKey, input.messageId);
    const record: OpenedRecord = {
      status: "ok",
      text: opened.content.text,
      files: opened.content.files,
      sentAt: opened.content.sent_at,
      expiresAt: input.expiresAt,
    };
    await store.saveOpened(engine.userId, messageKey, record);
    return { status: "ok", text: record.text, files: record.files, sentAt: record.sentAt };
  });
}
