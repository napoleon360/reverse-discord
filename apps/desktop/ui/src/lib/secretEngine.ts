import type * as Kit from "./e2ee";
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
} from "./e2ee";

export type OwnDeviceRecord = { userId: string; id: string; pair: DhPair; addedAt: number; identityKeyId: string; listed: boolean };

export type StoredPrekey = { kind: "spk" | "opk"; id: number; pair: DhPair; createdAt: number };

export type OpenedRecord = { status: "ok" | "replayed"; text: string; files: SecretFile[]; sentAt: number; expiresAt: number | null };

export type ListFloor = { version: number; signingKeyId: string };

export type StateChange = {
  sessions?: { peerUser: string; peerDevice: string; kept: RatchetSession[] }[];
  newPrekeys?: StoredPrekey[];
  erasedPrekeys?: { kind: "spk" | "opk"; id: number }[];
  replay?: { digest: string; messageId: string };
  opened?: { key: string; record: OpenedRecord }[];
  forgotten?: string[];
};

export type ServerList = { user_id: string; version: number; payload: string; signature: string; updated_at: number };

export type ServerStock = {
  device_id: string;
  signed_prekey_id: number | null;
  signed_prekey_created_at: number | null;
  one_time_prekeys: number;
  highest_one_time_prekey_id: number;
  unordered_ids?: boolean;
};

export type PrekeyUpload = {
  signed_prekey?: { id: number; public_key_jwk: PublicJwk; signature: string };
  one_time_prekeys?: { id: number; public_key_jwk: PublicJwk }[];
  after?: number;
};

export interface V3Store {
  device(userId: string): Promise<OwnDeviceRecord | null>;
  saveDevice(record: OwnDeviceRecord): Promise<void>;
  replaceDevice(record: OwnDeviceRecord): Promise<void>;
  prekeys(userId: string): Promise<StoredPrekey[]>;
  sessions(userId: string, peerUser: string, peerDevice: string): Promise<RatchetSession[]>;
  sessionDevices(userId: string, peerUser: string): Promise<string[]>;
  opened(userId: string, key: string): Promise<OpenedRecord | null>;
  purgeOpened(userId: string, nowSecs: number): Promise<number>;
  replay(userId: string, digest: string): Promise<string | null>;
  raiseFloor(userId: string, peer: string, floor: ListFloor): Promise<boolean>;
  commit(userId: string, change: StateChange, flushed?: boolean): Promise<void>;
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

const SENT_MARGIN_SECS = 600;
const DOUBT_KEPT_SECS = 30 * 24 * 3_600;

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
  const current = await engine.store.raiseFloor(engine.userId, floorSlot(peer, list.signing_key_id), {
    version: list.version,
    signingKeyId: list.signing_key_id,
  });
  return current ? list : null;
}

export async function pruneSessions(engine: Engine, peer: string, list: DeviceList): Promise<void> {
  await engine.lock(async () => {
    const known = await engine.store.sessionDevices(engine.userId, peer);
    const gone = known.filter((deviceId) => !list.devices.some((entry) => entry.id === deviceId));
    if (gone.length > 0) {
      await engine.store.commit(engine.userId, { sessions: gone.map((peerDevice) => ({ peerUser: peer, peerDevice, kept: [] })) });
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
  await engine.store.raiseFloor(engine.userId, floorSlot(engine.userId, signing.keyId), { version: list.version, signingKeyId: signing.keyId });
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
      const pair = await engine.kit.generateDhPair(false);
      device = {
        userId: engine.userId,
        id: await engine.kit.keyIdOf(pair.publicJwk),
        pair,
        addedAt: Math.floor(engine.now() / 1000),
        identityKeyId,
        listed: false,
      };
      await engine.store.replaceDevice(device);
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
    await refillPrekeys(engine, device, signing);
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

export function maintainPrekeys(engine: Engine, device: OwnDeviceRecord, signing: SigningIdentity): Promise<ServerStock> {
  return engine.lock(() => refillPrekeys(engine, device, signing));
}

function newPrekeyIds(kit: typeof Kit, stock: ServerStock | null, local: StoredPrekey[], wanted: number): number[] {
  const held = local.filter((entry) => entry.kind === "opk").map((entry) => entry.id);
  const highest = stock?.highest_one_time_prekey_id ?? 0;
  if (stock?.unordered_ids === true) {
    return highest < kit.PREKEY_ID_MAX ? kit.randomPrekeyIds(wanted, held) : [];
  }
  const first = Math.max(highest, ...held) + 1;
  return Array.from({ length: Math.min(wanted, kit.PREKEY_ID_MAX - first + 1) }, (_, index) => first + index);
}

async function refillPrekeys(engine: Engine, device: OwnDeviceRecord, signing: SigningIdentity): Promise<ServerStock> {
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
    const uploads: { id: number; public_key_jwk: PublicJwk }[] = [];
    for (const id of newPrekeyIds(kit, stock, local, kit.PREKEYS_TARGET - remaining)) {
      const pair = await kit.generateDhPair(false);
      uploads.push({ id, public_key_jwk: pair.publicJwk });
      created.push({ kind: "opk", id, pair, createdAt: now });
    }
    if (uploads.length > 0) {
      body.one_time_prekeys = uploads;
      if (stock?.unordered_ids === true) {
        body.after = stock.highest_one_time_prekey_id;
      }
    }
  }
  if (created.length > 0) {
    await engine.store.commit(engine.userId, { newPrekeys: created }, true);
    stock = await engine.api.publishPrekeys(device.id, body);
  }
  const keep = new Set<number>();
  const signedAll = [...created.filter((entry) => entry.kind === "spk"), ...signedLocal];
  for (const [index, entry] of signedAll.entries()) {
    if (index === 0 || now - signedAll[index - 1].createdAt < kit.SPK_GRACE_MS) {
      keep.add(entry.id);
    }
  }
  const worn = signedLocal.filter((entry) => !keep.has(entry.id));
  if (worn.length > 0) {
    await engine.store.commit(engine.userId, { erasedPrekeys: worn });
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
  input: {
    dmId: string;
    text: string;
    files: SecretFile[];
    senderKeyId: string;
    own: OwnDeviceRecord;
    participants: Participant[];
    ttlSecs: number | null;
  },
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
    const sessions: StateChange["sessions"] = [];
    for (const target of prepared.targets) {
      const session = outcome.sessions.get(target.deviceId);
      if (session === undefined) {
        continue;
      }
      const known = await engine.store.sessions(engine.userId, target.userId, target.deviceId);
      const rest = known.filter((entry) => entry.baseKey !== session.baseKey);
      sessions.push({ peerUser: target.userId, peerDevice: target.deviceId, kept: [session, ...rest].slice(0, kit.SESSIONS_KEPT) });
    }
    const nonce = kit.decodeBase64url(outcome.sealed.nonce);
    const ciphertext = kit.decodeBase64url(outcome.sealed.ciphertext);
    if (nonce === null || ciphertext === null) {
      throw new Error("Chiffrement impossible.");
    }
    const digest = hexOf(await kit.contentDigest(nonce, ciphertext));
    const record: OpenedRecord = {
      status: "ok",
      text: input.text,
      files: input.files,
      sentAt: content.sent_at,
      expiresAt: input.ttlSecs === null ? null : Math.ceil(content.sent_at / 1000) + input.ttlSecs + SENT_MARGIN_SECS,
    };
    await engine.store.commit(engine.userId, { sessions, opened: [{ key: `d:${digest}`, record }] }, true);
    return { status: "sealed", sealed: outcome.sealed, digest };
  });
}

export async function recordSent(engine: Engine, digest: string, messageId: string, expiresAt: number | null): Promise<void> {
  await engine.lock(async () => {
    const key = `d:${digest}`;
    const sent = await engine.store.opened(engine.userId, key);
    if (sent !== null) {
      await engine.store.commit(engine.userId, { opened: [{ key: `m:${messageId}`, record: { ...sent, expiresAt } }], forgotten: [key] });
    }
  });
}

export async function dropSent(engine: Engine, digest: string): Promise<void> {
  await engine.lock(() => engine.store.commit(engine.userId, { forgotten: [`d:${digest}`] }));
}

export async function doubtSent(engine: Engine, digest: string): Promise<void> {
  await engine.lock(async () => {
    const key = `d:${digest}`;
    const sent = await engine.store.opened(engine.userId, key);
    if (sent !== null && sent.expiresAt === null) {
      const expiresAt = Math.ceil(engine.now() / 1000) + DOUBT_KEPT_SECS;
      await engine.store.commit(engine.userId, { opened: [{ key, record: { ...sent, expiresAt } }] });
    }
  });
}

export async function forgetMessages(engine: Engine, ids: string[]): Promise<void> {
  await engine.lock(() => engine.store.commit(engine.userId, { forgotten: ids.map((id) => `m:${id}`) }));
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
        const record: OpenedRecord = { ...sent, expiresAt: input.expiresAt };
        await store.commit(engine.userId, { opened: [{ key: messageKey, record }], forgotten: [sentKey] }).catch(() => undefined);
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
      const refused: OpenedRecord = { status: "replayed", text: "", files: [], sentAt: 0, expiresAt: input.expiresAt };
      await store.commit(engine.userId, { opened: [{ key: messageKey, record: refused }] }).catch(() => undefined);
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
    const record: OpenedRecord = {
      status: "ok",
      text: opened.content.text,
      files: opened.content.files,
      sentAt: opened.content.sent_at,
      expiresAt: input.expiresAt,
    };
    await store.commit(engine.userId, {
      sessions: [{ peerUser: input.authorId, peerDevice: sender.id, kept: opened.sessions }],
      erasedPrekeys: opened.usedOpk === 0 ? [] : [{ kind: "opk", id: opened.usedOpk }],
      replay: { digest: replayKey, messageId: input.messageId },
      opened: [{ key: messageKey, record }],
    });
    return { status: "ok", text: record.text, files: record.files, sentAt: record.sentAt };
  });
}
