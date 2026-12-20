import { writeFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const e2ee = await import(pathToFileURL(resolve(root, "src/lib/e2ee.ts")).href);
const target = resolve(root, "../../../docs/protocol/e2ee-v3-vectors.json");
const subtle = globalThis.crypto.subtle;

const ALICE = "1001";
const BOB = "1002";
const DM = "5000";

function hexOf(bytes) {
  return Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
}

async function secret(key) {
  const jwk = await subtle.exportKey("jwk", key);
  return { kty: "EC", crv: "P-256", x: jwk.x, y: jwk.y, d: jwk.d };
}

function recorder(log) {
  return async () => {
    const pair = await e2ee.generateDhPair(true);
    log.push(await secret(pair.privateKey));
    return pair;
  };
}

function random(length) {
  return globalThis.crypto.getRandomValues(new Uint8Array(length));
}

const aliceSigning = await e2ee.generateSigning(true);
const bobSigning = await e2ee.generateSigning(true);
const aliceIdentity = await e2ee.generateIdentity(true);
const bobIdentity = await e2ee.generateIdentity(true);
const aliceDevice = await e2ee.generateDhPair(true);
const bobDevice = await e2ee.generateDhPair(true);
const bobSpk = await e2ee.generateDhPair(true);
const bobOpk = await e2ee.generateDhPair(true);
const aliceDeviceId = await e2ee.keyIdOf(aliceDevice.publicJwk);
const bobDeviceId = await e2ee.keyIdOf(bobDevice.publicJwk);
const SPK_ID = 7;
const OPK_ID = 42;

async function listOf(user, identity, signing, device, deviceId) {
  const list = {
    v: 3,
    kind: "rcord-e2ee-devices",
    user_id: user,
    version: 1,
    issued_at: 1_900_000_000,
    identity_key_id: identity.keyId,
    signing_key_id: signing.keyId,
    devices: [{ id: deviceId, key: device.publicJwk, added_at: 1_900_000_000 }],
  };
  return { list, signed: await e2ee.signDeviceList(list, signing.privateKey) };
}

const aliceList = await listOf(ALICE, aliceIdentity, aliceSigning, aliceDevice, aliceDeviceId);
const bobList = await listOf(BOB, bobIdentity, bobSigning, bobDevice, bobDeviceId);
const spkSignature = await e2ee.signPrekey(bobSigning.privateKey, BOB, bobDeviceId, SPK_ID, bobSpk.publicJwk);
const bundle = {
  device_id: bobDeviceId,
  device_key: bobDevice.publicJwk,
  signed_prekey: { id: SPK_ID, public_key_jwk: bobSpk.publicJwk, signature: spkSignature },
  one_time_prekey: { id: OPK_ID, public_key_jwk: bobOpk.publicJwk },
};
const verified = await e2ee.verifyBundle(bundle, bobList.list, bobSigning.publicJwk);
const aliceOwn = { userId: ALICE, deviceId: aliceDeviceId, device: aliceDevice };
const bobOwn = { userId: BOB, deviceId: bobDeviceId, device: bobDevice };

const x3dh = [];
for (const [name, opk] of [
  ["with_opk", true],
  ["without_opk", false],
]) {
  const ephemeral = await e2ee.generateDhPair(true);
  const agreed = await e2ee.x3dhInitiate(aliceOwn, opk ? verified : { ...verified, opkId: 0, opkRaw: null }, ephemeral);
  x3dh.push({ name, ephemeral: await secret(ephemeral.privateKey), sk: hexOf(agreed.sk), ad: hexOf(agreed.ad) });
}

const aliceKeys = [];
const bobKeys = [];
const keySources = { alice: recorder(aliceKeys), bob: recorder(bobKeys) };
const texts = [
  ["alice", "Bonjour Bob, premier message avec pré-clé."],
  ["alice", "Deuxième message avant toute réponse."],
  ["bob", "Bien reçu, voici ma réponse."],
  ["alice", "Le cliquet a tourné de ton côté."],
  ["bob", "Et du mien aussi : fin de l'échange. 🔐"],
];
const sessions = { alice: null, bob: [] };
const messages = [];
let clock = 1_900_000_100;
for (const [index, [from, text]] of texts.entries()) {
  const contentKey = random(32);
  const nonce = random(12);
  const content = { v: 3, text, files: [], id: e2ee.encodeBase64url(random(16)), sent_at: clock * 1000 };
  clock += 60;
  if (from === "alice") {
    const outcome = await e2ee.sealForDevices({
      content,
      dmId: DM,
      senderKeyId: aliceIdentity.keyId,
      own: aliceOwn,
      targets: [{ userId: BOB, deviceId: bobDeviceId, session: sessions.alice, bundle: verified }],
      keys: keySources.alice,
      now: clock,
      fixed: { key: contentKey, nonce },
    });
    sessions.alice = outcome.sessions.get(bobDeviceId);
    const opened = await e2ee.openForDevice({
      sealed: outcome.sealed,
      dmId: DM,
      authorId: ALICE,
      own: bobOwn,
      sessions: sessions.bob,
      sender: { userId: ALICE, deviceId: aliceDeviceId, raw: aliceDevice.raw },
      spk: (id) => (id === SPK_ID ? bobSpk : null),
      opk: (id) => (id === OPK_ID ? bobOpk : null),
      keys: keySources.bob,
      now: clock,
    });
    if (opened.status !== "ok") {
      throw new Error(`message ${index} did not open`);
    }
    sessions.bob = opened.sessions;
    messages.push({ from, author_id: ALICE, content, content_key: hexOf(contentKey), nonce: hexOf(nonce), sealed: outcome.sealed });
  } else {
    const outcome = await e2ee.sealForDevices({
      content,
      dmId: DM,
      senderKeyId: bobIdentity.keyId,
      own: bobOwn,
      targets: [{ userId: ALICE, deviceId: aliceDeviceId, session: sessions.bob[0], bundle: null }],
      keys: keySources.bob,
      now: clock,
      fixed: { key: contentKey, nonce },
    });
    sessions.bob = [outcome.sessions.get(aliceDeviceId), ...sessions.bob.slice(1)];
    const opened = await e2ee.openForDevice({
      sealed: outcome.sealed,
      dmId: DM,
      authorId: BOB,
      own: aliceOwn,
      sessions: [sessions.alice],
      sender: { userId: BOB, deviceId: bobDeviceId, raw: bobDevice.raw },
      spk: () => null,
      opk: () => null,
      keys: keySources.alice,
      now: clock,
    });
    if (opened.status !== "ok") {
      throw new Error(`message ${index} did not open`);
    }
    sessions.alice = opened.sessions[0];
    messages.push({ from, author_id: BOB, content, content_key: hexOf(contentKey), nonce: hexOf(nonce), sealed: outcome.sealed });
  }
}

const vectors = {
  version: 1,
  kind: "rcord-e2ee-v3-vectors",
  dm_id: DM,
  users: {
    alice: {
      user_id: ALICE,
      identity: await secret(aliceIdentity.privateKey),
      signing: await secret(aliceSigning.privateKey),
      device: await secret(aliceDevice.privateKey),
      device_id: aliceDeviceId,
      device_list: aliceList.signed,
    },
    bob: {
      user_id: BOB,
      identity: await secret(bobIdentity.privateKey),
      signing: await secret(bobSigning.privateKey),
      device: await secret(bobDevice.privateKey),
      device_id: bobDeviceId,
      device_list: bobList.signed,
      signed_prekey: { id: SPK_ID, key: await secret(bobSpk.privateKey), signature: spkSignature },
      one_time_prekey: { id: OPK_ID, key: await secret(bobOpk.privateKey) },
    },
  },
  signed_prekey_statement: hexOf(e2ee.prekeyStatement(BOB, bobDeviceId, SPK_ID, bobSpk.publicJwk)),
  x3dh,
  conversation: { alice_keys: aliceKeys, bob_keys: bobKeys, messages },
};
writeFileSync(target, `${JSON.stringify(vectors, null, 2)}\n`);
process.stdout.write(`${target}\n`);
