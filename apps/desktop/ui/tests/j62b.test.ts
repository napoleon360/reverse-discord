import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import test, { mock } from "node:test";
import { get } from "svelte/store";
import type { FrameCodec, MediaKind } from "../src/lib/frameCrypto.ts";
import type { EpochKeys, FrameVault as Vault } from "../src/lib/frameVault.ts";
import type { SealState } from "../src/lib/mediaCipher.ts";
import type { CipherNews, CipherOrder } from "../src/lib/voiceCryptoWorker.ts";
import type { MlsEngine, MlsLink, MlsReply, MlsSenders, MlsView } from "../src/lib/voiceMlsDriver.ts";
import type { VoiceOptions } from "../src/lib/webrtc.ts";
import { hookModules } from "./support/modules.ts";

hookModules();
const { importKey, openFrame, planFrame, readTrailer, sealFrame, splitUnits, unnamedCodec } = await import("../src/lib/frameCrypto.ts");
const { FrameVault } = await import("../src/lib/frameVault.ts");
const { callSealed, previewAllowed } = await import("../src/lib/callSeal.ts");
const { MediaCipher } = await import("../src/lib/mediaCipher.ts");
const { DEPARTURE_MS, FAILURE_MS, MediaGate, RECEIVE_KEEP_MS, SWITCH_DELAY_MS } = await import("../src/lib/mediaGate.ts");
const { canSealMedia } = await import("../src/lib/sealSupport.ts");
const { SEAL_FAILURE, outsideNote, robotNote, sealView } = await import("../src/lib/sealView.ts");
const { CRASH_RETRIES, KEY_PACKAGE_BUDGET, KEY_PACKAGE_REFILL_MS, MlsDriver, OP_WITHDRAW, PackageReserve, RETRY_MS } =
  await import("../src/lib/voiceMlsDriver.ts");
const { mlsPhaseLabel } = await import("../src/lib/voiceMlsStatus.ts");
const { encryptionStatus } = await import("../src/lib/voiceStats.ts");

const CHANNEL = "128480289189134338";

type Vector = {
  name: string;
  media: MediaKind;
  codec: FrameCodec;
  epoch: number;
  leaf: number;
  counter: number;
  frame: string;
  plain: string;
  clear: [number, number][];
  sealed: string;
};

const vectors = JSON.parse(
  readFileSync(new URL("../../../../docs/protocol/voice-frames-vectors.json", import.meta.url), "utf8"),
) as { version: number; key: string; frames: Vector[]; refused: { name: string; frame: string }[] };

function bytes(hex: string): Uint8Array {
  return new Uint8Array(Buffer.from(hex, "hex"));
}

function hex(value: Uint8Array): string {
  return Buffer.from(value).toString("hex");
}

function keyOf(seed: string): Uint8Array {
  return new Uint8Array(createHash("sha256").update(seed).digest().subarray(0, 16));
}

test("the shared vectors are sealed and opened the same way as in Rust", async () => {
  const key = await importKey(bytes(vectors.key));
  assert.equal(vectors.frames.length, 8);
  for (const vector of vectors.frames) {
    const plan = planFrame(vector.codec, bytes(vector.frame));
    assert.ok(plan !== null, vector.name);
    assert.equal(hex(plan.plain), vector.plain, vector.name);
    assert.deepEqual(plan.ranges.map((range) => [range.at, range.length]), vector.clear, vector.name);
    const { media: kind, epoch, leaf, counter } = vector;
    const sealed = await sealFrame({ key, kind, epoch, leaf, counter, plan });
    assert.ok(sealed !== null);
    assert.equal(hex(sealed), vector.sealed, vector.name);
    const trailer = readTrailer(sealed);
    assert.ok(trailer !== null);
    const opened = await openFrame(key, kind, sealed, trailer);
    assert.equal(opened === null ? null : hex(opened), vector.plain, vector.name);
    assert.equal(await openFrame(key, kind === "voice" ? "camera" : "voice", sealed, trailer), null, vector.name);
  }
  for (const refused of vectors.refused) {
    assert.equal(readTrailer(bytes(refused.frame)), null, refused.name);
  }
});

test("an H.264 frame never gains or loses a unit once sealed and keeps no text outside its headers", async () => {
  const key = await importKey(keyOf("h264"));
  const slice = [0, 0, 0, 1, 0x41, 0x9a, 0x20, ...Array.from({ length: 400 }, (_, at) => (at * 31 + 7) & 0xff)];
  const parameters = [0, 0, 1, 0x67, 0x42, 0xe0, 0x1f, 0, 0, 1, 0x68, 0xce, 0x06, 0xe2];
  const hint = [0, 0, 1, 0x06, 5, 4, 0x73, 0x65, 0x63, 0x72, 0x80];
  const plan = planFrame("h264", Uint8Array.from([...parameters, ...hint, ...slice]));
  assert.ok(plan !== null);
  assert.equal(plan.units?.length, 3, "the free text unit is not sent");
  let sealed = 0;
  for (let counter = 0; counter < 200; counter += 1) {
    const frame = await sealFrame({ key, kind: "screen", epoch: 1, leaf: 0, counter, plan });
    if (frame === null) {
      continue;
    }
    sealed += 1;
    assert.equal(splitUnits(frame).length, 3);
  }
  assert.ok(sealed > 150);
  assert.equal(planFrame("h264", Uint8Array.from([0, 0, 1, 0x42, 1, 2, 3])), null, "data partitions are refused");
  assert.equal(planFrame("h264", Uint8Array.from([0, 0, 1, 0x06, 1, 2, 3])), null);
  assert.equal(planFrame("vp8", Uint8Array.from([0x10, 1])), null);
});

const TEAM = ["42", "43", "44"];

function epochKeys(id: number, own: number, users: string[] = TEAM): EpochKeys {
  return {
    id,
    epoch: id,
    own,
    senders: users.map((user, leaf) => ({ leaf, user, key: keyOf(`${id}:${leaf}`) })),
  };
}

async function vaultOf(own: number, clock: { now: number }, id = 1): Promise<Vault> {
  const vault = new FrameVault(
    () => undefined,
    () => clock.now,
  );
  await vault.install(epochKeys(id, own));
  return vault;
}

const WORDS = Uint8Array.from([0x78, 1, 2, 3, 4, 5]);

test("nothing leaves before a grant, after its deadline or after it is taken back", async () => {
  const clock = { now: 0 };
  const vault = await vaultOf(0, clock);
  assert.equal(await vault.seal("voice", "opus", WORDS), null);
  vault.grant(2);
  assert.equal(await vault.seal("voice", "opus", WORDS), null, "an epoch whose keys are missing");
  vault.grant(1, 2_000);
  const sealed = await vault.seal("voice", "opus", WORDS);
  assert.ok(sealed !== null);
  assert.ok(!hex(sealed).includes(hex(WORDS)));
  clock.now = 2_000;
  assert.equal(await vault.seal("voice", "opus", WORDS), null, "the deadline holds in the worker itself");
  vault.grant(1);
  const pending = vault.seal("voice", "opus", WORDS);
  vault.grant(null);
  assert.equal(await pending, null, "a frame being sealed when the grant ends is dropped");
  assert.deepEqual([vault.counts.sealed, vault.counts.held], [1, 4]);
});

test("a frame in the clear, forged, replayed, reflected or attributed to somebody else is dropped and counted", async () => {
  const clock = { now: 0 };
  const alice = await vaultOf(0, clock);
  const bob = await vaultOf(1, clock);
  alice.grant(1);
  assert.deepEqual(await bob.open("voice", "42", WORDS), { refused: "clear" });
  assert.equal(bob.counts.clear, 1, "une trame sans marqueur est jetée et comptée");
  const sealed = await alice.seal("voice", "opus", WORDS);
  assert.ok(sealed !== null);
  assert.deepEqual(await bob.open("voice", "44", sealed), { refused: "foreign" });
  assert.deepEqual(await bob.open("voice", null, sealed), { refused: "foreign" });
  assert.deepEqual(await alice.open("voice", "42", sealed), { refused: "unknown" });
  assert.deepEqual(await bob.open("camera", "42", sealed), { refused: "broken" });
  const altered = sealed.slice();
  altered[0] ^= 1;
  assert.deepEqual(await bob.open("voice", "42", altered), { refused: "broken" });
  const opened = await bob.open("voice", "42", sealed);
  assert.ok("bytes" in opened);
  assert.equal(hex(opened.bytes), hex(WORDS));
  assert.deepEqual(await bob.open("voice", "42", sealed), { refused: "replayed" });
  bob.forget(1);
  const later = await alice.seal("voice", "opus", WORDS);
  assert.ok(later !== null);
  assert.deepEqual(await bob.open("voice", "42", later), { refused: "unknown" });
  assert.deepEqual(bob.counts, { sealed: 0, held: 0, opened: 1, clear: 1, unknown: 1, foreign: 2, replayed: 1, broken: 2 });
});

test("a key forgotten while it is being imported never comes back, and its copies are wiped", async () => {
  const given = crypto.subtle.importKey;
  const copies: Uint8Array[] = [];
  const holds: (() => void)[] = [];
  crypto.subtle.importKey = (async (format: "raw", key: Uint8Array<ArrayBuffer>, ...rest: ["AES-GCM", boolean, KeyUsage[]]) => {
    copies.push(key);
    const imported = await given.call(crypto.subtle, format, key, ...rest);
    await new Promise<void>((resolve) => holds.push(resolve));
    return imported;
  }) as typeof crypto.subtle.importKey;
  const vault = new FrameVault(
    () => undefined,
    () => 0,
  );
  const keys = [epochKeys(1, 0), epochKeys(2, 0)];
  const installed = keys.map((entry) => vault.install(entry));
  while (holds.length < copies.length) {
    await new Promise((resolve) => setTimeout(resolve, 1));
  }
  vault.forget(1);
  holds.forEach((release) => release());
  await Promise.all(installed);
  crypto.subtle.importKey = given;
  vault.grant(1);
  assert.equal(await vault.seal("voice", "opus", WORDS), null, "a forgotten epoch seals nothing");
  vault.grant(2);
  assert.ok((await vault.seal("voice", "opus", WORDS)) !== null);
  const held = [...copies, ...keys.flatMap((entry) => entry.senders.map((sender) => sender.key))];
  assert.ok(held.length >= 8);
  assert.ok(held.every((key) => key.every((byte) => byte === 0)));
});

test("a counter never comes back, across media, epochs and grants, and its end stops the sending", async () => {
  const clock = { now: 0 };
  const vault = await vaultOf(0, clock);
  await vault.install(epochKeys(2, 0));
  const seen = new Set<number>();
  for (const [id, kind, codec] of [
    [1, "voice", "opus"],
    [1, "camera", "vp8"],
    [2, "voice", "opus"],
    [1, "screen", "vp9"],
    [2, "screen-audio", "opus"],
  ] as const) {
    vault.grant(id);
    const frames = await Promise.all(Array.from({ length: 20 }, () => vault.seal(kind, codec, new Uint8Array(24).fill(1))));
    for (const frame of frames) {
      const trailer = frame === null ? null : readTrailer(frame);
      assert.ok(trailer !== null);
      assert.ok(!seen.has(trailer.counter), `${trailer.counter} came back`);
      seen.add(trailer.counter);
    }
  }
  assert.equal(seen.size, 100);
  let exhausted = 0;
  const old = new FrameVault(
    () => (exhausted += 1),
    () => 0,
    0xffff_ffff,
  );
  await old.install(epochKeys(1, 0));
  old.grant(1);
  assert.equal(await old.seal("voice", "opus", WORDS), null);
  assert.equal(exhausted, 1);
});

test("the gate opens on an agreement only and closes for a member who is no longer in the channel", () => {
  const gate = new MediaGate();
  assert.deepEqual([gate.decide(TEAM, 0).send, gate.decide(TEAM, 0).reason], [null, "agreement"]);
  gate.agree(1, TEAM, 0);
  assert.equal(gate.decide(TEAM, 0).send, 1);
  const leaving = gate.decide(["42", "43"], 1_000);
  assert.deepEqual([leaving.send, leaving.until], [1, 1_000 + DEPARTURE_MS]);
  const late = gate.decide(["42", "43"], 1_000 + DEPARTURE_MS);
  assert.deepEqual([late.send, late.reason], [null, "departed"], "un membre du groupe absent du salon suspend l'envoi");
  assert.ok(DEPARTURE_MS <= 2_000);
  gate.agree(2, ["42", "43"], 3_500);
  assert.equal(gate.decide(["42", "43"], 3_500).send, 2, "the next epoch opens the way at once");
});

test("a new epoch is used once the others have had time to read it, and an old one is forgotten", () => {
  const gate = new MediaGate();
  gate.agree(1, ["42", "43"], 0);
  gate.decide(["42", "43"], 0);
  gate.agree(2, TEAM, 10_000);
  assert.equal(gate.decide(TEAM, 10_000).send, 1);
  assert.equal(gate.decide(TEAM, 10_000 + SWITCH_DELAY_MS).send, 2);
  assert.deepEqual(gate.decide(TEAM, 10_000 + RECEIVE_KEEP_MS).expired, [1]);
  gate.lose(20_000);
  assert.deepEqual([gate.decide(TEAM, 20_000).send, gate.decide(TEAM, 20_000).reason], [null, "agreement"]);
  gate.agree(3, ["42"], 21_000);
  assert.deepEqual([gate.decide(["42"], 22_000).send, gate.decide(["42"], 22_000).reason], [null, "alone"]);
  const away = new MediaGate();
  away.agree(1, TEAM, 0);
  away.connected(false, 1_000);
  assert.equal(away.decide(TEAM, 1_500).send, 1);
  assert.equal(away.decide(TEAM, 1_000 + DEPARTURE_MS).reason, "offline");
});

type Timer = { run: () => void; at: number; off: boolean };

class Desk {
  now = 0;
  orders: CipherOrder[] = [];
  states: SealState[] = [];
  timers: Timer[] = [];
  attached = 0;
  closed = 0;
  readonly cipher = new MediaCipher(
    {
      post: (order) => this.orders.push(order),
      attach: () => {
        this.attached += 1;
      },
      close: () => {
        this.closed += 1;
      },
      now: () => this.now,
      later: (run, ms) => {
        const timer = { run, at: this.now + ms, off: false };
        this.timers.push(timer);
        return timer as unknown as ReturnType<typeof setTimeout>;
      },
      cancel: (handle) => {
        (handle as unknown as Timer).off = true;
      },
    },
    "42",
    (state) => this.states.push(state),
  );

  wait(ms: number): void {
    const end = this.now + ms;
    for (;;) {
      const due = this.timers.filter((timer) => !timer.off && timer.at <= end).sort((a, b) => a.at - b.at)[0];
      if (due === undefined) {
        break;
      }
      due.off = true;
      this.now = Math.max(this.now, due.at);
      due.run();
    }
    this.now = end;
  }

  granted(): number | null {
    const grants = this.orders.filter((order) => order.type === "grant");
    return grants.at(-1)?.id ?? null;
  }
}

function senders(users: string[], epoch = 1): MlsSenders {
  return {
    epoch: BigInt(epoch),
    own: 0,
    leaves: Uint32Array.from(users.keys()),
    users,
    signers: new Uint8Array(users.length * 32).fill(epoch),
    authenticator: new Uint8Array(32).fill(epoch),
    take_keys: () => new Uint8Array(users.length * 16).fill(epoch),
    free: () => undefined,
  };
}

test("the failure shows after five seconds without sending, names who is missing and ends with the return", () => {
  const desk = new Desk();
  desk.cipher.follow(["42"], true);
  desk.wait(60_000);
  assert.equal(desk.cipher.state.failed, false, "somebody alone is not a failure");
  assert.equal(desk.cipher.state.reason, "alone");
  desk.cipher.follow(["42", "43"], true);
  desk.wait(FAILURE_MS - 1);
  assert.equal(desk.cipher.state.failed, false);
  desk.wait(1);
  assert.equal(desk.cipher.state.failed, true);
  assert.deepEqual([desk.cipher.state.outside, desk.cipher.state.agreed], [["43"], false]);
  assert.equal(desk.granted(), null);
  desk.cipher.agreed(senders(["42", "43"]));
  assert.deepEqual([desk.cipher.state.failed, desk.cipher.state.sending, desk.cipher.state.agreed], [false, true, true]);
  assert.equal(desk.granted(), 1);
  desk.cipher.lost();
  assert.equal(desk.granted(), null, "a lost agreement stops the sending at once");
  desk.wait(FAILURE_MS);
  assert.equal(desk.cipher.state.failed, true);
  desk.cipher.close();
  assert.equal(desk.closed, 1);
  desk.cipher.agreed(senders(["42", "43"], 2));
  assert.equal(desk.granted(), null, "a closed cipher never opens again");
});

test("every sender and receiver is attached once, and one without an owner is covered all the same", () => {
  const desk = new Desk();
  const known = { sender: {} as RTCRtpSender, receiver: {} as RTCRtpReceiver };
  const unknown = { sender: {} as RTCRtpSender, receiver: {} as RTCRtpReceiver };
  desk.cipher.protect(known.sender, "send", "voice", null);
  desk.cipher.protect(known.sender, "send", "voice", null);
  desk.cipher.protect(known.receiver, "receive", "camera", "43");
  desk.cipher.protect(known.receiver, "receive", "camera", "44");
  desk.cipher.guard({ getTransceivers: () => [known, unknown] } as unknown as RTCPeerConnection);
  assert.equal(desk.attached, 4);
  const assigned = desk.orders.filter((order) => order.type === "assign");
  assert.deepEqual(assigned.map((order) => order.user), [null, "43", "44"]);
  const code = readFileSync(new URL("../src/lib/webrtc.ts", import.meta.url), "utf8");
  assert.equal(code.match(/new RTCPeerConnection\(/g)?.length, 2, "a third connection would need its own protection");
  assert.match(code, /relay: options\.relay\?\.sealed === \(options\.cipher !== null\) \? options\.relay : null/);
});

class FakeLink {
  static made: FakeLink[] = [];
  static offers = true;
  readonly rows: { sender: RTCRtpSender; receiver: RTCRtpReceiver; mid: null }[] = [];

  constructor() {
    FakeLink.made.push(this);
  }

  addTransceiver(): unknown {
    const sender = {
      track: null,
      getParameters: () => ({ encodings: [] }),
      setParameters: () => Promise.resolve(),
      replaceTrack: () => Promise.resolve(),
    } as unknown as RTCRtpSender;
    this.rows.push({ sender, receiver: { track: {} } as RTCRtpReceiver, mid: null });
    return this.rows.at(-1);
  }

  getTransceivers(): unknown[] {
    return this.rows;
  }

  createOffer(): Promise<{ type: string; sdp: string }> {
    return FakeLink.offers ? Promise.resolve({ type: "offer", sdp: "v=0" }) : new Promise(() => undefined);
  }

  setLocalDescription(): Promise<void> {
    return Promise.resolve();
  }

  setRemoteDescription(): Promise<void> {
    return Promise.resolve();
  }

  close(): void {
    this.rows.length = 0;
  }
}

test("every track of a call is protected as soon as it exists, before the negotiation that follows", async (context) => {
  const shared = globalThis as unknown as Record<string, unknown>;
  const stand = (name: string, value: unknown): void => {
    const given = shared[name];
    shared[name] = value;
    context.after(() => (shared[name] = given));
  };
  stand("RTCPeerConnection", FakeLink);
  stand("RTCRtpReceiver", { getCapabilities: () => ({ codecs: [] }) });
  stand("RTCRtpSender", shared.RTCRtpReceiver);
  stand("MediaStream", class {});
  stand("Audio", class {
    pause = (): void => undefined;
  });
  const { joinVoice, leaveVoice, publishScreenAudio, publishVideo } = await import("../src/lib/webrtc.ts");
  const covered = new Set<unknown>();
  const cipher = new MediaCipher(
    {
      post: () => undefined,
      attach: (target) => void covered.add(target),
      close: () => undefined,
      now: () => 0,
      later: () => 0 as never,
      cancel: () => undefined,
    },
    "42",
    () => undefined,
  );
  const tracks = (): [number, number] => {
    const rows = FakeLink.made.flatMap((link) => link.rows);
    return [rows.length, rows.filter(({ sender, receiver }) => covered.has(sender) && covered.has(receiver)).length];
  };
  const seen: [number, number][] = [];
  const options = (mode: "sfu" | "p2p"): VoiceOptions =>
    ({
      mode,
      cipher,
      selfId: "42",
      participants: ["43"],
      processing: {},
      voiceActivation: {},
      inputDeviceId: null,
      outputDeviceId: null,
      streamVolumes: {},
      volumes: {},
      iceServers: [],
      turn: null,
      relay: null,
      token: "",
      onSending: () => undefined,
      onUngated: () => undefined,
      onTransport: () => undefined,
      onSfuFailure: assert.ifError,
      sendSignal: () => undefined,
      negotiate: () => Promise.resolve({ session: "s", sdp: "v=0", limits: { layer_kbps: null }, codecs: [] }),
      onLinkStatus: () => seen.push(tracks()),
      onPeerStatus: () => seen.push(tracks()),
    }) as unknown as VoiceOptions;
  const call = await joinVoice(options("sfu"));
  context.after(() => leaveVoice(call));
  assert.deepEqual(seen, [[1, 1]], "the microphone, when the link is built");
  assert.deepEqual(tracks(), [2, 2]);
  FakeLink.offers = false;
  void publishVideo(call, "camera", {} as MediaStreamTrack, "1080p30");
  assert.deepEqual(tracks(), [3, 3]);
  void publishVideo(call, "screen", {} as MediaStreamTrack, "1080p30");
  assert.deepEqual(tracks(), [4, 4], "a screen shared while another negotiation is under way");
  void publishScreenAudio(call, {} as MediaStreamTrack);
  assert.deepEqual(tracks(), [5, 5], "and its sound");
  FakeLink.offers = true;
  const direct = await joinVoice(options("p2p"));
  context.after(() => leaveVoice(direct));
  assert.deepEqual(seen.slice(1), [[6, 6]], "a direct link, before its offer");
});

class FakeWorker {
  static made: FakeWorker[] = [];
  onmessage: ((event: { data: CipherNews }) => void) | null = null;
  onerror: (() => void) | null = null;
  answers = true;
  late = 0;
  ended = false;
  orders: CipherOrder[] = [];

  constructor() {
    FakeWorker.made.push(this);
    setTimeout(() => this.onmessage?.({ data: { type: "ready" } }), 1);
  }

  postMessage(order: CipherOrder): void {
    this.orders.push(order);
    if (order.type === "ping" && this.answers) {
      setTimeout(() => this.answers && this.onmessage?.({ data: { type: "pong" } }), this.late);
    }
  }

  terminate(): void {
    this.ended = true;
  }
}

test("a worker that dies without a word is noticed, and a slow one never ends a sound call", async (context) => {
  const shared = globalThis as unknown as Record<string, unknown>;
  for (const [name, value] of [["Worker", FakeWorker], ["RTCRtpScriptTransform", class {}]] as const) {
    const given = shared[name];
    shared[name] = value;
    context.after(() => (shared[name] = given));
  }
  const { PULSE_MISSES, PULSE_MS, openCipher } = await import("../src/lib/voiceSeal.ts");
  const { sealState } = await import("../src/lib/sealView.ts");
  mock.timers.enable({ apis: ["setTimeout", "setInterval"] });
  context.after(() => mock.timers.reset());
  const pass = (ms: number): void => {
    for (let spent = 0; spent < ms; spent += 500) {
      mock.timers.tick(500);
    }
  };
  const failures: string[] = [];
  const open = async (): Promise<{ cipher: InstanceType<typeof MediaCipher>; worker: FakeWorker }> => {
    const opening = openCipher("42", (failure) => failures.push(failure.message));
    mock.timers.tick(1);
    const worker = FakeWorker.made.at(-1);
    assert.ok(worker !== undefined);
    return { cipher: await opening, worker };
  };
  const { cipher, worker } = await open();
  cipher.follow(["42", "43"], true);
  cipher.agreed(senders(["42", "43"]));
  assert.equal(sealView(get(sealState)).phase, "ready");
  pass(10 * 60_000);
  worker.late = PULSE_MS * (PULSE_MISSES - 1);
  pass(10 * 60_000);
  assert.deepEqual([failures, worker.ended, sealView(get(sealState)).phase], [[], false, "ready"], "a slow answer is still an answer");
  worker.answers = false;
  pass(PULSE_MS * PULSE_MISSES - 1_000);
  assert.deepEqual(failures, []);
  pass(PULSE_MS * 2);
  assert.deepEqual([failures.length, worker.ended], [1, true]);
  assert.notEqual(sealView(get(sealState)).phase, "ready", "the screen stops saying encrypted before the call is made again");
  assert.equal(worker.orders.findLast((order) => order.type === "grant")?.id, null);
  cipher.close();
  const next = await open();
  next.cipher.close();
  pass(60_000);
  assert.deepEqual([failures.length, next.worker.ended], [1, true], "a call left is not watched any more");

  const first = openCipher("42", (failure) => failures.push(failure.message));
  const slow = FakeWorker.made.at(-1);
  const second = openCipher("42", (failure) => failures.push(failure.message));
  const kept = FakeWorker.made.at(-1);
  assert.ok(slow !== undefined && kept !== undefined);
  slow.onmessage?.({ data: { type: "ready" } });
  kept.onmessage?.({ data: { type: "ready" } });
  slow.onmessage?.({ data: { type: "ready" } });
  const [overtaken, current] = await Promise.all([first, second]);
  overtaken.close();
  assert.ok(get(sealState) !== null, "a start overtaken by another one does not clear the state of the call");
  kept.onerror?.();
  assert.equal(failures.length, 2, "the loss of the worker in use is still told");
  current.close();
});

type Reactions = { transform?: (event: unknown) => void };

test("the worker sends nothing it could not seal and hands over nothing it could not open", async () => {
  const scope = globalThis as unknown as {
    postMessage?: (news: CipherNews) => void;
    onmessage?: (event: { data: CipherOrder }) => void;
    onrtctransform?: (event: unknown) => void;
  } & Reactions;
  const interval = globalThis.setInterval;
  const news: CipherNews[] = [];
  scope.postMessage = (told) => news.push(told);
  globalThis.setInterval = (() => 0) as unknown as typeof setInterval;
  await import("../src/lib/voiceCryptoWorker.ts");
  globalThis.setInterval = interval;
  assert.deepEqual(news, [{ type: "ready" }]);
  const tell = (order: CipherOrder): void => scope.onmessage?.({ data: order });
  const flow = async (line: number, side: "send" | "receive", mimeType: string | undefined, frames: Uint8Array[]): Promise<Uint8Array[]> => {
    const passed: Uint8Array[] = [];
    let finished = (): void => undefined;
    const done = new Promise<void>((resolve) => (finished = resolve));
    scope.onrtctransform?.({
      transformer: {
        options: { line, side },
        readable: new ReadableStream({
          start(controller) {
            for (const frame of frames) {
              controller.enqueue({ data: frame.slice().buffer, getMetadata: () => ({ mimeType }) });
            }
            controller.close();
          },
        }),
        writable: new WritableStream<{ data: ArrayBuffer }>({
          write: (frame) => void passed.push(new Uint8Array(frame.data)),
          close: () => finished(),
        }),
      },
    });
    await done;
    return passed;
  };
  const opus = "audio/opus";
  assert.deepEqual(await flow(1, "send", opus, [WORDS]), [], "a line nobody described");
  tell({ type: "assign", line: 1, kind: "voice", user: null });
  assert.deepEqual(await flow(1, "send", opus, [WORDS]), [], "no key yet");
  tell({ type: "install", keys: epochKeys(1, 0) });
  tell({ type: "grant", id: 1, lasts: null });
  await new Promise((resolve) => setTimeout(resolve, 20));
  const sent = await flow(1, "send", opus, [WORDS, WORDS]);
  assert.equal(sent.length, 2);
  assert.ok(sent.every((frame) => readTrailer(frame) !== null && !hex(frame).includes(hex(WORDS))));
  assert.deepEqual(await flow(1, "send", "video/av1", [WORDS]), [], "a codec nobody reviewed");
  for (const { name, media, codec, plain } of vectors.frames.filter((vector) => vector.codec !== "vp9")) {
    assert.equal(unnamedCodec(media, bytes(plain)), codec, `${name}, in a browser that does not name the codec`);
  }
  assert.equal((await flow(1, "send", undefined, [WORDS])).length, 1);
  tell({ type: "grant", id: null, lasts: null });
  assert.deepEqual(await flow(1, "send", opus, [WORDS]), []);
  const other = await vaultOf(1, { now: 0 });
  other.grant(1);
  const fromBob = await other.seal("voice", "opus", WORDS);
  assert.ok(fromBob !== null);
  tell({ type: "assign", line: 2, kind: "voice", user: "43" });
  const heard = await flow(2, "receive", opus, [new Uint8Array(0), WORDS, fromBob, fromBob]);
  assert.deepEqual(heard.map(hex), [hex(WORDS)], "the clear frame and the replay are dropped");
});

const OK: MlsReply = {
  verdict: "ok",
  group_info: "AA==",
  ratchet_tree: "AA==",
  commit: undefined,
  welcome: undefined,
  free: () => undefined,
};

class Bench {
  now = 1_000_000;
  sent: number[] = [];
  views: MlsView[] = [];
  opened = 0;
  freed = 0;
  confirmed = 0;
  lost = 0;
  timers: { run: () => void; ms: number; off: boolean }[] = [];
  reply: MlsReply = OK;
  epoch: bigint | undefined = undefined;
  crash = false;
  reserve = new PackageReserve();

  engine(): MlsEngine {
    this.opened += 1;
    const answer = (): MlsReply => {
      if (this.crash) {
        throw new Error("stopped");
      }
      return this.reply;
    };
    return {
      free: () => {
        this.freed += 1;
      },
      key_package: () => "AA==",
      signature_key: () => "clé",
      group_id: () => "AA==",
      epoch: () => this.epoch,
      admission: () => undefined,
      authenticator: () => undefined,
      members: () => ["42", "43"],
      senders: () => undefined,
      external_sender: answer,
      create: answer,
      welcome: answer,
      proposals: answer,
      commit: answer,
      rejected: answer,
    };
  }

  link(): MlsLink {
    return {
      open: () => this.engine(),
      send: (op) => this.sent.push(op) > 0,
      roster: () => ["42", "43"],
      publish: (view) => this.views.push(view),
      agreed: () => {
        this.confirmed += 1;
      },
      lost: () => {
        this.lost += 1;
      },
      reserve: this.reserve,
      now: () => this.now,
      later: (run, ms) => {
        const timer = { run, ms, off: false };
        this.timers.push(timer);
        return timer as unknown as ReturnType<typeof setTimeout>;
      },
      cancel: (handle) => {
        (handle as unknown as { off: boolean }).off = true;
      },
    };
  }
}

const WELCOME = { channel_id: CHANNEL, to: "clé", group_id: "AA==", epoch: 1, welcome: "AA==", confirmation_tag: "AA==" };

test("only a welcome or a commit relayed by the server lets anything out, whatever the phase", () => {
  const bench = new Bench();
  const driver = new MlsDriver(bench.link(), CHANNEL, "42");
  const silent = (phase: string): void => {
    assert.equal(driver.view().phase, phase);
    assert.equal(driver.view().confirmed, false, `aucune trame ne sort dans une phase sans époque confirmée : ${phase}`);
    assert.equal(bench.confirmed - bench.lost, 0, phase);
  };
  silent("loading");
  driver.start();
  silent("waiting");
  driver.receive("VOICE_MLS_CREATE", { channel_id: CHANNEL, to: "clé", group_id: "AA==" });
  silent("synced");
  assert.ok(bench.views.some((view) => view.phase === "founding" && !view.confirmed));
  driver.receive("VOICE_MLS_REJECTED", { channel_id: CHANNEL, to: "clé", op: 19, reason: "not_founder" });
  assert.equal(bench.confirmed, 0, "une fondation refusée n'ouvre aucun envoi");
  silent("waiting");
  bench.reply = { ...OK, commit: "AA==" };
  driver.receive("VOICE_MLS_PROPOSALS", { channel_id: CHANNEL, to: "clé", group_id: "AA==", epoch: 0, proposals: ["AA=="], committer: "42" });
  silent("committing");
  bench.reply = OK;
  driver.receive("VOICE_MLS_WELCOME", WELCOME);
  assert.deepEqual([driver.view().phase, driver.view().confirmed, bench.confirmed], ["synced", true, 1]);
  driver.receive("VOICE_MLS_REJECTED", { channel_id: CHANNEL, op: 17, reason: "unavailable" });
  silent("resyncing");
  driver.fail("arrêté");
  silent("unavailable");
  driver.stop();
  assert.equal(bench.views.at(-1)?.phase, "idle");
  assert.equal(bench.views.at(-1)?.confirmed, false);
});

test("an exhausted budget keeps the former engine, suspends the sending and comes back by itself", () => {
  const bench = new Bench();
  const driver = new MlsDriver(bench.link(), CHANNEL, "42");
  driver.start();
  for (let round = 1; round < KEY_PACKAGE_BUDGET; round += 1) {
    driver.receive("VOICE_MLS_RESET", { channel_id: CHANNEL, to: "clé" });
  }
  driver.receive("VOICE_MLS_WELCOME", WELCOME);
  assert.equal(driver.view().confirmed, true);
  const freed = bench.freed;
  driver.receive("VOICE_MLS_RESET", { channel_id: CHANNEL, to: "clé" });
  assert.equal(bench.freed, freed, "budget épuisé : ancien moteur gardé");
  assert.deepEqual([driver.view().confirmed, bench.lost], [false, 1], "budget épuisé : envoi suspendu");
  const timer = bench.timers.at(-1);
  assert.equal(timer?.ms, KEY_PACKAGE_REFILL_MS);
  bench.now += KEY_PACKAGE_REFILL_MS;
  timer?.run();
  assert.equal(bench.opened, KEY_PACKAGE_BUDGET + 1);
  driver.receive("VOICE_MLS_WELCOME", WELCOME);
  assert.equal(driver.view().confirmed, true);
  driver.stop();
});

test("six cuts in a row leave enough key packages to agree again at once", () => {
  const reserve = new PackageReserve();
  const waits = Array.from({ length: 7 }, (_, cut) => reserve.take(cut * 2_000));
  assert.deepEqual(waits, [0, 0, 0, 0, 0, 0, 0]);
});

test("a stopped module takes its packet back and tries again a bounded number of times", () => {
  const bench = new Bench();
  const driver = new MlsDriver(bench.link(), CHANNEL, "42");
  driver.start();
  driver.receive("VOICE_MLS_WELCOME", WELCOME);
  bench.crash = true;
  for (let stop = 1; stop <= CRASH_RETRIES + 1; stop += 1) {
    driver.receive("VOICE_MLS_WELCOME", WELCOME);
    assert.equal(bench.sent.at(-1), OP_WITHDRAW, "un module arrêté retire son paquet");
    assert.deepEqual([driver.view().phase, driver.view().confirmed], ["unavailable", false]);
    assert.equal(driver.view().retrying, stop <= CRASH_RETRIES);
    const waiting = bench.timers.filter((timer) => !timer.off);
    assert.equal(waiting.length, stop <= CRASH_RETRIES ? 1 : 0);
    for (const timer of waiting) {
      assert.equal(timer.ms, RETRY_MS);
      timer.off = true;
      bench.now += RETRY_MS;
      timer.run();
    }
  }
  driver.stop();
});

test("no text of an encrypted call shows a green lock while nothing is sent, nor calls it verified", () => {
  const base = { mode: "p2p", transport: "direct", relayedPeers: 0, videoRelayed: false, relaySecure: true, links: [] } as const;
  const seal = (patch: Partial<SealState>): SealState => ({ ...new Desk().cipher.state, ...patch });
  const states: [SealState | null, string, string][] = [
    [null, "pending", "pending"],
    [seal({}), "pending", "pending"],
    [seal({ reason: "alone" }), "alone", "pending"],
    [seal({ reason: "departed" }), "pending", "pending"],
    [seal({ reason: "offline", failed: true }), "failed", "bad"],
    [seal({ sending: true, reason: null }), "switching", "pending"],
    [seal({ sending: true, reason: null, proof: { authenticator: new Uint8Array(32), holders: [] } }), "ready", "ok"],
    [seal({ sending: true, reason: null, doubled: ["43"], proof: { authenticator: new Uint8Array(32), holders: [] } }), "suspect", "bad"],
    [seal({ sending: true, reason: null, doubled: ["42"] }), "suspect", "bad"],
  ];
  for (const [state, phase, tone] of states) {
    const view = sealView(state);
    const status = encryptionStatus({ ...base, seal: view });
    assert.deepEqual([view.phase, status.tone], [phase, tone]);
    assert.doesNotMatch(`${status.label} ${status.detail}`, /vérifié\b(?!e)|DTLS|garanti|totale/);
    if (phase === "ready") {
      assert.match(status.label, /expérimental/);
      assert.match(status.detail, /l'identité des participants n'est pas vérifiée/);
    }
  }
  assert.equal(
    SEAL_FAILURE,
    "La sécurisation de l'appel a échoué. Votre son et votre image ne sont pas envoyés. Nouvel essai en cours.",
  );
  assert.match(outsideNote(["Bob"], true) ?? "", /Bob\. Cette personne n'entend rien et n'est pas entendue\. Si cela dure, déconnectez cette personne du vocal ou quittez l'appel/);
  assert.match(outsideNote(["Bob", "Zoé"], false) ?? "", /Bob et Zoé\. .*quittez l'appel ou demandez à un modérateur/);
  assert.equal(outsideNote([], true), null);
  assert.match(robotNote(1) ?? "", /n'entend rien et ne peut pas être entendu/);
  assert.equal(robotNote(0), null);
});

test("the developer panel does not call a lone member synchronised while others are in the channel", () => {
  const view: MlsView = { ...new MlsDriver(new Bench().link(), CHANNEL, "42").view(), phase: "synced", members: ["42"] };
  assert.equal(mlsPhaseLabel(view, 2), "en attente des autres participants…");
  assert.equal(mlsPhaseLabel(view, 0), "seul dans le groupe");
  assert.equal(mlsPhaseLabel({ ...view, members: ["42", "43"], confirmed: true }, 1), "synchronisé");
});

test("the state shown before entering is the one of the call in progress, else the choice made", () => {
  type Seen = Parameters<typeof callSealed>[0];
  const place = { guildId: "1", channelId: CHANNEL };
  const seen = (own: boolean | undefined, chosen: boolean, kind = "voice"): Seen =>
    ({
      user: { id: "42" },
      voiceStates: own === undefined ? { 42: { ...place, encrypted: !chosen } } : { 43: { ...place, encrypted: own } },
      channels: [{ id: CHANNEL, kind, voice_encrypted: chosen }],
      dms: [{ id: "7", call_encrypted: true }],
    }) as unknown as Seen;
  assert.equal(callSealed(seen(undefined, true), CHANNEL), true);
  assert.equal(callSealed(seen(undefined, false), CHANNEL), false);
  assert.equal(callSealed(seen(true, false), CHANNEL), true);
  assert.equal(callSealed(seen(false, true), CHANNEL), false);
  assert.equal(callSealed(seen(undefined, true, "stage"), CHANNEL), false);
  assert.equal(callSealed(seen(undefined, false), "7"), true);
  const robot = seen(false, true);
  robot.voiceStates["43"].bot = true;
  assert.equal(callSealed(robot, CHANNEL), true, "a robot left alone does not hold the call open");
});

test("the server never receives a picture of a screen shared in an encrypted call, nor during a reconnection", () => {
  const voice = { connected: true, guildId: "1", encrypted: false };
  assert.equal(previewAllowed(voice), true);
  assert.equal(previewAllowed({ ...voice, encrypted: true }), false);
  assert.equal(previewAllowed({ ...voice, connected: false, encrypted: undefined }), false);
  assert.equal(previewAllowed({ ...voice, guildId: null }), false);
  const publisher = readFileSync(new URL("../src/lib/streamPreview.ts", import.meta.url), "utf8");
  assert.match(publisher, /const blob = allowed\(\) \? await snapshot\(video\)/);
  assert.match(publisher, /!stopped && allowed\(\) \? await upload\(blob\)/);
});

test("a channel edited while somebody else encrypts it is not put back to clear", () => {
  const form = readFileSync(new URL("../src/components/ChannelEdit.svelte", import.meta.url), "utf8");
  assert.match(form, /const initial = untrack\(\(\) => channel\);/);
  assert.match(form, /encrypted !== \(initial\?\.voice_encrypted === true\)\) \{\s*patch\.voice_encrypted = encrypted;/);
});

test("a call announced as encrypted never opens in the clear, and the kit stays out of the startup bundle", () => {
  assert.equal(canSealMedia(), false, "a runtime without encoded transforms does not claim it can encrypt");
  const session = readFileSync(new URL("../src/lib/voiceSession.ts", import.meta.url), "utf8");
  const refusal = session.indexOf("if (!server.encrypted && (boarding.sealed || (!resumed && remembered(server.channel_id))))");
  assert.match(session, /const resumed = restoring && clearRoom === server\.channel_id;/);
  assert.ok(refusal > 0 && refusal < session.indexOf("media.joinVoice({"));
  assert.match(session, /if \(server\.encrypted\) \{\s*const \[\{ openCipher \}\] = await Promise\.all\(\[import\("\.\/voiceSeal"\), import\("\.\/voiceMls"\)\]\);/);
  const store = readFileSync(new URL("../src/lib/store.ts", import.meta.url), "utf8");
  assert.doesNotMatch(store, /voiceSeal|mediaCipher|frameCrypto|sealView/);
  assert.match(store, /relayFor\(relayCode, server\.channel_id, server\.encrypted\)/);
});
