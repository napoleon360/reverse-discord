import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import {
  BACKUP_ITERATIONS,
  DEVICES_MAX,
  MAX_SKIP,
  MAX_SKIPPED_TOTAL,
  PLAINTEXT_MAX_CHARS,
  SECRET_FILES_MAX,
  associatedData,
  changeIdentityPassphrase,
  contentDigest,
  createIdentityKeys,
  decodeBase64url,
  decodeHeader,
  deriveConversationKey,
  encodeBase64url,
  entryDigest,
  envelopeData,
  exportKeyring,
  generateDhPair,
  generateIdentity,
  generateSigning,
  identitySafetyCode,
  importDhPair,
  importKeyring,
  importSigning,
  keyIdOf,
  openForDevice,
  openText,
  prekeyStatement,
  privateJwkOf,
  ratchetOpen,
  ratchetSeal,
  readBackupFile,
  readDeviceList,
  readEnvelope,
  readSealedV3,
  readWrappedIdentity,
  sealContent,
  sealEnvelope,
  sealForDevices,
  sealText,
  signDeviceList,
  signPrekey,
  unwrapIdentity,
  upgradeIdentity,
  verifyBytes,
  verifyBundle,
  wrapIdentity,
  x3dhInitiate,
  x3dhRespond,
} from "../src/lib/e2ee.ts";
import type {
  BackupFile,
  ContentV3,
  DeviceList,
  DhPair,
  Identity,
  KeySource,
  PrekeyBundle,
  PrivateJwk,
  RatchetSession,
  SealedV3,
  SigningIdentity,
  VerifiedBundle,
} from "../src/lib/e2ee.ts";
import { describeV3, messageTimeMs, v3Placeholder } from "../src/lib/secretGate.ts";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "../../../..");
const RCORD_EPOCH_MS = 1_767_225_600_000n;

function snowflakeAt(ms: number): string {
  return String((BigInt(ms) - RCORD_EPOCH_MS) << 22n);
}
const DM = "5000";
const fresh: KeySource = () => generateDhPair(false);

type Account = { userId: string; identity: Identity; signing: SigningIdentity };

type Device = {
  account: Account;
  id: string;
  pair: DhPair;
  addedAt: number;
  spkId: number;
  spk: DhPair;
  opks: Map<number, DhPair>;
  sessions: Map<string, RatchetSession[]>;
};

async function account(userId: string): Promise<Account> {
  return { userId, identity: await generateIdentity(false), signing: await generateSigning(false) };
}

async function device(owner: Account, addedAt = 1): Promise<Device> {
  const pair = await generateDhPair(false);
  const opks = new Map<number, DhPair>();
  for (let id = 1; id <= 3; id += 1) {
    opks.set(id, await generateDhPair(false));
  }
  return {
    account: owner,
    id: await keyIdOf(pair.publicJwk),
    pair,
    addedAt,
    spkId: 1,
    spk: await generateDhPair(false),
    opks,
    sessions: new Map(),
  };
}

async function listOf(owner: Account, devices: Device[], version = 1): Promise<DeviceList> {
  return {
    v: 3,
    kind: "rcord-e2ee-devices",
    user_id: owner.userId,
    version,
    issued_at: 100,
    identity_key_id: owner.identity.keyId,
    signing_key_id: owner.signing.keyId,
    devices: devices.map((entry) => ({ id: entry.id, key: entry.pair.publicJwk, added_at: entry.addedAt })),
  };
}

async function bundleOf(target: Device, withOpk: boolean): Promise<PrekeyBundle> {
  const opkId = withOpk ? [...target.opks.keys()][0] : undefined;
  return {
    device_id: target.id,
    device_key: target.pair.publicJwk,
    signed_prekey: {
      id: target.spkId,
      public_key_jwk: target.spk.publicJwk,
      signature: await signPrekey(target.account.signing.privateKey, target.account.userId, target.id, target.spkId, target.spk.publicJwk),
    },
    one_time_prekey: opkId === undefined ? null : { id: opkId, public_key_jwk: target.opks.get(opkId)!.publicJwk },
  };
}

async function verified(target: Device, roster: Device[], withOpk = true): Promise<VerifiedBundle> {
  const list = await listOf(target.account, roster);
  const result = await verifyBundle(await bundleOf(target, withOpk), list, target.account.signing.publicJwk);
  assert.ok(result !== null, "bundle verifies");
  return result;
}

function content(text: string, sentAt = 1_000): ContentV3 {
  return { v: 3, text, files: [], id: encodeBase64url(globalThis.crypto.getRandomValues(new Uint8Array(16))), sent_at: sentAt };
}

async function send(from: Device, targets: Device[], text: string, rosters: Map<Device, Device[]>): Promise<SealedV3> {
  const prepared = [];
  for (const target of targets) {
    const known = from.sessions.get(target.id)?.[0] ?? null;
    prepared.push({
      userId: target.account.userId,
      deviceId: target.id,
      session: known,
      bundle: known === null ? await verified(target, rosters.get(target) ?? [target]) : null,
    });
  }
  const outcome = await sealForDevices({
    content: content(text),
    dmId: DM,
    senderKeyId: from.account.identity.keyId,
    own: { userId: from.account.userId, deviceId: from.id, device: from.pair },
    targets: prepared,
    keys: fresh,
    now: 1,
  });
  for (const [deviceId, session] of outcome.sessions) {
    from.sessions.set(deviceId, [session, ...(from.sessions.get(deviceId) ?? []).slice(1)]);
  }
  return outcome.sealed;
}

async function receive(at: Device, sealed: SealedV3, sender: Device): Promise<string | "absent" | "failed"> {
  const opened = await openForDevice({
    sealed,
    dmId: DM,
    authorId: sender.account.userId,
    own: { userId: at.account.userId, deviceId: at.id, device: at.pair },
    sessions: at.sessions.get(sender.id) ?? [],
    sender: { userId: sender.account.userId, deviceId: sender.id, raw: sender.pair.raw },
    spk: (id) => (id === at.spkId ? at.spk : null),
    opk: (id) => at.opks.get(id) ?? null,
    keys: fresh,
    now: 1,
  });
  if (opened.status !== "ok") {
    return opened.status;
  }
  at.sessions.set(sender.id, opened.sessions);
  if (opened.usedOpk !== 0) {
    at.opks.delete(opened.usedOpk);
  }
  return opened.content.text;
}

async function pairOfDevices(): Promise<{ alice: Device; bob: Device; rosters: Map<Device, Device[]> }> {
  const alice = await device(await account("1001"));
  const bob = await device(await account("1002"));
  return { alice, bob, rosters: new Map([[alice, [alice]], [bob, [bob]]]) };
}

function queue(keys: PrivateJwk[]): KeySource {
  let index = 0;
  return () => {
    const next = keys[index];
    index += 1;
    if (next === undefined) {
      throw new Error("the vector key source is exhausted");
    }
    return importDhPair(next);
  };
}

function hexOf(bytes: Uint8Array): string {
  return Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
}

function fromHex(text: string): Uint8Array<ArrayBuffer> {
  return Uint8Array.from(text.match(/.{2}/g) ?? [], (pair) => Number.parseInt(pair, 16));
}

function flipped(text: string, at: number): string {
  const bytes = decodeBase64url(text)!;
  bytes[at] ^= 0x01;
  return encodeBase64url(bytes);
}

test("the versioned JSON vectors replay byte for byte", async () => {
  const vectors = JSON.parse(readFileSync(resolve(ROOT, "docs/protocol/e2ee-v3-vectors.json"), "utf8"));
  assert.equal(vectors.version, 1);
  assert.equal(vectors.kind, "rcord-e2ee-v3-vectors");
  const alice = vectors.users.alice;
  const bob = vectors.users.bob;
  const bobSigning = await importSigning(bob.signing);
  const aliceDevice = await importDhPair(alice.device);
  const bobDevice = await importDhPair(bob.device);
  const bobSpk = await importDhPair(bob.signed_prekey.key);
  const bobOpk = await importDhPair(bob.one_time_prekey.key);
  const bobIdentityId = await keyIdOf(privateJwkOf(bob.identity)!);
  const list = await readDeviceList(bob.device_list, bobSigning.publicJwk, bob.user_id);
  assert.ok(list !== null, "Bob's signed device list verifies");
  assert.equal(list.identity_key_id, bobIdentityId);
  assert.equal(list.devices[0].id, bob.device_id);
  assert.equal(hexOf(prekeyStatement(bob.user_id, bob.device_id, bob.signed_prekey.id, bobSpk.publicJwk)), vectors.signed_prekey_statement);
  const bundle: PrekeyBundle = {
    device_id: bob.device_id,
    device_key: bobDevice.publicJwk,
    signed_prekey: { id: bob.signed_prekey.id, public_key_jwk: bobSpk.publicJwk, signature: bob.signed_prekey.signature },
    one_time_prekey: { id: bob.one_time_prekey.id, public_key_jwk: bobOpk.publicJwk },
  };
  const checked = await verifyBundle(bundle, list, bobSigning.publicJwk);
  assert.ok(checked !== null, "the signed prekey of the vectors verifies");
  const aliceOwn = { userId: alice.user_id, deviceId: alice.device_id, device: aliceDevice };
  const bobOwn = { userId: bob.user_id, deviceId: bob.device_id, device: bobDevice };
  for (const entry of vectors.x3dh) {
    const ephemeral = await importDhPair(entry.ephemeral);
    const target = entry.name === "with_opk" ? checked : { ...checked, opkId: 0, opkRaw: null };
    const initiated = await x3dhInitiate(aliceOwn, target, ephemeral);
    assert.equal(hexOf(initiated.sk), entry.sk, entry.name);
    assert.equal(hexOf(initiated.ad), entry.ad, entry.name);
    const responded = await x3dhRespond(
      { ...bobOwn, spk: bobSpk, opk: entry.name === "with_opk" ? bobOpk : null },
      { userId: alice.user_id, deviceId: alice.device_id, deviceRaw: aliceDevice.raw },
      ephemeral.raw,
    );
    assert.equal(hexOf(responded.sk), entry.sk, `${entry.name} responder`);
  }
  const keys = { alice: queue(vectors.conversation.alice_keys), bob: queue(vectors.conversation.bob_keys) };
  let aliceSession: RatchetSession | null = null;
  let bobSessions: RatchetSession[] = [];
  for (const message of vectors.conversation.messages) {
    const fromAlice = message.from === "alice";
    const own = fromAlice ? aliceOwn : bobOwn;
    const sealed = await sealForDevices({
      content: message.content,
      dmId: vectors.dm_id,
      senderKeyId: fromAlice ? await keyIdOf(privateJwkOf(alice.identity)!) : bobIdentityId,
      own,
      targets: [
        fromAlice
          ? { userId: bob.user_id, deviceId: bob.device_id, session: aliceSession, bundle: checked }
          : { userId: alice.user_id, deviceId: alice.device_id, session: bobSessions[0], bundle: null },
      ],
      keys: fromAlice ? keys.alice : keys.bob,
      now: 0,
      fixed: { key: fromHex(message.content_key), nonce: fromHex(message.nonce) },
    });
    assert.deepEqual(sealed.sealed, message.sealed, `sealed bytes of « ${message.content.text} »`);
    const opened = await openForDevice({
      sealed: message.sealed,
      dmId: vectors.dm_id,
      authorId: message.author_id,
      own: fromAlice ? bobOwn : aliceOwn,
      sessions: fromAlice ? bobSessions : aliceSession === null ? [] : [aliceSession],
      sender: fromAlice
        ? { userId: alice.user_id, deviceId: alice.device_id, raw: aliceDevice.raw }
        : { userId: bob.user_id, deviceId: bob.device_id, raw: bobDevice.raw },
      spk: (id) => (id === bob.signed_prekey.id ? bobSpk : null),
      opk: (id) => (id === bob.one_time_prekey.id ? bobOpk : null),
      keys: fromAlice ? keys.bob : keys.alice,
      now: 0,
    });
    assert.equal(opened.status, "ok");
    assert.ok(opened.status === "ok");
    assert.deepEqual(opened.content, message.content);
    if (fromAlice) {
      aliceSession = sealed.sessions.get(bob.device_id)!;
      bobSessions = opened.sessions;
    } else {
      bobSessions = [sealed.sessions.get(alice.device_id)!, ...bobSessions.slice(1)];
      aliceSession = opened.sessions[0];
    }
  }
});

test("X3DH agrees on both sides with and without a one-time prekey", async () => {
  const { alice, bob } = await pairOfDevices();
  const aliceOwn = { userId: "1001", deviceId: alice.id, device: alice.pair };
  const peer = { userId: "1001", deviceId: alice.id, deviceRaw: alice.pair.raw };
  const withOpk = await verified(bob, [bob], true);
  const withoutOpk = await verified(bob, [bob], false);
  assert.equal(withoutOpk.opkRaw, null);
  const ephemeral = await generateDhPair(false);
  const a1 = await x3dhInitiate(aliceOwn, withOpk, ephemeral);
  const b1 = await x3dhRespond({ userId: "1002", deviceId: bob.id, device: bob.pair, spk: bob.spk, opk: bob.opks.get(withOpk.opkId)! }, peer, ephemeral.raw);
  assert.equal(hexOf(a1.sk), hexOf(b1.sk));
  assert.equal(hexOf(a1.ad), hexOf(b1.ad));
  const a2 = await x3dhInitiate(aliceOwn, withoutOpk, ephemeral);
  const b2 = await x3dhRespond({ userId: "1002", deviceId: bob.id, device: bob.pair, spk: bob.spk, opk: null }, peer, ephemeral.raw);
  assert.equal(hexOf(a2.sk), hexOf(b2.sk));
  assert.notEqual(hexOf(a1.sk), hexOf(a2.sk), "the one-time prekey changes the shared secret");
  const wrongOpk = await x3dhRespond({ userId: "1002", deviceId: bob.id, device: bob.pair, spk: bob.spk, opk: await generateDhPair(false) }, peer, ephemeral.raw);
  assert.notEqual(hexOf(wrongOpk.sk), hexOf(a1.sk));
  const { alice: carol, rosters } = await pairOfDevices();
  rosters.set(bob, [bob]);
  const sealed = await send(carol, [bob], "repli sur la seule pré-clé signée", new Map([[bob, [bob]]]));
  bob.opks.clear();
  assert.equal(await receive(bob, sealed, carol), "failed", "a consumed one-time prekey cannot be used twice");
  const lone = await device(bob.account);
  lone.opks.clear();
  const sealedWithout = await sealForDevices({
    content: content("sans pré-clé à usage unique"),
    dmId: DM,
    senderKeyId: carol.account.identity.keyId,
    own: { userId: carol.account.userId, deviceId: carol.id, device: carol.pair },
    targets: [{ userId: lone.account.userId, deviceId: lone.id, session: null, bundle: await verified(lone, [lone], false) }],
    keys: fresh,
    now: 1,
  });
  assert.equal(decodeHeader(decodeBase64url(sealedWithout.sealed.keys[0].header)!)?.prekey?.opkId, 0);
  assert.equal(await receive(lone, sealedWithout.sealed, carol), "sans pré-clé à usage unique");
});

test("fifty alternated exchanges keep both ratchets in step", async () => {
  const { alice, bob, rosters } = await pairOfDevices();
  const ratchetKeys = new Set<string>();
  for (let round = 0; round < 50; round += 1) {
    const [from, to] = round % 2 === 0 ? [alice, bob] : [bob, alice];
    const text = `échange ${round}`;
    const sealed = await send(from, [to], text, rosters);
    const header = decodeHeader(decodeBase64url(sealed.keys[0].header)!)!;
    ratchetKeys.add(encodeBase64url(header.dh));
    assert.equal(header.prekey === null, round > 0, `prekey header only before the first answer (${round})`);
    assert.equal(await receive(to, sealed, from), text);
  }
  assert.equal(ratchetKeys.size, 50, "every turn brings a fresh ratchet key");
});

test("out-of-order messages open and their skipped keys are erased after use", async () => {
  const { alice, bob, rosters } = await pairOfDevices();
  const first = await send(alice, [bob], "zéro", rosters);
  assert.equal(await receive(bob, first, alice), "zéro");
  const sealed: SealedV3[] = [];
  for (let index = 1; index <= 5; index += 1) {
    sealed.push(await send(alice, [bob], `message ${index}`, rosters));
  }
  for (const index of [3, 1, 5, 2, 4]) {
    assert.equal(await receive(bob, sealed[index - 1], alice), `message ${index}`);
  }
  assert.equal(bob.sessions.get(alice.id)![0].skipped.length, 0, "no skipped key is kept once used");
  const answer = await send(bob, [alice], "réponse", rosters);
  const late = await send(alice, [bob], "après la réponse", rosters);
  assert.equal(await receive(alice, answer, bob), "réponse");
  assert.equal(await receive(bob, late, alice), "après la réponse");
});

test("a replayed message is refused and leaves the session intact", async () => {
  const { alice, bob, rosters } = await pairOfDevices();
  const sealed = await send(alice, [bob], "une seule fois", rosters);
  assert.equal(await receive(bob, sealed, alice), "une seule fois");
  const before = bob.sessions.get(alice.id)![0];
  assert.equal(await receive(bob, sealed, alice), "failed");
  assert.equal(bob.sessions.get(alice.id)![0], before, "a refused message changes nothing");
  const digestA = await entryDigest(sealed.sender_device_id, sealed.keys[0]);
  const digestB = await entryDigest(sealed.sender_device_id, { ...sealed.keys[0] });
  assert.equal(digestA, digestB, "a replay is recognised by its digest");
  const next = await send(alice, [bob], "la suite", rosters);
  assert.equal(await receive(bob, next, alice), "la suite");
});

test("a single flipped bit anywhere is refused without corrupting the session", async () => {
  const { alice, bob, rosters } = await pairOfDevices();
  const warm = await send(alice, [bob], "chauffe", rosters);
  assert.equal(await receive(bob, warm, alice), "chauffe");
  const sealed = await send(alice, [bob], "intact", rosters);
  const entry = sealed.keys[0];
  const variants: SealedV3[] = [
    { ...sealed, ciphertext: flipped(sealed.ciphertext, 3) },
    { ...sealed, nonce: flipped(sealed.nonce, 0) },
    { ...sealed, keys: [{ ...entry, key: flipped(entry.key, 5) }] },
    { ...sealed, keys: [{ ...entry, header: flipped(entry.header, 40) }] },
    { ...sealed, keys: [{ ...entry, header: flipped(entry.header, 88) }] },
    { ...sealed, sender_key_id: "0000000000000000" },
  ];
  for (const variant of variants) {
    assert.equal(await receive(bob, variant, alice), "failed");
  }
  assert.equal(await receive(bob, sealed, alice), "intact");
});

test("forward secrecy: a stolen current state cannot open an earlier message", async () => {
  const { alice, bob, rosters } = await pairOfDevices();
  const early = await send(alice, [bob], "secret d'hier", rosters);
  assert.equal(await receive(bob, early, alice), "secret d'hier");
  const later = await send(bob, [alice], "réponse", rosters);
  assert.equal(await receive(alice, later, bob), "réponse");
  const stolen = structuredClone(bob.sessions.get(alice.id)!);
  assert.equal(stolen[0].skipped.length, 0, "no message key of the past is kept");
  const thief: Device = { ...bob, sessions: new Map([[alice.id, stolen]]), opks: new Map() };
  assert.equal(await receive(thief, early, alice), "failed", "the old message stays unreadable");
});

test("self-healing: a compromised state stops reading after one round trip", async () => {
  const { alice, bob, rosters } = await pairOfDevices();
  const opening = await send(alice, [bob], "ouverture", rosters);
  assert.equal(await receive(bob, opening, alice), "ouverture");
  const reply = await send(bob, [alice], "réponse", rosters);
  assert.equal(await receive(alice, reply, bob), "réponse");
  const leaked = structuredClone(bob.sessions.get(alice.id)!);
  const spy: Device = { ...bob, sessions: new Map([[alice.id, leaked]]), opks: new Map() };
  const sameChain = await send(alice, [bob], "encore lisible par l'espion", rosters);
  assert.equal(await receive(spy, structuredClone(sameChain), alice), "encore lisible par l'espion");
  assert.equal(await receive(bob, sameChain, alice), "encore lisible par l'espion");
  const healing = await send(bob, [alice], "nouvelle clé de cliquet", rosters);
  assert.equal(await receive(alice, healing, bob), "nouvelle clé de cliquet");
  const healed = await send(alice, [bob], "illisible pour l'espion", rosters);
  assert.equal(await receive(spy, healed, alice), "failed", "the leaked state no longer follows the conversation");
  assert.equal(await receive(bob, healed, alice), "illisible pour l'espion");
});

test("skipped keys are capped at 1 000 per chain and 5 000 per session", async () => {
  const { alice, bob, rosters } = await pairOfDevices();
  const opening = await send(alice, [bob], "départ", rosters);
  assert.equal(await receive(bob, opening, alice), "départ");
  const own = { userId: alice.account.userId, deviceId: alice.id, device: alice.pair };
  let session = alice.sessions.get(bob.id)![0];
  const key = globalThis.crypto.getRandomValues(new Uint8Array(32));
  const digest = globalThis.crypto.getRandomValues(new Uint8Array(32));
  const seals: { header: Uint8Array<ArrayBuffer>; wrapped: Uint8Array<ArrayBuffer> }[] = [];
  for (let index = 0; index <= MAX_SKIP + 1; index += 1) {
    const sealed = await ratchetSeal(session, key, digest, own.deviceId, bob.id);
    session = sealed.session;
    seals.push({ header: sealed.header, wrapped: sealed.wrapped });
  }
  const bobSession = bob.sessions.get(alice.id)![0];
  await assert.rejects(ratchetOpen(bobSession, seals[MAX_SKIP + 1].header, seals[MAX_SKIP + 1].wrapped, digest, fresh), /too many skipped/);
  const jumped = await ratchetOpen(bobSession, seals[MAX_SKIP].header, seals[MAX_SKIP].wrapped, digest, fresh);
  assert.equal(jumped.session.skipped.length, MAX_SKIP);
  const back = await ratchetOpen(jumped.session, seals[0].header, seals[0].wrapped, digest, fresh);
  assert.equal(back.session.skipped.length, MAX_SKIP - 1, "a used skipped key is erased");
  await assert.rejects(ratchetOpen(back.session, seals[0].header, seals[0].wrapped, digest, fresh));
  const crowded: RatchetSession = {
    ...back.session,
    skipped: Array.from({ length: MAX_SKIPPED_TOTAL - 1 }, (_, n) => ({ dh: `ancienne-${Math.floor(n / 900)}`, n, mk: new Uint8Array(32) })),
  };
  const capped = await ratchetSeal(session, key, digest, own.deviceId, bob.id);
  const third = await ratchetSeal(capped.session, key, digest, own.deviceId, bob.id);
  const trimmed = await ratchetOpen(crowded, third.header, third.wrapped, digest, fresh);
  assert.equal(trimmed.session.skipped.length, MAX_SKIPPED_TOTAL, "the session never keeps more than 5 000 keys");
  assert.equal(trimmed.session.skipped[0].n, 1, "the oldest skipped key is dropped first");
});

test("three devices per person all read every message, including the sender's other devices", async () => {
  const aliceAccount = await account("1001");
  const bobAccount = await account("1002");
  const alices = [await device(aliceAccount), await device(aliceAccount), await device(aliceAccount)];
  const bobs = [await device(bobAccount), await device(bobAccount), await device(bobAccount)];
  const rosters = new Map<Device, Device[]>();
  for (const entry of alices) {
    rosters.set(entry, alices);
  }
  for (const entry of bobs) {
    rosters.set(entry, bobs);
  }
  const fromAlice = await send(alices[0], [...bobs, alices[1], alices[2]], "à tous vos appareils", rosters);
  assert.equal(fromAlice.keys.length, 5);
  for (const reader of [...bobs, alices[1], alices[2]]) {
    assert.equal(await receive(reader, fromAlice, alices[0]), "à tous vos appareils");
  }
  assert.equal(await receive(alices[0], fromAlice, alices[0]), "absent", "the sending device keeps its own plaintext");
  const fromBob = await send(bobs[1], [...alices, bobs[0], bobs[2]], "réponse depuis le deuxième appareil", rosters);
  for (const reader of [...alices, bobs[0], bobs[2]]) {
    assert.equal(await receive(reader, fromBob, bobs[1]), "réponse depuis le deuxième appareil");
  }
  const again = await send(alices[2], [...bobs, alices[0], alices[1]], "et encore", rosters);
  for (const reader of [...bobs, alices[0], alices[1]]) {
    assert.equal(await receive(reader, again, alices[2]), "et encore");
  }
  assert.equal(DEVICES_MAX, 5);
});

test("a new device reads v1 and v2 history with the restored key but not earlier v3 messages", async () => {
  const aliceAccount = await account("1001");
  const bobAccount = await account("1002");
  const legacyAlice = await generateIdentity(true);
  const bobIdentity = await generateIdentity(true);
  const bobKey = await deriveConversationKey(bobIdentity.privateKey, bobIdentity.publicJwk, legacyAlice.publicJwk, DM);
  const v1 = await sealText(bobKey, "historique v1", associatedData(DM, "1002", bobIdentity.keyId), bobIdentity.keyId);
  const v2 = await sealEnvelope(bobKey, { v: 2, text: "historique v2", files: [] }, envelopeData(DM, "1002", bobIdentity.keyId), bobIdentity.keyId);
  const aliceOld = await device(aliceAccount, 10);
  const bob = await device(bobAccount, 10);
  const rosters = new Map<Device, Device[]>([[aliceOld, [aliceOld]], [bob, [bob]]]);
  const earlier = await send(bob, [aliceOld], "v3 avant le nouvel appareil", rosters);
  const secret = privateJwkOf(await globalThis.crypto.subtle.exportKey("jwk", legacyAlice.privateKey))!;
  const file = await exportKeyring({ userId: "1001", secrets: { dh: secret, sig: null }, peers: [], trust: [], createdAt: 5 }, "une phrase assez longue");
  const restored = await importKeyring(readBackupFile(JSON.stringify(file)) as BackupFile, "une phrase assez longue", "1001");
  assert.equal(restored.identity.privateKey.extractable, false, "the restored identity is not extractable");
  const restoredKey = await deriveConversationKey(restored.identity.privateKey, restored.identity.publicJwk, bobIdentity.publicJwk, DM);
  assert.equal(await openText(restoredKey, v1, associatedData(DM, "1002", bobIdentity.keyId)), "historique v1");
  assert.equal(readEnvelope(await openText(restoredKey, v2, envelopeData(DM, "1002", bobIdentity.keyId)))?.text, "historique v2");
  const addedAtSecs = 1_800_000_000;
  const fresh4 = await device(aliceAccount, addedAtSecs);
  assert.equal(await receive(fresh4, earlier, bob), "absent");
  const before = snowflakeAt((addedAtSecs - 90) * 1000);
  const justBefore = snowflakeAt(addedAtSecs * 1000 - 1);
  const later = snowflakeAt(addedAtSecs * 1000 + 500);
  assert.equal(messageTimeMs(before), (addedAtSecs - 90) * 1000, "snowflake times are read back in milliseconds");
  assert.equal(describeV3("absent", before, fresh4.addedAt), "predates");
  assert.equal(describeV3("absent", justBefore, fresh4.addedAt), "predates", "device times in seconds are compared in milliseconds");
  assert.equal(v3Placeholder("predates"), "🔒 Les messages antérieurs à cet appareil ne peuvent pas être déchiffrés ici.");
  assert.equal(describeV3("absent", later, fresh4.addedAt), "elsewhere");
  assert.equal(describeV3("failed", before, fresh4.addedAt), "unreadable");
  assert.equal(describeV3("replayed", before, fresh4.addedAt), "replayed");
  assert.equal(describeV3("absent", "pas un identifiant", fresh4.addedAt), "predates", "an unreadable id never claims a later time");
  rosters.set(aliceOld, [aliceOld, fresh4]);
  rosters.set(fresh4, [aliceOld, fresh4]);
  const after = await send(bob, [aliceOld, fresh4], "après l'ajout", rosters);
  assert.equal(await receive(fresh4, after, bob), "après l'ajout");
  assert.equal(await receive(aliceOld, after, bob), "après l'ajout");
});

test("signed prekeys and device lists are verified and any forgery is refused", async () => {
  const owner = await account("1002");
  const first = await device(owner);
  const second = await device(owner);
  const list = await listOf(owner, [first, second], 3);
  const signed = await signDeviceList(list, owner.signing.privateKey);
  assert.deepEqual(await readDeviceList(signed, owner.signing.publicJwk, "1002"), list);
  assert.equal(await readDeviceList(signed, owner.signing.publicJwk, "1003"), null, "another account");
  const stranger = await generateSigning(false);
  assert.equal(await readDeviceList(signed, stranger.publicJwk, "1002"), null, "another signing key");
  const forged = { ...signed, payload: encodeBase64url(new TextEncoder().encode(JSON.stringify({ ...list, version: 4 }))) };
  assert.equal(await readDeviceList(forged, owner.signing.publicJwk, "1002"), null, "an edited payload");
  const resigned = await signDeviceList({ ...list, devices: [{ ...list.devices[0], id: "0000000000000000" }] }, owner.signing.privateKey);
  assert.equal(await readDeviceList(resigned, owner.signing.publicJwk, "1002"), null, "a device id that is not its key id");
  const crowded = await signDeviceList(
    { ...list, devices: await Promise.all(Array.from({ length: DEVICES_MAX + 1 }, async () => {
      const extra = await generateDhPair(false);
      return { id: await keyIdOf(extra.publicJwk), key: extra.publicJwk, added_at: 1 };
    })) },
    owner.signing.privateKey,
  );
  assert.equal(await readDeviceList(crowded, owner.signing.publicJwk, "1002"), null, "more than five devices");
  const bundle = await bundleOf(first, true);
  assert.ok((await verifyBundle(bundle, list, owner.signing.publicJwk)) !== null);
  assert.equal(await verifyBundle({ ...bundle, signed_prekey: { ...bundle.signed_prekey, id: 2 } }, list, owner.signing.publicJwk), null, "a prekey id that was not signed");
  assert.equal(await verifyBundle({ ...bundle, device_id: second.id }, list, owner.signing.publicJwk), null, "a device key that does not match the list");
  const foreign = await signPrekey(stranger.privateKey, "1002", first.id, 1, first.spk.publicJwk);
  assert.equal(await verifyBundle({ ...bundle, signed_prekey: { ...bundle.signed_prekey, signature: foreign } }, list, owner.signing.publicJwk), null, "a prekey signed by another key");
  const outsider = await device(owner);
  assert.equal(await verifyBundle(await bundleOf(outsider, true), list, owner.signing.publicJwk), null, "a device outside the signed list");
  const statement = prekeyStatement("1002", first.id, 1, first.spk.publicJwk);
  const raw = decodeBase64url(bundle.signed_prekey.signature)!;
  assert.equal(await verifyBytes(owner.signing.publicJwk, statement, raw), true);
  assert.equal(await verifyBytes(owner.signing.publicJwk, statement, raw.slice(0, 63)), false);
});

test("the identity keys are wrapped once by the recovery phrase and never extractable afterwards", async () => {
  const created = await createIdentityKeys("1001", "une phrase de récupération");
  assert.equal(created.identity.privateKey.extractable, false);
  assert.equal(created.signing.privateKey.extractable, false);
  await assert.rejects(globalThis.crypto.subtle.exportKey("jwk", created.identity.privateKey));
  await assert.rejects(globalThis.crypto.subtle.exportKey("jwk", created.signing.privateKey));
  assert.ok(created.wrapped !== null);
  assert.equal(created.wrapped.iterations, BACKUP_ITERATIONS);
  const text = JSON.stringify(created.wrapped);
  assert.ok(!text.includes(created.identity.publicJwk.x) && !text.includes(created.signing.publicJwk.x));
  const secrets = await unwrapIdentity(created.wrapped, "une phrase de récupération", "1001");
  assert.equal(await keyIdOf(secrets.dh), created.identity.keyId);
  assert.equal(await keyIdOf(secrets.sig!), created.signing.keyId);
  await assert.rejects(unwrapIdentity(created.wrapped, "une autre phrase", "1001"), /incorrecte/);
  await assert.rejects(unwrapIdentity(created.wrapped, "une phrase de récupération", "1002"));
  assert.equal(readWrappedIdentity({ ...created.wrapped, iterations: 310_000 }), null, "the floor is checked at import");
  await assert.rejects(unwrapIdentity({ ...created.wrapped, iterations: 599_999 }, "une phrase de récupération", "1001"), /600 000/);
  await assert.rejects(wrapIdentity("1001", secrets, "une phrase de récupération", 1_000), /600 000/);
  await assert.rejects(changeIdentityPassphrase(created.wrapped, "mauvaise ancienne phrase", "une nouvelle phrase", "1001"), /incorrecte/);
  const changed = await changeIdentityPassphrase(created.wrapped, "une phrase de récupération", "une nouvelle phrase", "1001");
  assert.equal(await keyIdOf((await unwrapIdentity(changed, "une nouvelle phrase", "1001")).dh), created.identity.keyId);
  await assert.rejects(unwrapIdentity(changed, "une phrase de récupération", "1001"));
  const bare = await createIdentityKeys("1001", null);
  assert.equal(bare.wrapped, null);
  assert.equal(bare.identity.privateKey.extractable, false);
  assert.equal(bare.signing.privateKey.extractable, false);
  const legacy = await generateIdentity(true);
  const upgraded = await upgradeIdentity("1001", legacy, "une phrase de récupération");
  assert.equal(upgraded.identity.keyId, legacy.keyId, "the existing ECDH identity is kept");
  assert.equal(upgraded.identity.privateKey.extractable, false);
  assert.equal(upgraded.signing.privateKey.extractable, false);
  const quiet = await upgradeIdentity("1001", await generateIdentity(true), null);
  assert.equal(quiet.wrapped, null);
  assert.equal(quiet.identity.privateKey.extractable, false);
  const file = await exportKeyring({ userId: "1001", secrets, peers: [], trust: [], createdAt: 7 }, "une phrase de récupération");
  const restored = await importKeyring(readBackupFile(JSON.stringify(file)) as BackupFile, "une phrase de récupération", "1001");
  assert.equal(restored.signing?.keyId, created.signing.keyId, "the backup carries the signing key");
  assert.equal(restored.signing?.privateKey.extractable, false);
});

test("a protected identity without a signing key is upgraded with its own recovery phrase", async () => {
  const legacy = await generateIdentity(true);
  const dh = privateJwkOf(await globalThis.crypto.subtle.exportKey("jwk", legacy.privateKey))!;
  const wrapped = await wrapIdentity("1001", { dh, sig: null }, "une phrase assez longue");
  const locked = await importKeyring(
    readBackupFile(JSON.stringify(await exportKeyring({ userId: "1001", secrets: { dh, sig: null }, peers: [], trust: [], createdAt: 1 }, "une phrase assez longue"))) as BackupFile,
    "une phrase assez longue",
    "1001",
  );
  assert.equal(locked.identity.privateKey.extractable, false);
  await assert.rejects(() => upgradeIdentity("1001", locked.identity, "une phrase assez longue"), /exportable/);
  const opened = await unwrapIdentity(wrapped, "une phrase assez longue", "1001");
  const upgraded = await upgradeIdentity("1001", locked.identity, "une phrase assez longue", opened.dh);
  assert.equal(upgraded.identity.keyId, legacy.keyId, "the identity key is kept");
  assert.ok(upgraded.wrapped !== null);
  const both = await unwrapIdentity(upgraded.wrapped, "une phrase assez longue", "1001");
  assert.equal(both.dh.d, dh.d);
  assert.ok(both.sig !== null && (await keyIdOf({ kty: "EC", crv: "P-256", x: both.sig.x, y: both.sig.y })) === upgraded.signing.keyId);
  assert.equal(upgraded.signing.privateKey.extractable, false);
});

test("the safety code covers the signing keys and changes with either key", async () => {
  const alice = await account("1001");
  const bob = await account("1002");
  const left = { user: "1001", dh: alice.identity.publicJwk, sig: alice.signing.publicJwk };
  const right = { user: "1002", dh: bob.identity.publicJwk, sig: bob.signing.publicJwk };
  const code = await identitySafetyCode(left, right, 20);
  assert.deepEqual(await identitySafetyCode(right, left, 20), code, "both sides compute the same code");
  assert.equal(code.digits.length, 60);
  const resigned = await identitySafetyCode(left, { ...right, sig: (await generateSigning(false)).publicJwk }, 20);
  assert.notEqual(resigned.digits, code.digits);
  const legacy = await identitySafetyCode({ ...left, sig: null }, { ...right, sig: null }, 20);
  assert.notEqual(legacy.digits, code.digits);
});

test("the worst-case v3 content fits E2EE_CIPHERTEXT_MAX_CHARS with ten recipient devices", async () => {
  const source = readFileSync(resolve(ROOT, "crates/rcord-proto/src/e2ee.rs"), "utf8");
  const devices = readFileSync(resolve(ROOT, "crates/rcord-proto/src/e2ee_devices.rs"), "utf8");
  const limit = Number(/E2EE_CIPHERTEXT_MAX_CHARS: usize = ([0-9_]+);/.exec(source)?.[1].replaceAll("_", ""));
  const keysMax = Number(/E2EE_DEVICE_KEYS_MAX: usize = ([0-9_]+);/.exec(devices)?.[1].replaceAll("_", ""));
  assert.equal(Number(/E2EE_DEVICES_MAX: usize = ([0-9_]+);/.exec(devices)?.[1]), DEVICES_MAX);
  assert.ok(limit > 0 && keysMax === 10);
  const surrogate = "\ud800";
  const worst: ContentV3 = {
    v: 3,
    text: "\u0001".repeat(PLAINTEXT_MAX_CHARS),
    files: Array.from({ length: SECRET_FILES_MAX }, (_, index) => ({
      id: String(18_446_744_073_709_551_000n + BigInt(index)),
      key: encodeBase64url(new Uint8Array(32)),
      iv: encodeBase64url(new Uint8Array(12)),
      name: surrogate.repeat(120),
      type: "\u0001".repeat(100),
      size: 2 ** 40,
      digest: encodeBase64url(new Uint8Array(32)),
      spoiler: true,
      format: 2,
      fid: encodeBase64url(new Uint8Array(16)),
      chunk: 4_194_304,
    })),
    id: encodeBase64url(new Uint8Array(16)),
    sent_at: 99_999_999_999_999,
  };
  const sealedContent = await sealContent(worst, new Uint8Array(8));
  assert.ok(encodeBase64url(sealedContent.ciphertext).length <= limit, `${encodeBase64url(sealedContent.ciphertext).length} > ${limit}`);
  const { alice } = await pairOfDevices();
  const targets = [];
  const rosterAccount = await account("1002");
  for (let index = 0; index < keysMax; index += 1) {
    const target = await device(rosterAccount);
    targets.push({ userId: "1002", deviceId: target.id, session: null, bundle: await verified(target, [target]) });
  }
  const sealed = await sealForDevices({
    content: worst,
    dmId: "18446744073709551615",
    senderKeyId: alice.account.identity.keyId,
    own: { userId: "1001", deviceId: alice.id, device: alice.pair },
    targets,
    keys: fresh,
    now: 1,
  });
  assert.ok(sealed.sealed.ciphertext.length <= limit);
  assert.equal(readSealedV3(sealed.sealed)?.keys.length, keysMax);
  const body = JSON.stringify({ content: "", encrypted: sealed.sealed, attachment_ids: [], reply_to: "18446744073709551615" });
  assert.ok(body.length < limit + 6_000, `whole body ${body.length}`);
  assert.equal(await contentDigest(sealedContent.nonce, sealedContent.ciphertext).then((digest) => digest.length), 32);
});
