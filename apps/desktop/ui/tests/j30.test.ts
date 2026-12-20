import assert from "node:assert/strict";
import { test } from "node:test";
import {
  KEY_ID_CHARS,
  LEGACY_RECOVERY_ITERATIONS,
  SAFETY_EMOJIS,
  associatedData,
  decodeBase64url,
  deriveConversationKey,
  encodeBase64url,
  generateIdentity,
  importRecovery,
  keyIdOf,
  openText,
  passphraseIssue,
  publicJwkOf,
  readRecoveryFile,
  safetyCode,
  sameJwk,
  sealText,
} from "../src/lib/e2ee.ts";
import type { Identity, PublicJwk, RecoveryFile, SealedPayload } from "../src/lib/e2ee.ts";
import {
  DRIFT_TOLERANCE_SECS,
  ServerClock,
  canControl,
  expectedPosition,
  formatClock,
  playerSrc,
  readPlayerMessage,
  readVolume,
  readWatchEvent,
  supersedes,
  syncStep,
} from "../src/lib/watchSync.ts";
import type { WatchState } from "../src/lib/watchSync.ts";
import {
  BOARD_HEIGHT,
  BOARD_WIDTH,
  BoardModel,
  History,
  POINTS_PER_OP,
  StrokeBatcher,
  clampPoint,
  paintItems,
  readBoardOp,
  splitStroke,
} from "../src/lib/whiteboardModel.ts";
import type { Painter, StrokeOp } from "../src/lib/whiteboardModel.ts";

const ALICE = "1001";
const BOB = "1002";
const DM = "9000";
const RFC_KEY: PublicJwk = {
  kty: "EC",
  crv: "P-256",
  x: "f83OJ3D2xF1Bg8vub9tLe1gHMzV76e8Tus9uPHvRVEU",
  y: "x_FEzRu9m36HLN_tue659LNpXW6pCyStikYjKIWI5a0",
};

async function pair(): Promise<{ alice: Identity; bob: Identity; aliceKey: CryptoKey; bobKey: CryptoKey }> {
  const alice = await generateIdentity(true);
  const bob = await generateIdentity(true);
  const aliceKey = await deriveConversationKey(alice.privateKey, alice.publicJwk, bob.publicJwk, DM);
  const bobKey = await deriveConversationKey(bob.privateKey, bob.publicJwk, alice.publicJwk, DM);
  return { alice, bob, aliceKey, bobKey };
}

function flipped(text: string, index: number): string {
  const bytes = decodeBase64url(text);
  assert.ok(bytes !== null);
  bytes[index] ^= 0x01;
  return encodeBase64url(bytes);
}

test("base64url matches the server's alphabet and refuses non-canonical input", () => {
  for (let length = 0; length < 40; length += 1) {
    const bytes = Uint8Array.from({ length }, (_, index) => (index * 37 + 11) & 0xff);
    const encoded = encodeBase64url(bytes);
    assert.doesNotMatch(encoded, /[=+/]/);
    assert.deepEqual(decodeBase64url(encoded), bytes);
  }
  assert.equal(decodeBase64url("A"), null);
  assert.equal(decodeBase64url("AB"), null);
  assert.deepEqual(decodeBase64url("AA"), Uint8Array.of(0));
  assert.equal(decodeBase64url("A+/B"), null);
});

test("the key id is the same truncated SHA-256 of the raw point as on the server", async () => {
  assert.equal(await keyIdOf(RFC_KEY), "dcd2446ca98830c8");
  const identity = await generateIdentity(true);
  assert.equal(identity.keyId.length, KEY_ID_CHARS);
  assert.equal(identity.keyId, await keyIdOf(identity.publicJwk));
  assert.deepEqual(Object.keys(identity.publicJwk).sort(), ["crv", "kty", "x", "y"]);
  assert.equal(publicJwkOf({ ...RFC_KEY, crv: "P-384" }), null);
  assert.deepEqual(publicJwkOf({ ...RFC_KEY, ext: true, key_ops: [] }), RFC_KEY);
  assert.ok(sameJwk(RFC_KEY, { ...RFC_KEY }));
  assert.ok(!sameJwk(RFC_KEY, identity.publicJwk));
});

test("both sides derive the same AES-256-GCM key and a message survives the round trip", async () => {
  const { alice, aliceKey, bobKey } = await pair();
  const text = "Rendez-vous à 21 h 30 🌙 — « chut »";
  const aad = associatedData(DM, ALICE, alice.keyId);
  const sealed = await sealText(aliceKey, text, aad, alice.keyId);
  assert.equal(sealed.sender_key_id, alice.keyId);
  assert.equal(decodeBase64url(sealed.nonce)?.length, 12);
  assert.ok(!sealed.ciphertext.includes("Rendez"));
  assert.equal(await openText(bobKey, sealed, aad), text);
  assert.equal(await openText(aliceKey, sealed, aad), text);
  const again = await sealText(aliceKey, text, aad, alice.keyId);
  assert.notEqual(again.nonce, sealed.nonce);
  assert.notEqual(again.ciphertext, sealed.ciphertext);
});

test("a tampered ciphertext, nonce or context is refused by the authentication tag", async () => {
  const { alice, aliceKey, bobKey } = await pair();
  const aad = associatedData(DM, ALICE, alice.keyId);
  const sealed = await sealText(aliceKey, "virement de 10 €", aad, alice.keyId);
  const attempts: Array<[SealedPayload, Uint8Array<ArrayBuffer>]> = [
    [{ ...sealed, ciphertext: flipped(sealed.ciphertext, 0) }, aad],
    [{ ...sealed, ciphertext: flipped(sealed.ciphertext, (decodeBase64url(sealed.ciphertext)?.length ?? 1) - 1) }, aad],
    [{ ...sealed, nonce: flipped(sealed.nonce, 3) }, aad],
    [sealed, associatedData("9001", ALICE, alice.keyId)],
    [sealed, associatedData(DM, BOB, alice.keyId)],
  ];
  for (const [payload, context] of attempts) {
    await assert.rejects(openText(bobKey, payload, context));
  }
  const stranger = await generateIdentity(true);
  const wrongKey = await deriveConversationKey(stranger.privateKey, stranger.publicJwk, alice.publicJwk, DM);
  await assert.rejects(openText(wrongKey, sealed, aad));
  const otherConversation = await deriveConversationKey(alice.privateKey, alice.publicJwk, stranger.publicJwk, "9002");
  await assert.rejects(openText(otherConversation, sealed, aad));
  await assert.rejects(openText(bobKey, { ...sealed, nonce: "AAAA" }, aad));
});

test("the safety code is identical on both sides and changes with any key", async () => {
  const { alice, bob } = await pair();
  const seenByAlice = await safetyCode(ALICE, alice.publicJwk, BOB, bob.publicJwk);
  const seenByBob = await safetyCode(BOB, bob.publicJwk, ALICE, alice.publicJwk);
  assert.deepEqual(seenByAlice, seenByBob);
  assert.match(seenByAlice.digits, /^\d{60}$/);
  assert.equal(seenByAlice.groups.length, 12);
  assert.ok(seenByAlice.groups.every((group) => /^\d{5}$/.test(group)));
  assert.equal(seenByAlice.emojis.length, 16);
  assert.ok(seenByAlice.emojis.every((emoji) => SAFETY_EMOJIS.includes(emoji)));
  const intruder = await generateIdentity(true);
  const attacked = await safetyCode(ALICE, alice.publicJwk, BOB, intruder.publicJwk);
  assert.notEqual(attacked.digits, seenByAlice.digits);
  assert.deepEqual(attacked.groups.slice(0, 6), seenByAlice.groups.slice(0, 6));
  assert.notDeepEqual(attacked.groups.slice(6), seenByAlice.groups.slice(6));
  assert.equal(new Set(SAFETY_EMOJIS).size, 64);
});

async function legacyRecovery(identity: Identity, passphrase: string, iterations: number): Promise<RecoveryFile> {
  const subtle = globalThis.crypto.subtle;
  const encoder = new TextEncoder();
  const jwk = await subtle.exportKey("jwk", identity.privateKey);
  const salt = globalThis.crypto.getRandomValues(new Uint8Array(16));
  const nonce = globalThis.crypto.getRandomValues(new Uint8Array(12));
  const material = await subtle.importKey("raw", encoder.encode(passphrase.normalize("NFKC")), "PBKDF2", false, ["deriveKey"]);
  const key = await subtle.deriveKey(
    { name: "PBKDF2", hash: "SHA-256", salt, iterations },
    material,
    { name: "AES-GCM", length: 256 },
    false,
    ["encrypt"],
  );
  const sealed = await subtle.encrypt(
    { name: "AES-GCM", iv: nonce, additionalData: encoder.encode(identity.keyId) },
    key,
    encoder.encode(JSON.stringify({ ...identity.publicJwk, d: jwk.d })),
  );
  return {
    v: 1,
    kind: "rcord-e2ee-recovery",
    kdf: "PBKDF2-SHA256",
    iterations,
    key_id: identity.keyId,
    salt: encodeBase64url(salt),
    nonce: encodeBase64url(nonce),
    ciphertext: encodeBase64url(new Uint8Array(sealed)),
  };
}

test("an older recovery file still restores a working identity only with the right passphrase", async () => {
  const { alice, bob, bobKey } = await pair();
  assert.notEqual(passphraseIssue("court"), null);
  assert.equal(passphraseIssue("une phrase assez longue"), null);
  const file = await legacyRecovery(alice, "le chene et le roseau", LEGACY_RECOVERY_ITERATIONS);
  const text = JSON.stringify(file);
  assert.ok(!text.includes(alice.publicJwk.x));
  const read = readRecoveryFile(text);
  assert.ok(read !== null);
  const restored = await importRecovery(read, "le chene et le roseau");
  assert.equal(restored.keyId, alice.keyId);
  assert.deepEqual(restored.publicJwk, alice.publicJwk);
  const restoredKey = await deriveConversationKey(restored.privateKey, restored.publicJwk, bob.publicJwk, DM);
  const aad = associatedData(DM, BOB, bob.keyId);
  const sealed = await sealText(bobKey, "toujours lisible", aad, bob.keyId);
  assert.equal(await openText(restoredKey, sealed, aad), "toujours lisible");
  await assert.rejects(importRecovery(read, "le chene et le roseaux"), /Phrase de passe incorrecte/);
  await assert.rejects(importRecovery({ ...read, key_id: "0000000000000000" }, "le chene et le roseau"));
  assert.equal(readRecoveryFile("pas du json"), null);
  assert.equal(readRecoveryFile(JSON.stringify({ ...file, kind: "autre" })), null);
  assert.equal(readRecoveryFile(JSON.stringify({ ...file, iterations: -4 })), null);
  assert.equal(readRecoveryFile(JSON.stringify({ ...file, iterations: LEGACY_RECOVERY_ITERATIONS - 1 })), null, "an older file below the 310 000 iterations rcord wrote is refused");
  assert.equal(readRecoveryFile(JSON.stringify({ ...file, iterations: 1000 })), null);
});

function watchState(overrides: Partial<WatchState> = {}): WatchState {
  return {
    channel_id: "500",
    guild_id: "400",
    dm_id: null,
    host_id: ALICE,
    shared_control: false,
    current: { entry_id: 1, video_id: "dQw4w9WgXcQ", title: null, added_by: ALICE },
    queue: [],
    playing: true,
    position_secs: 10,
    duration_secs: 212,
    updated_at_ms: 1_000_000,
    revision: 4,
    ...overrides,
  };
}

test("Watch Together recalibrates on the server clock beyond 1.5 s of drift", () => {
  const state = watchState();
  assert.equal(expectedPosition(state, 1_004_000), 14);
  assert.equal(expectedPosition(watchState({ playing: false }), 1_060_000), 10);
  assert.equal(expectedPosition(watchState({ position_secs: 210 }), 1_010_000), 212);
  assert.deepEqual(syncStep(state, { time: 13.2, playing: true, ready: true }, 1_004_000), { seek: null, play: null });
  assert.deepEqual(syncStep(state, { time: 12.4, playing: true, ready: true }, 1_004_000), { seek: 14, play: null });
  assert.deepEqual(syncStep(state, { time: 14, playing: false, ready: true }, 1_004_000), { seek: null, play: true });
  assert.deepEqual(syncStep(state, { time: 0, playing: false, ready: false }, 1_004_000), { seek: null, play: null });
  assert.equal(DRIFT_TOLERANCE_SECS, 1.5);
  const clock = new ServerClock();
  clock.observe(5_000_500, 1_000, 1_200);
  assert.equal(clock.now(1_100), 5_000_500);
  clock.observe(5_009_999, 2_000, 2_900);
  assert.equal(clock.now(1_100), 5_000_500);
  clock.observe(5_010_000, 3_000, 3_020);
  assert.equal(clock.now(3_010), 5_010_000);
});

test("watch events are parsed defensively and only the controllers drive playback", () => {
  const event = readWatchEvent({ channel_id: "500", state: watchState(), server_time_ms: 1_000_100 });
  assert.ok(event !== null && event.state !== null);
  assert.equal(event.state.current?.video_id, "dQw4w9WgXcQ");
  assert.equal(readWatchEvent({ channel_id: "500", state: null, server_time_ms: 3 })?.state, null);
  assert.equal(readWatchEvent({ channel_id: "500", state: { host_id: "x" }, server_time_ms: 3 }), null);
  assert.equal(
    readWatchEvent({ channel_id: "500", state: watchState({ current: { entry_id: 1, video_id: "<script>", title: null, added_by: ALICE } }), server_time_ms: 1 })?.state?.current,
    null,
  );
  assert.ok(canControl(event.state, ALICE));
  assert.ok(!canControl(event.state, BOB));
  assert.ok(canControl(watchState({ shared_control: true }), BOB));
  const older = readWatchEvent({ channel_id: "500", state: watchState({ revision: 3 }), server_time_ms: 1 });
  assert.ok(older !== null);
  assert.ok(!supersedes(event, older));
  assert.ok(supersedes(older, event));
  const src = playerSrc("dQw4w9WgXcQ", "http://tauri.localhost", 42.9);
  assert.ok(src.startsWith("https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ?"));
  const query = new URL(src).searchParams;
  assert.equal(query.get("enablejsapi"), "1");
  assert.equal(query.get("origin"), "http://tauri.localhost");
  assert.equal(query.get("start"), "42");
  assert.throws(() => playerSrc("../evil", "x", 0));
  const info = readPlayerMessage(
    JSON.stringify({ event: "infoDelivery", info: { currentTime: 3.3, playerState: 1, duration: 212, videoData: { title: "Titre" } } }),
  );
  assert.deepEqual(info, { time: 3.3, state: 1, duration: 212, title: "Titre", ready: false });
  assert.equal(readPlayerMessage(JSON.stringify({ event: "onReady" }))?.ready, true);
  assert.equal(readPlayerMessage(JSON.stringify({ event: "onStateChange", info: 0 }))?.state, 0);
  assert.equal(readPlayerMessage("pas du json"), null);
  assert.equal(readVolume("35"), 35);
  assert.equal(readVolume("900"), 100);
  assert.equal(readVolume(null), 70);
  assert.equal(formatClock(3725), "1:02:05");
  assert.equal(formatClock(65), "1:05");
});

test("whiteboard ops are validated, merged by author and undone locally", () => {
  assert.deepEqual(clampPoint(-10, 9999), [0, BOARD_HEIGHT]);
  assert.deepEqual(clampPoint(BOARD_WIDTH + 1, 12.6), [BOARD_WIDTH, 13]);
  const stroke = readBoardOp({ kind: "stroke", id: "a-1", tool: "pen", color: "#ff0000", width: 4, points: [[1, 2], [3, 4]] });
  assert.ok(stroke !== null && stroke.kind === "stroke");
  assert.equal(readBoardOp({ ...stroke, points: [[-1, 2]] }), null);
  assert.equal(readBoardOp({ ...stroke, color: "red" }), null);
  assert.equal(readBoardOp({ ...stroke, id: "a b" }), null);
  assert.equal(readBoardOp({ kind: "text", id: "t", color: "#ffffff", size: 20, at: [5, 5], text: "   " }), null);
  assert.deepEqual(readBoardOp({ kind: "cursor", x: 10, y: 20 }), { kind: "cursor", x: 10, y: 20 });
  const board = new BoardModel();
  assert.ok(board.apply(ALICE, stroke));
  assert.ok(board.apply(ALICE, { ...stroke, points: [[5, 6]], done: true }));
  assert.ok(!board.apply(BOB, { ...stroke, points: [[7, 8]] }));
  assert.ok(!board.apply(ALICE, { ...stroke, points: [[7, 8]] }));
  assert.equal((board.items[0].op as StrokeOp).points.length, 3);
  const rect = { kind: "shape" as const, id: "b-1", shape: "rect" as const, color: "#00ff00", width: 2, from: [0, 0] as [number, number], to: [10, 10] as [number, number] };
  board.apply(BOB, rect);
  board.apply(BOB, { ...rect, to: [50, 40] });
  assert.equal(board.items.length, 2);
  assert.deepEqual(board.ownedBy(BOB).map((item) => item.op.kind), ["shape"]);
  assert.ok(board.apply(BOB, { kind: "remove", id: "b-1" }));
  assert.ok(!board.apply(BOB, { kind: "remove", id: "b-1" }));
  const history = new History();
  history.record(board.items[0]);
  assert.equal(history.undo(board)?.op.id, "a-1");
  assert.equal(board.items.length, 0);
  assert.ok(history.canRedo);
  assert.equal(history.redo(board)?.op.id, "a-1");
  assert.equal(board.items.length, 1);
  history.record({ author: ALICE, op: rect });
  assert.ok(!history.canRedo);
  assert.ok(board.apply(ALICE, { kind: "clear" }));
  assert.equal(board.items.length, 0);
});

test("long strokes travel in bounded segments and are painted with their tool", () => {
  const points = Array.from({ length: POINTS_PER_OP * 2 + 10 }, (_, index) => [index % BOARD_WIDTH, 7] as [number, number]);
  const parts = splitStroke({ kind: "stroke", id: "s", tool: "eraser", color: "#000000", width: 6, points, done: true });
  assert.deepEqual(parts.map((part) => part.points.length), [POINTS_PER_OP, POINTS_PER_OP, 10]);
  assert.deepEqual(parts.map((part) => part.done), [false, false, true]);
  const batcher = new StrokeBatcher();
  assert.ok(batcher.add([1, 1]));
  assert.ok(!batcher.add([1, 1]));
  assert.ok(batcher.add([2, 2]));
  assert.deepEqual(batcher.take(), [[1, 1], [2, 2]]);
  const calls: string[] = [];
  const painter: Painter = {
    globalAlpha: 1,
    globalCompositeOperation: "source-over",
    strokeStyle: "#000",
    fillStyle: "#000",
    lineWidth: 1,
    lineCap: "butt",
    lineJoin: "miter",
    font: "",
    textBaseline: "alphabetic",
    save: () => calls.push("save"),
    restore: () => calls.push("restore"),
    beginPath: () => calls.push("begin"),
    moveTo: () => calls.push("move"),
    lineTo: () => calls.push("line"),
    stroke: () => calls.push(`stroke:${painter.globalCompositeOperation}`),
    fill: () => calls.push("fill"),
    arc: () => calls.push("arc"),
    rect: () => calls.push("rect"),
    ellipse: () => calls.push("ellipse"),
    fillText: (text: string) => calls.push(`text:${text}`),
  };
  paintItems(
    painter,
    [
      { author: ALICE, op: parts[2] },
      { author: ALICE, op: { kind: "shape", id: "r", shape: "rect", color: "#fff000", width: 2, from: [0, 0], to: [5, 5] } },
      { author: ALICE, op: { kind: "text", id: "t", color: "#ffffff", size: 20, at: [1, 1], text: "Ici" } },
    ],
    0.5,
  );
  assert.ok(calls.includes("stroke:destination-out"));
  assert.ok(calls.includes("rect"));
  assert.ok(calls.includes("text:Ici"));
  assert.equal(calls.filter((call) => call === "save").length, 3);
  assert.equal(calls.filter((call) => call === "restore").length, 3);
});
