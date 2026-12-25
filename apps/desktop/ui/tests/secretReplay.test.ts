import assert from "node:assert/strict";
import { resolveObjectURL } from "node:buffer";
import { mock, test } from "node:test";
import { get } from "svelte/store";
import { openRig, pass, presence, stream } from "./support/clipRig.ts";
import { moduleOf } from "./support/modules.ts";
import { SecretApp } from "./support/secretApp.ts";
import { FakeServer } from "./support/secretServer.ts";
import { WireRequest, during, noteFetch, uploads, wire } from "./support/wire.ts";

type Replay = typeof import("../src/lib/replayControl.ts");
type Webrtc = typeof import("../src/lib/webrtc.ts");

const BOB = "2002";
const ALICE = "2001";
const BOB_VOICE = 16;
const ALICE_VOICE = 40;
const CAPTION = "Replay vocal des 30 dernières secondes";

await openRig();
mock.timers.setTime(1_800_000_000_000);
Object.defineProperty(globalThis, "XMLHttpRequest", { configurable: true, value: WireRequest });

function secretSend(entry: { path: string }): boolean {
  return entry.path === "/uploads" || entry.path.endsWith("/messages");
}

async function call(): Promise<{ bob: SecretApp; alice: SecretApp; replay: Replay }> {
  const server = new FakeServer();
  const alice = await new SecretApp(server, ALICE, BOB).open();
  assert.equal(await alice.secret.provisionIdentity(), "ready");
  const bob = await new SecretApp(server, BOB, ALICE).open();
  assert.equal(await bob.secret.provisionIdentity(), "ready");
  bob.answer = (method, path, body) => {
    noteFetch(method, path, body);
    if (path === "/voice/agreements") {
      queueMicrotask(() => bob.event("VOICE_AGREEMENTS", { channel_id: bob.channel.id, nonce: body.nonce, voice_replay: [BOB, ALICE], stream_clips: [] }));
      return {};
    }
    return path.startsWith("/voice/") ? {} : undefined;
  };
  const replay = await moduleOf<Replay>("replayControl", bob.tab);
  const { setReplayPrefs } = await moduleOf<typeof import("../src/lib/voiceExtras.ts")>("voiceExtras", bob.tab);
  setReplayPrefs({ enabled: true });
  const { app } = bob.store;
  app.update((state) => ({
    ...state,
    gatewayStatus: "online",
    voice: { ...state.voice, connected: true, suspended: false, guildId: null, channelId: bob.channel.id },
    voiceStates: Object.fromEntries([BOB, ALICE].map((id) => [id, presence({ guildId: null, channelId: bob.channel.id, allowReplay: true })])),
  }));
  const connection = {
    selfId: BOB,
    outgoing: { stream: stream(BOB_VOICE, { sound: true }) },
    peers: new Map(),
    relay: null,
    report: { transport: "sfu", relayPeers: [] },
    sfu: { slots: [{ userId: ALICE, stream: stream(ALICE_VOICE, { sound: true }), handover: { turn: 1, settledAt: 0 } }], ears: [] },
  } as unknown as Parameters<Webrtc["directVoices"]>[0];
  for (let spent = 0; spent < 2_000; spent += 500) {
    replay.syncReplay(connection, get(app));
    await pass(500);
  }
  wire.length = 0;
  uploads.length = 0;
  during.sent = () => undefined;
  return { bob, alice, replay };
}

test("a replay shared in a secret conversation leaves sealed, caption included, and the other person hears it", async () => {
  const { bob, alice, replay } = await call();
  const outcome = await replay.saveReplay("share");
  assert.deepEqual([outcome?.sources, outcome?.sharedIn], [2, bob.channel.id]);
  assert.deepEqual(wire.filter(secretSend).map((entry) => [entry.path, entry.sealed, entry.text.includes("RIFF"), entry.text.includes("Replay"), entry.text.includes("replay")]), [
    ["/uploads", true, false, false, false],
    [`/dms/${bob.channel.id}/messages`, true, false, false, false],
  ]);
  const [message] = bob.delivered;
  assert.ok(message !== undefined);
  alice.front();
  const known = { ...message, author_id: BOB };
  await alice.secret.decryptMessages(alice.channel, [known]);
  assert.equal(alice.shown(known), CAPTION);
  const [file] = get(alice.secret.secretFiles)[known.id] ?? [];
  assert.ok(file !== undefined);
  assert.match(file.name, /\.wav$/);
  Object.defineProperty(globalThis, "fetch", { configurable: true, value: async () => new Response((uploads[0]?.bytes ?? new Uint8Array()) as Uint8Array<ArrayBuffer>) });
  const attachment = { id: file.id, filename: "encrypted.bin", content_type: null, size_bytes: 1, url: "/attachments/1", encrypted: true };
  const heard = await alice.secret.openSecretFile(alice.channel, known.id, file, attachment as never);
  const bytes = await (resolveObjectURL(heard.url) as Blob).arrayBuffer();
  assert.equal(heard.inline, "audio/wav");
  const loudest = new Int16Array(bytes.slice(44)).reduce((top, value) => Math.max(top, value), 0);
  assert.equal(Math.round((loudest / 0x7fff) * 256), BOB_VOICE + ALICE_VOICE);
});

test("a call whose conversation turns secret before the caption posts nothing readable, and its file is deleted", async () => {
  const { bob, replay } = await call();
  const { app } = bob.store;
  const other = { ...bob.channel, id: "7300", is_encrypted: undefined };
  const seats = Object.fromEntries([BOB, ALICE].map((id) => [id, presence({ guildId: null, channelId: other.id, allowReplay: true })]));
  app.update((state) => ({ ...state, dms: [other], voice: { ...state.voice, channelId: other.id }, voiceStates: seats }));
  bob.answer = (method, path, body) => {
    noteFetch(method, path, body);
    if (path === "/voice/agreements") {
      queueMicrotask(() => bob.event("VOICE_AGREEMENTS", { channel_id: other.id, nonce: body.nonce, voice_replay: [BOB, ALICE], stream_clips: [] }));
    }
    return {};
  };
  during.sent = () => app.update((state) => ({ ...state, dms: [{ ...other, is_encrypted: true }] }));
  await assert.rejects(replay.saveReplay("share"), (failure: Error) => failure.name === "ReplayRefused" && /secrète/.test(failure.message));
  assert.deepEqual(wire.filter((entry) => entry.path.endsWith("/messages")), []);
  assert.equal(wire.some((entry) => entry.method === "DELETE" && entry.path.startsWith("/uploads/")), true);
});
