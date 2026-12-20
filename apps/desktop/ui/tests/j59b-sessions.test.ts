import assert from "node:assert/strict";
import { test } from "node:test";
import * as kit from "../src/lib/e2ee.ts";
import { createIdentityKeys, decodeBase64url, encodeBase64url, generateDhPair, readSealedV3 } from "../src/lib/e2ee.ts";
import type { DeviceList, PrekeyBundle, PublicJwk, RatchetSession, SealedV3, SignedDeviceList, SigningIdentity } from "../src/lib/e2ee.ts";
import {
  DeviceLimitError,
  DeviceRevokedError,
  dropSent,
  floorSlot,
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
} from "../src/lib/secretEngine.ts";
import type {
  Engine,
  ListFloor,
  OpenedRecord,
  OwnDeviceRecord,
  PrekeyUpload,
  ServerList,
  ServerStock,
  StoredPrekey,
  V3Api,
  V3Store,
} from "../src/lib/secretEngine.ts";
import { adoptedTrust, deviceAlert, deviceChanges, identityChanged, secretSendBlock } from "../src/lib/secretGate.ts";

const DM = "7000";
const DAY_MS = 24 * 3_600_000;

type Spk = { id: number; public_key_jwk: PublicJwk; signature: string; created_at: number };
type DeviceStock = { key: PublicJwk; spk: Spk | null; opks: { id: number; public_key_jwk: PublicJwk }[]; high: number };

class FakeServer {
  lists = new Map<string, ServerList>();
  devices = new Map<string, Map<string, DeviceStock>>();
  claims = 0;

  api(userId: string): V3Api {
    return {
      ownList: async () => this.lists.get(userId) ?? null,
      peerList: async (peer) => this.lists.get(peer) ?? null,
      publishList: async (signed: SignedDeviceList) => this.publish(userId, signed),
      stock: async (deviceId) => this.stock(userId, deviceId),
      publishPrekeys: async (deviceId, body) => this.upload(userId, deviceId, body),
      claim: async (peer, deviceIds) => this.claim(peer, deviceIds),
    };
  }

  publish(userId: string, signed: SignedDeviceList): ServerList {
    const decoded = JSON.parse(new TextDecoder().decode(decodeBase64url(signed.payload) ?? new Uint8Array())) as DeviceList;
    const previous = this.lists.get(userId);
    if (previous !== undefined && decoded.version <= previous.version) {
      throw new Error("list rollback");
    }
    const stored: ServerList = { user_id: userId, version: decoded.version, payload: signed.payload, signature: signed.signature, updated_at: 1 };
    this.lists.set(userId, stored);
    const known = this.devices.get(userId) ?? new Map<string, DeviceStock>();
    const kept = new Map<string, DeviceStock>();
    for (const entry of decoded.devices) {
      kept.set(entry.id, known.get(entry.id) ?? { key: entry.key, spk: null, opks: [], high: 0 });
    }
    this.devices.set(userId, kept);
    return stored;
  }

  stock(userId: string, deviceId: string): ServerStock | null {
    const entry = this.devices.get(userId)?.get(deviceId);
    if (entry === undefined) {
      return null;
    }
    return {
      device_id: deviceId,
      signed_prekey_id: entry.spk?.id ?? null,
      signed_prekey_created_at: entry.spk?.created_at ?? null,
      one_time_prekeys: entry.opks.length,
      highest_one_time_prekey_id: entry.high,
    };
  }

  upload(userId: string, deviceId: string, body: PrekeyUpload): ServerStock {
    const entry = this.devices.get(userId)?.get(deviceId);
    if (entry === undefined) {
      throw new Error("device not listed");
    }
    if (body.signed_prekey !== undefined) {
      entry.spk = { ...body.signed_prekey, created_at: 1 };
    }
    for (const opk of body.one_time_prekeys ?? []) {
      if (opk.id <= entry.high) {
        throw new Error("prekey id taken");
      }
      entry.opks.push(opk);
      entry.high = opk.id;
    }
    return this.stock(userId, deviceId) as ServerStock;
  }

  claim(userId: string, deviceIds: string[]): { bundles: PrekeyBundle[]; missing: string[] } {
    this.claims += 1;
    const bundles: PrekeyBundle[] = [];
    const missing: string[] = [];
    for (const deviceId of deviceIds) {
      const entry = this.devices.get(userId)?.get(deviceId);
      if (entry === undefined || entry.spk === null) {
        missing.push(deviceId);
        continue;
      }
      const opk = entry.opks.shift() ?? null;
      bundles.push({
        device_id: deviceId,
        device_key: entry.key,
        signed_prekey: { id: entry.spk.id, public_key_jwk: entry.spk.public_key_jwk, signature: entry.spk.signature },
        one_time_prekey: opk,
      });
    }
    return { bundles, missing };
  }
}

function memoryStore(): V3Store & { openedKeys(): string[] } {
  const devices = new Map<string, OwnDeviceRecord>();
  const prekeys = new Map<string, StoredPrekey[]>();
  const sessions = new Map<string, RatchetSession[]>();
  const opened = new Map<string, OpenedRecord>();
  const replays = new Map<string, string>();
  const floors = new Map<string, ListFloor>();
  return {
    openedKeys() {
      return [...opened.keys()];
    },
    async device(userId) {
      return devices.get(userId) ?? null;
    },
    async saveDevice(record) {
      devices.set(record.userId, record);
    },
    async reset(userId) {
      devices.delete(userId);
      prekeys.delete(userId);
      for (const key of [...sessions.keys()]) {
        if (key.startsWith(`${userId}|`)) {
          sessions.delete(key);
        }
      }
    },
    async prekeys(userId) {
      return [...(prekeys.get(userId) ?? [])];
    },
    async savePrekeys(userId, list) {
      const known = (prekeys.get(userId) ?? []).filter((entry) => !list.some((added) => added.kind === entry.kind && added.id === entry.id));
      prekeys.set(userId, [...known, ...list]);
    },
    async dropPrekey(userId, kind, id) {
      prekeys.set(userId, (prekeys.get(userId) ?? []).filter((entry) => !(entry.kind === kind && entry.id === id)));
    },
    async sessions(userId, peerUser, peerDevice) {
      return [...(sessions.get(`${userId}|${peerUser}|${peerDevice}`) ?? [])];
    },
    async saveSessions(userId, peerUser, peerDevice, list) {
      const key = `${userId}|${peerUser}|${peerDevice}`;
      if (list.length === 0) {
        sessions.delete(key);
      } else {
        sessions.set(key, [...list]);
      }
    },
    async sessionDevices(userId, peerUser) {
      return [...sessions.keys()].filter((key) => key.startsWith(`${userId}|${peerUser}|`)).map((key) => key.split("|")[2]);
    },
    async opened(userId, key) {
      return opened.get(`${userId}|${key}`) ?? null;
    },
    async saveOpened(userId, key, record) {
      opened.set(`${userId}|${key}`, record);
    },
    async forgetOpened(userId, key) {
      opened.delete(`${userId}|${key}`);
    },
    async purgeOpened(userId, nowSecs) {
      let dropped = 0;
      for (const [key, record] of [...opened.entries()]) {
        if (key.startsWith(`${userId}|`) && record.expiresAt !== null && record.expiresAt <= nowSecs) {
          opened.delete(key);
          dropped += 1;
        }
      }
      return dropped;
    },
    async replay(userId, digest) {
      return replays.get(`${userId}|${digest}`) ?? null;
    },
    async saveReplay(userId, digest, messageId) {
      replays.set(`${userId}|${digest}`, messageId);
    },
    async floor(userId, peer) {
      return floors.get(`${userId}|${peer}`) ?? null;
    },
    async saveFloor(userId, peer, floor) {
      floors.set(`${userId}|${peer}`, floor);
    },
  };
}

function serialLock(): <T>(task: () => Promise<T>) => Promise<T> {
  let chain: Promise<unknown> = Promise.resolve();
  return <T>(task: () => Promise<T>): Promise<T> => {
    const next = chain.then(task, task);
    chain = next.catch(() => undefined);
    return next;
  };
}

type Clock = { now: number };

type Person = { userId: string; identityKeyId: string; signing: SigningIdentity };

type Seat = { person: Person; engine: Engine; device: OwnDeviceRecord; store: ReturnType<typeof memoryStore> };

async function person(userId: string): Promise<Person> {
  const keys = await createIdentityKeys(userId, null);
  return { userId, identityKeyId: keys.identity.keyId, signing: keys.signing };
}

async function seat(server: FakeServer, owner: Person, clock: Clock): Promise<Seat> {
  const store = memoryStore();
  const engine: Engine = { kit, store, api: server.api(owner.userId), userId: owner.userId, lock: serialLock(), now: () => clock.now };
  const ready = await setUpDevice(engine, owner.signing, owner.identityKeyId);
  return { person: owner, engine, device: ready.device, store };
}

async function listOf(server: FakeServer, reader: Seat, owner: Person): Promise<DeviceList> {
  const list = await verifiedList(reader.engine, owner.userId, server.lists.get(owner.userId) ?? null, owner.signing.publicJwk);
  assert.ok(list !== null, `the list of ${owner.userId} verifies`);
  return list;
}

let nextMessage = 1n;

async function post(server: FakeServer, from: Seat, peer: Person, text: string): Promise<{ id: string; sealed: SealedV3 }> {
  const mine = await listOf(server, from, from.person);
  const theirs = await listOf(server, from, peer);
  const outcome = await sealV3(from.engine, {
    dmId: DM,
    text,
    files: [],
    senderKeyId: from.person.identityKeyId,
    own: from.device,
    participants: [
      { userId: from.person.userId, list: mine, signing: from.person.signing.publicJwk },
      { userId: peer.userId, list: theirs, signing: peer.signing.publicJwk },
    ],
  });
  assert.equal(outcome.status, "sealed");
  if (outcome.status !== "sealed") {
    throw new Error("blocked");
  }
  const sealed = readSealedV3(JSON.parse(JSON.stringify(outcome.sealed)));
  assert.ok(sealed !== null);
  nextMessage += 1n;
  return { id: String(nextMessage << 22n), sealed };
}

async function read(
  server: FakeServer,
  reader: Seat,
  message: { id: string; sealed: SealedV3 },
  author: Person,
  expiresAt: number | null = null,
): Promise<string> {
  const authorList = await verifiedList(reader.engine, author.userId, server.lists.get(author.userId) ?? null, author.signing.publicJwk);
  const outcome = await openV3(reader.engine, {
    dmId: DM,
    messageId: message.id,
    authorId: author.userId,
    sealed: message.sealed,
    own: reader.device,
    authorList,
    expiresAt,
  });
  return outcome.status === "ok" ? outcome.text : outcome.status;
}

test("devices publish signed lists and prekeys, and replenish one-time prekeys below ten", async () => {
  const server = new FakeServer();
  const clock = { now: 1_000 * DAY_MS };
  const alice = await person("2001");
  const phone = await seat(server, alice, clock);
  const stock = server.stock("2001", phone.device.id);
  assert.equal(stock?.one_time_prekeys, kit.PREKEYS_TARGET, "a new device uploads thirty one-time prekeys");
  assert.ok(stock?.signed_prekey_id !== null);
  const list = await ownList(phone.engine, alice.signing);
  assert.deepEqual(list?.devices.map((entry) => entry.id), [phone.device.id]);
  assert.equal(phone.device.listed, true);
  const entry = server.devices.get("2001")?.get(phone.device.id);
  entry?.opks.splice(0, 21);
  assert.equal(server.stock("2001", phone.device.id)?.one_time_prekeys, 9);
  const refilled = await maintainPrekeys(phone.engine, phone.device, alice.signing);
  assert.equal(refilled.one_time_prekeys, kit.PREKEYS_TARGET, "the stock goes back to thirty below ten");
  assert.equal(refilled.highest_one_time_prekey_id, 51, "new ids continue above the highest one");
  const local = await phone.store.prekeys("2001");
  assert.equal(local.filter((item) => item.kind === "opk").length, 51, "private halves of unclaimed prekeys stay on the device");
  const untouched = await maintainPrekeys(phone.engine, phone.device, alice.signing);
  assert.equal(untouched.highest_one_time_prekey_id, 51, "no upload while the stock is above ten");
});

test("the private half of a one-time prekey is erased once the first message on it opens", async () => {
  const server = new FakeServer();
  const clock = { now: 1_000 * DAY_MS };
  const alice = await person("2001");
  const bob = await person("2002");
  const a = await seat(server, alice, clock);
  const b = await seat(server, bob, clock);
  const before = (await b.store.prekeys("2002")).filter((item) => item.kind === "opk").map((item) => item.id);
  const message = await post(server, a, bob, "premier contact");
  const left = (server.devices.get("2002")?.get(b.device.id)?.opks ?? []).map((opk) => opk.id);
  const claimed = before.filter((id) => !left.includes(id));
  assert.equal(claimed.length, 1, "one one-time prekey leaves the server stock");
  assert.equal(await read(server, b, message, alice), "premier contact");
  const after = (await b.store.prekeys("2002")).filter((item) => item.kind === "opk").map((item) => item.id);
  assert.deepEqual(after, before.filter((id) => id !== claimed[0]), "only the consumed private half is erased");
});

test("the signed prekey rotates after seven days and the previous one is kept for late messages", async () => {
  const server = new FakeServer();
  const clock = { now: 1_000 * DAY_MS };
  const alice = await person("2001");
  const bob = await person("2002");
  const phone = await seat(server, alice, clock);
  const laptop = await seat(server, bob, clock);
  const first = server.stock("2001", phone.device.id)?.signed_prekey_id;
  for (const opk of server.devices.get("2001")?.get(phone.device.id)?.opks ?? []) {
    await phone.store.dropPrekey("2001", "opk", opk.id);
  }
  server.devices.get("2001")!.get(phone.device.id)!.opks = [];
  const early = await post(server, laptop, alice, "avant la rotation");
  clock.now += 6 * DAY_MS;
  assert.equal((await maintainPrekeys(phone.engine, phone.device, alice.signing)).signed_prekey_id, first, "no rotation before seven days");
  clock.now += 2 * DAY_MS;
  const rotated = await maintainPrekeys(phone.engine, phone.device, alice.signing);
  assert.notEqual(rotated.signed_prekey_id, first, "the signed prekey rotates after seven days");
  assert.equal(await read(server, phone, early, bob), "avant la rotation", "a message on the previous signed prekey still opens");
  clock.now += 15 * DAY_MS;
  await maintainPrekeys(phone.engine, phone.device, alice.signing);
  const kept = (await phone.store.prekeys("2001")).filter((item) => item.kind === "spk").map((item) => item.id);
  assert.ok(!kept.includes(first as number), "an old signed prekey is erased after its grace period");
});

test("a conversation between two people with two devices each survives fifty alternating messages", async () => {
  const server = new FakeServer();
  const clock = { now: 1_000 * DAY_MS };
  const alice = await person("2001");
  const bob = await person("2002");
  const alicePhone = await seat(server, alice, clock);
  const aliceLaptop = await seat(server, alice, clock);
  const bobPhone = await seat(server, bob, clock);
  assert.equal((await listOf(server, bobPhone, alice)).devices.length, 2);
  for (let round = 0; round < 25; round += 1) {
    const sender = round % 2 === 0 ? alicePhone : aliceLaptop;
    const fromAlice = await post(server, sender, bob, `alice ${round}`);
    assert.equal(fromAlice.sealed.keys.length, 2, "one key for Bob and one for Alice's other device");
    assert.equal(await read(server, bobPhone, fromAlice, alice), `alice ${round}`);
    const other = sender === alicePhone ? aliceLaptop : alicePhone;
    assert.equal(await read(server, other, fromAlice, alice), `alice ${round}`);
    assert.equal(await read(server, sender, fromAlice, alice), `alice ${round}`, "the sending device reads its own message from its cache");
    const fromBob = await post(server, bobPhone, alice, `bob ${round}`);
    assert.equal(await read(server, alicePhone, fromBob, bob), `bob ${round}`);
    assert.equal(await read(server, aliceLaptop, fromBob, bob), `bob ${round}`);
  }
  assert.ok(server.claims <= 4, "bundles are claimed only for the first message to each device");
});

test("both sides starting a session at once still converge on one conversation", async () => {
  const server = new FakeServer();
  const clock = { now: 1_000 * DAY_MS };
  const alice = await person("2001");
  const bob = await person("2002");
  const a = await seat(server, alice, clock);
  const b = await seat(server, bob, clock);
  const fromAlice = await post(server, a, bob, "bonjour Bob");
  const fromBob = await post(server, b, alice, "bonjour Alice");
  assert.equal(await read(server, b, fromAlice, alice), "bonjour Bob");
  assert.equal(await read(server, a, fromBob, bob), "bonjour Alice");
  for (let round = 0; round < 6; round += 1) {
    const next = await post(server, a, bob, `a${round}`);
    assert.equal(await read(server, b, next, alice), `a${round}`);
    const back = await post(server, b, alice, `b${round}`);
    assert.equal(await read(server, a, back, bob), `b${round}`);
  }
  const aSessions = await a.store.sessions("2001", "2002", b.device.id);
  assert.ok(aSessions.length <= kit.SESSIONS_KEPT);
  const last = await post(server, a, bob, "dernier");
  assert.equal(decodeBase64url(last.sealed.keys[0].header)?.[1], 0, "once both sides answered, messages no longer carry a prekey header");
});

test("a replayed message is refused from the persistent store, even with a fresh id or a prekey header", async () => {
  const server = new FakeServer();
  const clock = { now: 1_000 * DAY_MS };
  const alice = await person("2001");
  const bob = await person("2002");
  const a = await seat(server, alice, clock);
  const b = await seat(server, bob, clock);
  server.devices.get("2002")!.get(b.device.id)!.opks = [];
  const first = await post(server, a, bob, "message avec pré-clé signée seule");
  assert.equal(decodeBase64url(first.sealed.keys[0].header)?.[1], 1, "the first message carries a prekey header");
  assert.equal(await read(server, b, first, alice), "message avec pré-clé signée seule");
  assert.equal(await read(server, b, first, alice), "message avec pré-clé signée seule", "the same id reopens from the local cache");
  const replay = { id: String((nextMessage + 1000n) << 22n), sealed: first.sealed };
  assert.equal(await read(server, b, replay, alice), "replayed", "the same ciphertext under another id is refused");
  assert.equal(await read(server, b, replay, alice), "replayed", "the refusal persists");
  const after = await post(server, a, bob, "suite");
  assert.equal(await read(server, b, after, alice), "suite", "the session is intact after the replay");
});

test("a flipped bit, a wrong author or an unlisted sending device are refused", async () => {
  const server = new FakeServer();
  const clock = { now: 1_000 * DAY_MS };
  const alice = await person("2001");
  const bob = await person("2002");
  const mallory = await person("2003");
  const a = await seat(server, alice, clock);
  const b = await seat(server, bob, clock);
  await seat(server, mallory, clock);
  const message = await post(server, a, bob, "intègre");
  const bytes = decodeBase64url(message.sealed.ciphertext)!;
  bytes[3] ^= 1;
  const flipped = { id: String((nextMessage + 2000n) << 22n), sealed: { ...message.sealed, ciphertext: encodeBase64url(bytes) } };
  assert.equal(await read(server, b, flipped, alice), "failed");
  const wrongAuthor = { id: String((nextMessage + 2001n) << 22n), sealed: message.sealed };
  assert.equal(await read(server, b, wrongAuthor, mallory), "failed", "a message is bound to its author's device list");
  assert.equal(await read(server, b, message, alice), "intègre", "the genuine message still opens after the forgeries");
});

test("a removed device loses its sessions and its later messages, and finds out it was removed", async () => {
  const server = new FakeServer();
  const clock = { now: 1_000 * DAY_MS };
  const alice = await person("2001");
  const bob = await person("2002");
  const phone = await seat(server, alice, clock);
  const tablet = await seat(server, alice, clock);
  const b = await seat(server, bob, clock);
  const before = await post(server, tablet, bob, "depuis la tablette");
  assert.equal(await read(server, b, before, alice), "depuis la tablette");
  assert.deepEqual(await b.store.sessionDevices("2002", "2001"), [tablet.device.id]);
  const shrunk = await removeDevice(phone.engine, alice.signing, alice.identityKeyId, tablet.device.id);
  assert.deepEqual(shrunk.devices.map((entry) => entry.id), [phone.device.id]);
  const fresh = await listOf(server, b, alice);
  await pruneSessions(b.engine, "2001", fresh);
  assert.deepEqual(await b.store.sessionDevices("2002", "2001"), [], "sessions with the removed device are erased");
  const late = { id: String((nextMessage + 3000n) << 22n), sealed: (await post(server, tablet, bob, "après le retrait").then((sent) => sent.sealed)) };
  assert.equal(await read(server, b, late, alice), "failed", "messages from a removed device are refused");
  await assert.rejects(() => setUpDevice(tablet.engine, alice.signing, alice.identityKeyId), DeviceRevokedError);
  const readded = await setUpDevice(tablet.engine, alice.signing, alice.identityKeyId, true);
  assert.equal(readded.list.devices.length, 2, "the owner can add the device back on purpose");
  assert.notEqual(readded.device.id, tablet.device.id, "a device added back gets a new key, so correspondents see it as new");
  assert.deepEqual(await tablet.store.sessionDevices("2001", "2002"), [], "its stale sessions are dropped");
  const baseline = [phone.device.id, tablet.device.id];
  const changes = deviceChanges(baseline, readded.list.devices.map((entry) => entry.id));
  assert.deepEqual(changes, { added: [readded.device.id], removed: [tablet.device.id] });
  tablet.device = readded.device;
  const back = await post(server, tablet, bob, "de retour");
  await pruneSessions(b.engine, "2001", await listOf(server, b, alice));
  assert.equal(await read(server, b, back, alice), "de retour", "the device added back writes again");
});

test("attachment keys travel inside the v3 content and open the file on the other devices", async () => {
  const server = new FakeServer();
  const clock = { now: 1_000 * DAY_MS };
  const alice = await person("2001");
  const bob = await person("2002");
  const phone = await seat(server, alice, clock);
  const tablet = await seat(server, alice, clock);
  const b = await seat(server, bob, clock);
  const plain = new TextEncoder().encode("contenu du fichier secret").buffer;
  const sealedFile = await kit.sealFile(plain, DM, "note.txt", "text/plain");
  const file = { id: "77", ...sealedFile.meta };
  const outcome = await sealV3(phone.engine, {
    dmId: DM,
    text: "voici la pièce jointe",
    files: [file],
    senderKeyId: alice.identityKeyId,
    own: phone.device,
    participants: [
      { userId: alice.userId, list: await listOf(server, phone, alice), signing: alice.signing.publicJwk },
      { userId: bob.userId, list: await listOf(server, phone, bob), signing: bob.signing.publicJwk },
    ],
  });
  assert.equal(outcome.status, "sealed");
  if (outcome.status !== "sealed") {
    throw new Error("blocked");
  }
  assert.ok(!JSON.stringify(outcome.sealed).includes(file.key), "the file key never appears outside the sealed content");
  const sealed = readSealedV3(JSON.parse(JSON.stringify(outcome.sealed)));
  assert.ok(sealed !== null);
  nextMessage += 1n;
  const message = { id: String(nextMessage << 22n), sealed };
  for (const reader of [tablet, b]) {
    const opened = await openV3(reader.engine, {
      dmId: DM,
      messageId: message.id,
      authorId: alice.userId,
      sealed: message.sealed,
      own: reader.device,
      authorList: await listOf(server, reader, alice),
      expiresAt: null,
    });
    assert.equal(opened.status, "ok");
    if (opened.status !== "ok") {
      throw new Error("not opened");
    }
    assert.deepEqual(opened.files, [{ ...file, spoiler: false }]);
    const bytes = await kit.openFile(sealedFile.bytes.buffer, opened.files[0], DM);
    assert.equal(new TextDecoder().decode(bytes), "contenu du fichier secret");
  }
});

test("a device list never goes back to an older version once seen", async () => {
  const server = new FakeServer();
  const clock = { now: 1_000 * DAY_MS };
  const alice = await person("2001");
  const bob = await person("2002");
  await seat(server, alice, clock);
  const b = await seat(server, bob, clock);
  const old = server.lists.get("2001")!;
  await seat(server, alice, clock);
  const newer = server.lists.get("2001")!;
  assert.ok((await verifiedList(b.engine, "2001", newer, alice.signing.publicJwk)) !== null);
  assert.equal(await verifiedList(b.engine, "2001", old, alice.signing.publicJwk), null, "a replayed older list is refused");
  const forged = { ...newer, signature: old.signature };
  assert.equal(await verifiedList(b.engine, "2001", forged, alice.signing.publicJwk), null, "a list with another signature is refused");
  const other = await person("2001");
  assert.equal(await verifiedList(b.engine, "2001", newer, other.signing.publicJwk), null, "a list signed by another key is refused");
  const devices = (await listOf(server, b, alice)).devices;
  const signedBy = async (signer: Person, version: number): Promise<ServerList> => {
    const list: DeviceList = {
      v: 3,
      kind: "rcord-e2ee-devices",
      user_id: "2001",
      version,
      issued_at: 1,
      identity_key_id: signer.identityKeyId,
      signing_key_id: signer.signing.keyId,
      devices,
    };
    const signed = await kit.signDeviceList(list, signer.signing.privateKey);
    return { user_id: "2001", version, payload: signed.payload, signature: signed.signature, updated_at: 1 };
  };
  assert.ok((await verifiedList(b.engine, "2001", await signedBy(other, 9), other.signing.publicJwk)) !== null, "another signing key starts its own floor");
  assert.equal(
    await verifiedList(b.engine, "2001", old, alice.signing.publicJwk),
    null,
    "going back to the first signing key does not reopen its older lists",
  );
  assert.equal((await b.store.floor("2002", floorSlot("2001", alice.signing.keyId)))?.version, newer.version);
  assert.equal((await b.store.floor("2002", floorSlot("2001", other.signing.keyId)))?.version, 9);
});

test("decrypted text kept for reloads is erased with its message, on expiry and after a failed send", async () => {
  const server = new FakeServer();
  const clock = { now: 1_000 * DAY_MS };
  const alice = await person("2001");
  const bob = await person("2002");
  const a = await seat(server, alice, clock);
  const b = await seat(server, bob, clock);
  const message = await post(server, a, bob, "à effacer");
  const sentKeys = a.store.openedKeys().filter((key) => key.startsWith("2001|d:"));
  assert.equal(sentKeys.length, 1, "the sender keeps its plaintext under the content digest until the server answers");
  const digest = sentKeys[0].slice("2001|d:".length);
  await recordSent(a.engine, digest, message.id, 5_000);
  assert.deepEqual(a.store.openedKeys().filter((key) => key.startsWith("2001|")), [`2001|m:${message.id}`], "the digest record becomes the message record");
  assert.equal(await read(server, a, message, alice), "à effacer");
  assert.equal(await read(server, b, message, alice, 5_000), "à effacer");
  assert.ok(b.store.openedKeys().includes(`2002|m:${message.id}`));
  await forgetMessages(b.engine, [message.id]);
  assert.ok(!b.store.openedKeys().includes(`2002|m:${message.id}`), "a deleted message leaves no plaintext behind");
  assert.equal(await a.store.purgeOpened("2001", 4_999), 0);
  assert.equal(await a.store.purgeOpened("2001", 5_000), 1, "an expired message is purged");
  const failed = await post(server, a, bob, "jamais envoyé");
  const pending = a.store.openedKeys().find((key) => key.startsWith("2001|d:"));
  assert.ok(pending !== undefined && failed.sealed.keys.length === 1);
  await dropSent(a.engine, pending.slice("2001|d:".length));
  assert.equal(a.store.openedKeys().filter((key) => key.startsWith("2001|")).length, 0, "a refused send leaves no plaintext behind");
});

test("an account holds at most five devices", async () => {
  const server = new FakeServer();
  const clock = { now: 1_000 * DAY_MS };
  const alice = await person("2001");
  for (let index = 0; index < kit.DEVICES_MAX; index += 1) {
    await seat(server, alice, clock);
  }
  await assert.rejects(() => seat(server, alice, clock), DeviceLimitError);
});

test("a device without any bundle blocks the send instead of falling back to v2", async () => {
  const server = new FakeServer();
  const clock = { now: 1_000 * DAY_MS };
  const alice = await person("2001");
  const bob = await person("2002");
  const a = await seat(server, alice, clock);
  const b = await seat(server, bob, clock);
  server.devices.get("2002")!.get(b.device.id)!.spk = null;
  const outcome = await sealV3(a.engine, {
    dmId: DM,
    text: "bloqué",
    files: [],
    senderKeyId: alice.identityKeyId,
    own: a.device,
    participants: [
      { userId: "2001", list: await listOf(server, a, alice), signing: alice.signing.publicJwk },
      { userId: "2002", list: await listOf(server, a, bob), signing: bob.signing.publicJwk },
    ],
  });
  assert.deepEqual(outcome, { status: "blocked", userId: "2002", deviceId: b.device.id });
  const forged = server.devices.get("2002")!.get(b.device.id)!;
  const key = await generateDhPair(false);
  forged.spk = { id: 9, public_key_jwk: key.publicJwk, signature: encodeBase64url(new Uint8Array(64)), created_at: 1 };
  const refused = await sealV3(a.engine, {
    dmId: DM,
    text: "bloqué",
    files: [],
    senderKeyId: alice.identityKeyId,
    own: a.device,
    participants: [
      { userId: "2001", list: await listOf(server, a, alice), signing: alice.signing.publicJwk },
      { userId: "2002", list: await listOf(server, a, bob), signing: bob.signing.publicJwk },
    ],
  });
  assert.equal(refused.status, "blocked", "a signed prekey with a bad signature is not used");
});

test("trust follows the signing key and device changes raise a persistent alert", () => {
  const verified = { keyId: "aaaa", verified: true, signingKeyId: "s1", devices: ["d1"] };
  assert.equal(identityChanged(verified, "aaaa", { keyId: "aaaa", signingKeyId: "s1" }), false);
  assert.equal(identityChanged(verified, "aaaa", { keyId: "aaaa", signingKeyId: "s2" }), true, "a new signing key is a key change");
  assert.equal(identityChanged(verified, "aaaa", { keyId: "aaaa", signingKeyId: null }), true, "a vanished signing key is a key change");
  assert.equal(identityChanged(verified, "aaaa", { keyId: "bbbb", signingKeyId: "s1" }), true);
  const legacyVerified = { keyId: "aaaa", verified: true, signingKeyId: null };
  assert.equal(identityChanged(legacyVerified, "aaaa", { keyId: "aaaa", signingKeyId: "s1" }), true, "a verified peer must check the first signing key");
  const legacyUnverified = { keyId: "aaaa", verified: false, signingKeyId: null };
  assert.equal(identityChanged(legacyUnverified, "aaaa", { keyId: "aaaa", signingKeyId: "s1" }), false);
  assert.deepEqual(adoptedTrust(legacyUnverified, { keyId: "aaaa", signingKeyId: "s1" }, ["d1", "d2"]), {
    keyId: "aaaa",
    verified: false,
    signingKeyId: "s1",
    devices: ["d1", "d2"],
  });
  assert.equal(adoptedTrust(legacyVerified, { keyId: "aaaa", signingKeyId: "s1" }, ["d1"]), null, "a verified peer is never adopted silently");
  assert.deepEqual(adoptedTrust({ keyId: "aaaa", verified: true, signingKeyId: "s1" }, { keyId: "aaaa", signingKeyId: "s1" }, ["d1"]), {
    keyId: "aaaa",
    verified: true,
    signingKeyId: "s1",
    devices: ["d1"],
  });
  assert.equal(adoptedTrust(verified, { keyId: "aaaa", signingKeyId: "s1" }, ["d1", "d9"]), null, "a known baseline is never overwritten silently");
  const changes = deviceChanges(["d1"], ["d1", "d9"]);
  assert.deepEqual(changes, { added: ["d9"], removed: [] });
  assert.equal(deviceAlert("Bob", changes), "Nouvel appareil pour Bob");
  assert.equal(deviceAlert("Bob", deviceChanges(["d1", "d2"], ["d1"])), "Un appareil de Bob a été retiré");
  assert.equal(deviceAlert("Bob", deviceChanges(["d1"], ["d1"])), null);
  assert.equal(deviceAlert("Bob", deviceChanges(undefined, ["d1"])), null, "the first list seen is the baseline");
  assert.match(secretSendBlock("revoked", false, "Bob") ?? "", /retiré/);
  assert.match(secretSendBlock("devices-full", false, "Bob") ?? "", /5 appareils/);
  assert.match(secretSendBlock("needs-upgrade", false, "Bob") ?? "", /confidentialité persistante/);
});
