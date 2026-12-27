import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import test from "node:test";
import type { MediaKind } from "../src/lib/frameCrypto.ts";
import type { EpochKeys, Opened } from "../src/lib/frameVault.ts";
import type { CipherNews, CipherOrder } from "../src/lib/voiceCryptoWorker.ts";
import type { RelayFrame } from "../src/lib/relay/protocol.ts";
import type { MlsSenders } from "../src/lib/voiceMlsDriver.ts";
import { hookModules } from "./support/modules.ts";

hookModules();
const { marked, readTrailer } = await import("../src/lib/frameCrypto.ts");
const { MediaCipher } = await import("../src/lib/mediaCipher.ts");
const { DEPARTURE_MS, FAILURE_MS, SWITCH_DELAY_MS } = await import("../src/lib/mediaGate.ts");
const { blocksOf, callCode, holderPrint, readProof, spoken } = await import("../src/lib/callProof.ts");
const { plainName, sameName } = await import("../src/lib/callNames.ts");
const { LANE_MAX, RelayVeil } = await import("../src/lib/relay/veil.ts");
const { RelaySession } = await import("../src/lib/relay/session.ts");
const { withoutAudioLevel } = await import("../src/lib/sdp.ts");
const { doubledNote, sealView, strangerNote } = await import("../src/lib/sealView.ts");
const { ENTERED_MAX, SEEN_MAX, parseRooms, withEntered, withSeen, without } = await import("../src/lib/sealMemory.ts");

const AUDIO = 1;
const SCREEN = 2;
const CAMERA = 3;
const SCREEN_AUDIO = 4;
const KEY_PICTURE = 0x10;
const LATER_PICTURE = 0x11;

const settle = (): Promise<void> => new Promise((resolve) => setImmediate(resolve));

function source(path: string): string {
  return readFileSync(new URL(`../src/${path}`, import.meta.url), "utf8");
}

class Wire {
  static made: Wire[] = [];
  readonly sent: (string | ArrayBuffer)[] = [];
  readyState = 1;
  bufferedAmount = 0;
  binaryType = "";
  onopen: (() => void) | null = null;
  onmessage: ((event: { data: unknown }) => void) | null = null;
  onclose: (() => void) | null = null;

  constructor() {
    Wire.made.push(this);
  }

  send(data: string | ArrayBuffer): void {
    this.sent.push(data);
  }

  close(): void {
    this.readyState = 3;
  }

  frames(): Uint8Array[] {
    return this.sent.filter((data) => typeof data !== "string").map((data) => new Uint8Array(data as ArrayBuffer));
  }
}

type Inner = {
  link: { connect(): void };
  outlet: { sendMedia(kind: number, keyframe: boolean, stamp: number, payload: Uint8Array): boolean };
};

type Sealer = {
  state: { sending: boolean };
  seal(kind: MediaKind, payload: Uint8Array): Promise<Uint8Array | null>;
  open(kind: MediaKind, user: string, payload: Uint8Array): Promise<Opened>;
};

function opened(sealed: boolean): { session: InstanceType<typeof RelaySession>; inner: Inner; wire: Wire } {
  Object.defineProperty(globalThis, "WebSocket", { configurable: true, writable: true, value: Wire });
  const session = new RelaySession("wss://example.org/api/v1/voice/relay", () => "t", sealed);
  const inner = session as unknown as Inner;
  inner.link.connect();
  const wire = Wire.made.at(-1) as Wire;
  wire.onopen?.();
  wire.onmessage?.({ data: JSON.stringify({ op: "ready", audio_max_bytes: 1_500, video_max_bytes: 524_288 }) });
  assert.equal(session.ready, true);
  return { session, inner, wire };
}

const WORDS = Uint8Array.from([0x78, 1, 2, 3, 4, 5]);

function speak(inner: Inner): void {
  for (const kind of [AUDIO, SCREEN, CAMERA, SCREEN_AUDIO]) {
    inner.outlet.sendMedia(kind, true, 20_000, Uint8Array.from([KEY_PICTURE, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9]));
  }
}

test("the relay of an encrypted call puts nothing on the network without a cipher, behind a closed gate or once its worker is gone", async () => {
  const { session, inner, wire } = opened(true);
  assert.equal(session.sealed, true);
  speak(inner);
  await settle();
  assert.equal(wire.frames().length, 0, "no cipher yet");
  const cipher: Sealer = {
    state: { sending: false },
    seal: () => Promise.resolve(Uint8Array.from([1, 2, 3])),
    open: () => Promise.resolve({ refused: "unknown" }),
  };
  session.cover(cipher);
  speak(inner);
  await settle();
  assert.equal(wire.frames().length, 0, "the gate is closed");
  cipher.state.sending = true;
  cipher.seal = () => Promise.resolve(null);
  speak(inner);
  await settle();
  assert.equal(wire.frames().length, 0, "the worker refuses to seal");
  cipher.seal = () => new Promise(() => undefined);
  speak(inner);
  await settle();
  assert.equal(wire.frames().length, 0, "the worker does not answer any more");
  session.close();
  speak(inner);
  await settle();
  assert.equal(wire.frames().length, 0, "the session is closed");

  const clear = opened(false);
  assert.equal(clear.session.sealed, false);
  speak(clear.inner);
  assert.equal(clear.wire.frames().length, 4, "a call in the clear still uses the relay");
  clear.session.close();
});

test("every sender of the relay goes through the same outlet, and a lost worker never falls back to it", () => {
  const session = source("lib/relay/session.ts");
  assert.equal(session.match(/\.sendMedia\(/g)?.length, session.match(/this\.outlet\.sendMedia\(/g)?.length);
  assert.match(session, /new RelayVideoSender\(source, track, this\.outlet\)/);
  assert.equal(source("lib/relay/audio.ts").includes("sendMedia"), false);
  assert.match(source("lib/voiceSession.ts"), /openCipher\(user\?\.id \?\? "0", \(failure\) => recoverVoice\(epoch, failure, false\)\)/);
  assert.match(source("lib/voiceSession.ts"), /if \(linked && voiceConnection !== null && rtc !== null && rtc\.fallBackToRelay/);
});

type Sent = { kind: number; keyframe: boolean; stamp: number; head: number };

function veiled(): {
  veil: InstanceType<typeof RelayVeil>;
  sent: Sent[];
  sealing: ((answer: Uint8Array | null) => void)[];
  opening: ((answer: Opened) => void)[];
} {
  const sent: Sent[] = [];
  const sealing: ((answer: Uint8Array | null) => void)[] = [];
  const opening: ((answer: Opened) => void)[] = [];
  const veil = new RelayVeil({
    backlog: 0,
    open: true,
    sendMedia: (kind, keyframe, stamp, payload) => sent.push({ kind, keyframe, stamp, head: payload[0] }) > 0,
  });
  veil.cover({
    state: { sending: true },
    seal: () => new Promise((resolve) => sealing.push(resolve)),
    open: () => new Promise((resolve) => opening.push(resolve)),
  });
  return { veil, sent, sealing, opening };
}

test("sealed frames leave in order, a hole in a video waits for a full picture and a stuck worker does not fill the memory", async () => {
  const { veil, sent, sealing } = veiled();
  let lost = 0;
  const picture = (keyframe: boolean, stamp: number): boolean =>
    veil.sendMedia(SCREEN, keyframe, stamp, new Uint8Array(4), () => (lost += 1));
  for (const [keyframe, stamp] of [[true, 1], [false, 2], [false, 3], [true, 4], [false, 5]] as const) {
    assert.equal(picture(keyframe, stamp), true);
  }
  assert.equal(veil.backlog, 20);
  sealing[4](Uint8Array.from([5]));
  sealing[3](Uint8Array.from([4]));
  sealing[2](Uint8Array.from([3]));
  await settle();
  assert.deepEqual(sent, [], "nothing passes the first one");
  sealing[0](Uint8Array.from([1]));
  sealing[1](null);
  await settle();
  assert.deepEqual(sent.map(({ stamp }) => stamp), [1, 4, 5]);
  assert.equal(lost, 2);
  assert.equal(veil.backlog, 0);
  for (let index = 0; index < LANE_MAX; index += 1) {
    assert.equal(picture(true, index), true);
  }
  assert.equal(picture(true, 99), false, "the lane is full");
  assert.equal(veil.sendMedia(9, true, 1, new Uint8Array(4)), false, "an unknown kind never leaves");
});

test("received frames keep their order, a hole asks for a full picture and the worker decides what a full picture is", async () => {
  const { veil, opening } = veiled();
  const played: [number, boolean][] = [];
  const missed: string[] = [];
  const hear = (kind: number, timestampUs: number, keyframe = false): void => {
    const frame: RelayFrame = { kind, keyframe, sender: "43", timestampUs, payload: new Uint8Array(4) };
    veil.receive(frame, (heard) => played.push([heard.timestampUs, heard.keyframe]), (sender, of) => missed.push(`${sender}:${of}`));
  };
  hear(CAMERA, 1);
  hear(CAMERA, 2, true);
  hear(CAMERA, 3);
  hear(CAMERA, 4);
  hear(AUDIO, 5);
  opening[1]({ bytes: Uint8Array.from([LATER_PICTURE]) });
  opening[2]({ refused: "unknown" });
  opening[3]({ refused: "replayed" });
  opening[4]({ bytes: Uint8Array.from([0]) });
  await settle();
  assert.deepEqual(played, [[5, false]], "the voice does not wait for the camera");
  opening[0]({ bytes: Uint8Array.from([KEY_PICTURE]) });
  await settle();
  assert.deepEqual(played, [[5, false], [1, true], [2, false]], "the mark set by the server is not believed");
  assert.deepEqual(missed, ["43:3"], "a repeated frame does not ask for anything");
  hear(AUDIO, 6);
  veil.close();
  opening[5]({ bytes: Uint8Array.from([0]) });
  await settle();
  assert.equal(played.length, 3, "nothing is played after the end");
});

test("a frame that fails to be sealed, opened or played costs that frame only, never the ones behind it", async () => {
  const { veil, sent, sealing, opening } = veiled();
  let lost = 0;
  const failures: ((failure: Error) => void)[] = [];
  const cipher: Sealer = {
    state: { sending: true },
    seal: () => new Promise((resolve, reject) => void (sealing.push(resolve), failures.push(reject))),
    open: () => new Promise((resolve, reject) => void (opening.push(resolve), failures.push(reject))),
  };
  veil.cover(cipher);
  for (const stamp of [1, 2]) {
    assert.equal(veil.sendMedia(AUDIO, false, stamp, new Uint8Array(4), () => (lost += 1)), true);
  }
  failures[0](new Error("detached"));
  sealing[1](Uint8Array.from([2]));
  await settle();
  assert.deepEqual([sent.map(({ stamp }) => stamp), lost, veil.backlog], [[2], 1, 0]);

  failures.length = 0;
  const played: number[] = [];
  const missed: string[] = [];
  for (const stamp of [1, 2, 3]) {
    veil.receive(
      { kind: AUDIO, keyframe: false, sender: "43", timestampUs: stamp, payload: new Uint8Array(4) },
      ({ timestampUs }) => {
        if (timestampUs === 2) {
          throw new Error("no sound output");
        }
        played.push(timestampUs);
      },
      (sender, kind) => missed.push(`${sender}:${kind}`),
    );
  }
  failures[0](new Error("the worker is gone"));
  opening[1]({ bytes: Uint8Array.from([0]) });
  opening[2]({ bytes: Uint8Array.from([0]) });
  await settle();
  assert.deepEqual([played, missed], [[3], ["43:1"]], "the voice of that person comes back");
});

function epochKeys(id: number): EpochKeys {
  const key = (leaf: number): Uint8Array => new Uint8Array(createHash("sha256").update(`${id}:${leaf}`).digest().subarray(0, 16));
  return { id, epoch: id, own: 0, senders: ["42", "43"].map((user, leaf) => ({ leaf, user, key: key(leaf) })) };
}

test("a device that goes from the voice server to the relay and back never uses the same counter twice", async () => {
  type Scope = { postMessage?: (news: CipherNews) => void; onmessage?: (event: { data: CipherOrder }) => void; onrtctransform?: (event: unknown) => void };
  const scope = globalThis as unknown as Scope;
  const news: CipherNews[] = [];
  const interval = globalThis.setInterval;
  scope.postMessage = (told) => news.push(told);
  globalThis.setInterval = (() => 0) as unknown as typeof setInterval;
  await import("../src/lib/voiceCryptoWorker.ts");
  globalThis.setInterval = interval;
  const tell = (order: CipherOrder): void => scope.onmessage?.({ data: order });
  const linked: Uint8Array[] = [];
  let feed: ReadableStreamDefaultController<unknown> | null = null;
  const link = (line: number): void => {
    scope.onrtctransform?.({
      transformer: {
        options: { line, side: "send" },
        readable: new ReadableStream({ start: (controller) => void (feed = controller) }),
        writable: new WritableStream<{ data: ArrayBuffer }>({ write: (frame) => void linked.push(new Uint8Array(frame.data)) }),
      },
    });
    tell({ type: "assign", line, kind: "voice", user: null });
  };
  const direct = (): void => feed?.enqueue({ data: WORDS.slice().buffer, getMetadata: () => ({ mimeType: "audio/opus" }) });
  let ticket = 0;
  const relayed = (kind: MediaKind): void => {
    ticket += 1;
    const bytes = kind === "voice" ? WORDS.slice() : Uint8Array.from([KEY_PICTURE, ...new Array(20).fill(7)]);
    tell({ type: "seal", ticket, kind, bytes });
  };
  const sealedOnes = (): Uint8Array[] => news.flatMap((told) => (told.type === "sealed" && told.bytes !== null ? [told.bytes] : []));
  const answered = (): number => news.filter((told) => told.type === "sealed").length;
  const reached = async (done: () => boolean): Promise<void> => {
    const deadline = Date.now() + 20_000;
    while (!done() && Date.now() < deadline) {
      await new Promise((resolve) => setTimeout(resolve, 2));
    }
    assert.ok(done(), "the worker answers");
  };
  relayed("voice");
  await reached(() => answered() === 1);
  assert.deepEqual(news.filter((told) => told.type === "sealed"), [{ type: "sealed", ticket: 1, bytes: null }], "no key, no frame");
  let line = 0;
  for (const id of [1, 2]) {
    tell({ type: "install", keys: epochKeys(id) });
    tell({ type: "grant", id, lasts: null });
    await reached(() => {
      if (answered() === ticket) {
        relayed("voice");
      }
      const last = sealedOnes().at(-1);
      return last !== undefined && readTrailer(last)?.epoch === id;
    });
    await reached(() => answered() === ticket);
    for (let turn = 0; turn < 3; turn += 1) {
      link((line += 1));
      for (let frame = 0; frame < 20; frame += 1) {
        direct();
        relayed("voice");
        relayed("camera");
      }
      await reached(() => linked.length === line * 20 && answered() === ticket);
      for (let frame = 0; frame < 20; frame += 1) {
        relayed("voice");
      }
      await reached(() => answered() === ticket);
    }
  }
  const second = sealedOnes();
  assert.equal(linked.length, 2 * 3 * 20);
  assert.ok(second.length >= 2 * 3 * 60);
  const used = [...linked, ...second].map((frame) => {
    const trailer = readTrailer(frame);
    assert.ok(trailer !== null && marked(frame));
    return `${trailer.epoch}/${trailer.leaf}/${trailer.counter}`;
  });
  assert.equal(new Set(used).size, used.length);
  const own = second.at(-1) as Uint8Array;
  tell({ type: "open", ticket: 9_000, kind: "voice", user: "42", bytes: own });
  tell({ type: "open", ticket: 9_001, kind: "voice", user: "43", bytes: WORDS.slice() });
  await reached(() => news.filter((told) => told.type === "opened").length === 2);
  const answers = news.flatMap((told) => (told.type === "opened" ? [told.opened] : []));
  assert.ok(answers.every((answer) => "refused" in answer), "neither one's own frame nor a frame in the clear is played");
});

test("the loudness joined to every audio packet is refused on every link of an encrypted call, and only there", () => {
  const offer = [
    "v=0",
    "a=extmap-allow-mixed",
    "m=audio 9 UDP/TLS/RTP/SAVPF 111",
    "a=extmap:1 urn:ietf:params:rtp-hdrext:ssrc-audio-level",
    "a=extmap:4/recvonly urn:ietf:params:rtp-hdrext:csrc-audio-level vad=on",
    "a=extmap:6 urn:ietf:params:rtp-hdrext:encrypt urn:ietf:params:rtp-hdrext:ssrc-audio-level",
    "a=extmap:2 http://www.webrtc.org/experiments/rtp-hdrext/abs-send-time",
    "a=extmap:3 http://www.ietf.org/id/draft-holmer-rmcat-transport-wide-cc-extensions-01",
    "a=mid:0",
    "",
  ];
  const kept = offer.filter((line) => !line.includes("audio-level"));
  assert.equal(kept.length, offer.length - 3);
  for (const separator of ["\r\n", "\n"]) {
    assert.equal(withoutAudioLevel(offer.join(separator)), kept.join(separator));
  }
  const code = source("lib/webrtc.ts");
  assert.equal(code.match(/\.setRemoteDescription\(/g)?.length, 1, "one way in for the description of the other side");
  assert.match(code, /setRemoteDescription\(\{ type, sdp: cipher === null \? sdp : withoutAudioLevel\(sdp\) \}\)/);
  assert.equal(code.match(/await settleRemote\((peer|link)\.connection, (voice|link)\.cipher, /g)?.length, 3);
});

test("the call code and the fingerprints are the ones computed by another program", async () => {
  assert.deepEqual(await callCode(Uint8Array.from({ length: 32 }, (_, index) => index)), ["06099", "48638", "34905", "76571", "89282", "23282"]);
  const key = Uint8Array.from({ length: 32 }, (_, index) => (index * 7 + 3) & 0xff);
  const holder = { user: "128480289189134338", key };
  assert.deepEqual(await holderPrint(holder), ["50864", "10849", "98100", "96121", "53017", "76981"]);
  assert.notDeepEqual(await holderPrint({ user: "128480289189134339", key }), await holderPrint(holder), "the account is part of it");
  assert.deepEqual(blocksOf(new Uint8Array(32).fill(255)), new Array(6).fill("27775"));
  assert.deepEqual(blocksOf(new Uint8Array(32)), new Array(6).fill("00000"));
  assert.equal(spoken(["06099", "48638"]), "0 6 0 9 9, 4 8 6 3 8");
});

type Timer = { run: () => void; at: number; off: boolean };

class Desk {
  now = 0;
  readonly timers: Timer[] = [];
  readonly cipher = new MediaCipher(
    {
      post: () => undefined,
      attach: () => undefined,
      close: () => undefined,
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
    () => undefined,
  );

  wait(ms: number): void {
    const end = this.now + ms;
    for (;;) {
      const due = this.timers.filter((timer) => !timer.off && timer.at <= end).sort((left, right) => left.at - right.at)[0];
      if (due === undefined) {
        break;
      }
      due.off = true;
      this.now = Math.max(this.now, due.at);
      due.run();
    }
    this.now = end;
  }

  code(): number | null {
    const code = this.cipher.state.proof?.authenticator[0] ?? null;
    assert.equal(sealView(this.cipher.state).phase === "ready", code !== null, "the green shield and the code come and go together");
    return code;
  }
}

function senders(users: string[], epoch: number): MlsSenders {
  return {
    epoch: BigInt(epoch),
    own: 0,
    leaves: Uint32Array.from(users.keys()),
    users,
    signers: Uint8Array.from(users.flatMap((_, leaf) => new Array(32).fill(leaf + 1))),
    authenticator: new Uint8Array(32).fill(epoch),
    take_keys: () => new Uint8Array(users.length * 16).fill(epoch),
    free: () => undefined,
  };
}

test("the code is shown only while the latest key is the one that seals, never during a switch, a departure, a cut or a failure", async () => {
  const desk = new Desk();
  desk.cipher.follow(["42"], true);
  desk.cipher.agreed(senders(["42"], 1));
  assert.equal(desk.code(), null, "nobody else, nothing to compare");
  desk.cipher.follow(["42", "43"], true);
  assert.equal(desk.code(), null, "somebody without the key");
  desk.cipher.agreed(senders(["42", "43"], 2));
  assert.deepEqual([desk.cipher.state.sending, desk.code()], [false, null], "the others may not have the key yet");
  desk.wait(SWITCH_DELAY_MS);
  assert.deepEqual([desk.cipher.state.sending, desk.code()], [true, 2]);
  assert.deepEqual(desk.cipher.state.proof?.holders.map(({ leaf, user, key, own }) => [leaf, user, key[0], key.length, own]), [[0, "42", 1, 32, true], [1, "43", 2, 32, false]]);
  desk.wait(1_000);
  desk.cipher.follow(["42", "43", "44"], true);
  desk.cipher.agreed(senders(["42", "43", "44"], 3));
  assert.deepEqual([desk.cipher.state.sending, desk.code()], [true, null], "the former key still seals");
  desk.wait(SWITCH_DELAY_MS);
  assert.equal(desk.code(), 3, "an arrival changes the code");
  desk.wait(5_000);
  desk.cipher.follow(["42", "43"], true);
  assert.deepEqual([desk.cipher.state.sending, desk.code()], [true, null], "a departure is under way");
  desk.wait(DEPARTURE_MS);
  assert.deepEqual([desk.cipher.state.sending, desk.code(), desk.cipher.state.strangers], [false, null, ["44"]]);
  desk.cipher.agreed(senders(["42", "43"], 4));
  desk.wait(SWITCH_DELAY_MS);
  assert.equal(desk.code(), 4, "a departure changes the code");
  desk.cipher.follow(["42", "43"], false);
  assert.equal(desk.code(), null, "the server is out of reach");
  desk.cipher.follow(["42", "43"], true);
  assert.equal(desk.code(), 4);
  desk.cipher.lost();
  assert.deepEqual([desk.code(), desk.cipher.state.holders.length], [null, 0], "the agreement is lost");
  desk.wait(FAILURE_MS);
  assert.deepEqual([desk.cipher.state.failed, desk.code()], [true, null]);
});

test("whoever holds the keys is read from the group: a presence missing from the channel or present twice is named", async () => {
  const desk = new Desk();
  desk.cipher.follow(["42", "43", "45"], true);
  desk.cipher.agreed(senders(["42", "43", "44", "43"], 1));
  const { strangers, doubled, outside, holders } = desk.cipher.state;
  assert.deepEqual([strangers, doubled, outside], [["44"], ["43"], ["45"]]);
  assert.deepEqual(holders.map((holder) => holder.user), ["42", "43", "44", "43"], "the list is the one of the group");
  assert.match(strangerNote(["Mallory"]) ?? "", /^Ce compte détient les clés de l'appel sans être dans le salon : Mallory\./);
  assert.match(strangerNote(["Mallory", "Oscar"]) ?? "", /^Ces comptes détiennent .* : Mallory et Oscar\./);
  assert.match(doubledNote(["Bob"]) ?? "", /en double .* : Bob\./);
  assert.deepEqual([strangerNote([]), doubledNote([])], [null, null]);
  const view = await readProof({ authenticator: new Uint8Array(32), holders });
  assert.equal(view.prints.size, 4);
  assert.notDeepEqual(view.prints.get(1), view.prints.get(3), "two presences of one account show two fingerprints");
});

test("no warning about who holds the keys leaves the shield green", () => {
  const desk = new Desk();
  desk.cipher.follow(["42", "43"], true);
  desk.cipher.agreed(senders(["42", "43", "43"], 1));
  desk.wait(SWITCH_DELAY_MS);
  const { sending, doubled, proof } = desk.cipher.state;
  assert.deepEqual([sending, doubled], [true, ["43"]]);
  assert.notEqual(proof, null, "the fingerprints stay readable, to tell the two presences apart");
  assert.equal(sealView(desk.cipher.state).phase, "suspect");
  assert.match(sealView(desk.cipher.state).detail, /Ne dites rien de confidentiel, quittez l'appel/);
  desk.cipher.agreed(senders(["42", "43"], 2));
  desk.wait(SWITCH_DELAY_MS);
  assert.equal(sealView(desk.cipher.state).phase, "ready");

  const own = new Desk();
  own.cipher.follow(["42"], true);
  own.cipher.agreed(senders(["42", "42"], 1));
  own.wait(SWITCH_DELAY_MS);
  assert.deepEqual([own.cipher.state.doubled, sealView(own.cipher.state).phase], [["42"], "suspect"], "one's own account twice, nobody else in the channel");

  const foreign = new Desk();
  foreign.cipher.follow(["42", "43"], true);
  foreign.cipher.agreed(senders(["42", "43", "44"], 1));
  for (let step = 0; step < 100; step += 1) {
    foreign.wait(100);
    assert.deepEqual(foreign.cipher.state.strangers, ["44"]);
    assert.notEqual(sealView(foreign.cipher.state).phase, "ready", `${step}`);
  }
});

test("a name next to a fingerprint can neither hide, nor turn the text around, nor pass for another one unnoticed", () => {
  assert.equal(plainName("\u202eboB\u202c", "compte 4"), "boB", "what is shown is what is written");
  assert.equal(plainName("Zoé 👩\u200d🚀", "compte 4"), "Zoé 👩\u200d🚀");
  for (const empty of ["", " ", "\u200b\u2060", "\u3164", "\u202e", "\u2800\u00a0"]) {
    assert.equal(plainName(empty, "compte 4"), "compte 4");
  }
  for (const twin of ["Bob", "bob", "B\u200bob", "\uff22ob", " Bob\u00a0", "Bo\u00adb", "\u2067Bob\u2069"]) {
    assert.equal(sameName("Bob", twin), true, JSON.stringify(twin));
  }
  assert.equal(sameName("Bob", "Bobby"), false);
});

test("the rooms seen encrypted are bounded, those entered are kept first and an unreadable memory is empty", () => {
  let rooms = parseRooms(null);
  rooms = withEntered(rooms, "7");
  const many = Array.from({ length: SEEN_MAX + 50 }, (_, index) => String(1_000 + index));
  rooms = withSeen(rooms, many);
  assert.equal(rooms.seen.length, SEEN_MAX);
  assert.deepEqual(rooms.entered, ["7"], "a flood of announced rooms does not push out a room entered");
  assert.deepEqual(withSeen(rooms, many), rooms, "the same announcement changes nothing");
  assert.equal(withSeen(rooms, ["7"]), rooms);
  for (let index = 0; index < ENTERED_MAX + 5; index += 1) {
    rooms = withEntered(rooms, String(5_000 + index));
  }
  assert.equal(rooms.entered.length, ENTERED_MAX);
  assert.equal(rooms.entered.includes("7"), false);
  assert.equal(without(withSeen(rooms, ["8"]), "8").seen.includes("8"), false);
  assert.deepEqual(parseRooms(JSON.stringify(rooms)), rooms);
  for (const spoiled of ["", "{", "4", "[]", '{"entered":3,"seen":{"0":"1"}}', '{"entered":[1,null,"x","9".repeat]}', '{"seen":["../1"]}']) {
    assert.deepEqual(parseRooms(spoiled), { entered: [], seen: [] }, spoiled);
  }
});

test("the memory, the dialog and the code stay out of the startup bundle, and logging out erases the memory", () => {
  for (const path of ["App.svelte", "lib/store.ts"]) {
    assert.doesNotMatch(source(path), /^\s*import (?!type).*(sealMemory|sealWatch|unsealedGate|callProof|CallProof|sealView)/m, path);
  }
  const store = source("lib/store.ts");
  assert.match(store, /export async function signOut\(\)[\s\S]*?dropSession\(closed \? null : SIGN_OUT_OWED\);\s*if \(leaving !== undefined\) \{\s*remember\(`rcord\.sealed\.v1:\$\{leaving\}`, null\);/);
  assert.match(source("lib/sealMemory.ts"), /return `rcord\.sealed\.v1:\$\{userId\}`;/);
  assert.match(source("lib/accounts.ts"), /export async function forget\([^{]*\{\s*save\([^;]*;\s*forgetRooms\(target\.id\);/);
  assert.match(store, /if \(before !== voiceEpoch\) \{\s*return;\s*\}\s*if \(!\(await gate\.mayEnter\(channelId\)\)\) \{\s*return false;/);
  assert.equal(store.match(/api\.joinVoice\(/g)?.length, 1, "one way into a call");
});
