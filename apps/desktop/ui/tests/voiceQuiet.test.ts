import assert from "node:assert/strict";
import { afterEach, mock, test } from "node:test";
import { DEFAULT_AUDIO_PREFS, STANDARD_VAD_THRESHOLD, inputMode, patchAudioPrefs } from "../src/lib/audioPrefs.ts";
import type { AudioPrefs, VoiceTuning } from "../src/lib/audioPrefs.ts";
import { keepDetection, noiseModePatch } from "../src/lib/noiseSuppression.ts";
import type { OutgoingAudio as Outgoing } from "../src/lib/outgoing.ts";
import type { AppState } from "../src/lib/store.ts";
import type { VoiceActivation } from "../src/lib/webrtc.ts";
import {
  AUTO_THRESHOLD_MAX,
  CLOSED_GATE,
  GATE_HOLD_MS,
  IDLE_DETECTOR,
  LOUD_LEVEL,
  ROOM_FLOOR_MIN,
  SPEECH_HOLD_MS,
  autoThreshold,
  detectorSensitivity,
  stepDetector,
  stepGate,
  trackFloor,
} from "../src/lib/voiceGate.ts";
import { sharedModule } from "./support/render.ts";

const RATE = 48_000;
const BLOCK = 128;
const WINDOW_MS = 20;
const TUNING: VoiceTuning = { ptt_enabled: false, vad_threshold: STANDARD_VAD_THRESHOLD };

type Port = { onmessage: ((event: { data: unknown }) => void) | null; postMessage: (data: unknown) => void };
type Processor = { port: Port; process: (inputs: Float32Array[][]) => boolean };

let clock = 0;
let processor: Processor | null = null;
let registered: (new () => Processor) | null = null;
let unreachable = false;

class FakeTrack {
  enabled = true;
  readonly kind = "audio";
  clone(): FakeTrack {
    return new FakeTrack();
  }
  stop(): void {
    this.enabled = false;
  }
}

class FakeStream {
  private readonly tracks: FakeTrack[];
  constructor(tracks: FakeTrack[] = []) {
    this.tracks = tracks;
  }
  getTracks(): FakeTrack[] {
    return this.tracks;
  }
  getAudioTracks(): FakeTrack[] {
    return this.tracks;
  }
}

class FakeNode {
  readonly gain = { value: 1 };
  connect(): void {
    this.gain.value = 1;
  }
  disconnect(): void {
    this.gain.value = 0;
  }
}

class FakeContext {
  readonly destination = new FakeNode();
  readonly audioWorklet = {
    addModule: async (): Promise<void> => {
      if (unreachable) {
        throw new Error("the module could not be fetched");
      }
      if (registered === null) {
        await import(new URL("../src/lib/voice-gate-worklet.js", import.meta.url).href);
      }
    },
  };
  createGain(): FakeNode {
    return new FakeNode();
  }
  createMediaStreamSource(): FakeNode {
    return new FakeNode();
  }
  async resume(): Promise<void> {
    await Promise.resolve();
  }
  async close(): Promise<void> {
    await Promise.resolve();
  }
}

function channel(): [Port, Port] {
  const left: Port = { onmessage: null, postMessage: (data) => right.onmessage?.({ data }) };
  const right: Port = { onmessage: null, postMessage: (data) => left.onmessage?.({ data }) };
  return [left, right];
}

class FakeWorkletNode extends FakeNode {
  readonly port: Port;
  constructor() {
    super();
    const [page, audio] = channel();
    this.port = page;
    pendingPort = audio;
    if (registered === null) {
      throw new Error("no processor");
    }
    processor = new registered();
  }
}

let pendingPort: Port | null = null;

class FakeProcessor {
  readonly port: Port;
  constructor() {
    if (pendingPort === null) {
      throw new Error("no port");
    }
    this.port = pendingPort;
  }
}

Object.assign(globalThis, {
  AudioContext: FakeContext,
  AudioWorkletNode: FakeWorkletNode,
  AudioWorkletProcessor: FakeProcessor,
  MediaStream: FakeStream,
  sampleRate: RATE,
  registerProcessor: (_name: string, made: new () => Processor) => {
    registered = made;
  },
});
mock.method(performance, "now", () => clock);

const { OutgoingAudio } = await sharedModule<{ OutgoingAudio: typeof Outgoing }>("lib/outgoing");
const { activationOf } = await sharedModule<{ activationOf: (state: AppState) => VoiceActivation }>("lib/store");

function activation(audio: AudioPrefs, ui: VoiceTuning = TUNING): VoiceActivation {
  return activationOf({ audio, settings: { ui } } as unknown as AppState);
}

function noise(seed: number): () => number {
  let state = seed >>> 0;
  return () => {
    state = (Math.imul(state, 1_664_525) + 1_013_904_223) >>> 0;
    return (state / 2_147_483_648) - 1;
  };
}

function hum(seconds: number, level: number, seed = 7): Float32Array {
  const next = noise(seed);
  return Float32Array.from({ length: Math.round(seconds * RATE) }, () => next() * level * Math.sqrt(3));
}

function speak(seconds: number, level: number): Float32Array {
  const syllable = 0.22;
  return Float32Array.from({ length: Math.round(seconds * RATE) }, (_unused, index) => {
    const time = index / RATE;
    const envelope = 0.25 + 0.75 * Math.sin((Math.PI * (time % syllable)) / syllable);
    const tone = [1, 2, 3, 4, 5].reduce((sum, order) => sum + Math.sin(2 * Math.PI * 130 * order * time) / order, 0);
    return level * envelope * tone * 1.55;
  });
}

function click(peak: number): Float32Array {
  const next = noise(19);
  return Float32Array.from({ length: Math.round(0.03 * RATE) }, (_unused, index) => peak * Math.exp(-index / RATE / 0.005) * next());
}

function over(background: Float32Array, pieces: Array<[number, Float32Array]>): Float32Array {
  const mixed = background.slice();
  for (const [at, piece] of pieces) {
    const start = Math.round(at * RATE);
    piece.forEach((sample, index) => {
      mixed[start + index] += sample;
    });
  }
  return mixed;
}

type Mic = { outgoing: Outgoing; hear: (samples: Float32Array) => boolean[] };

const opened: Outgoing[] = [];

afterEach(() => opened.splice(0).forEach((outgoing) => outgoing.close()));

async function microphone(wanted: VoiceActivation): Promise<Mic> {
  clock = 1_000;
  const outgoing = new OutgoingAudio(new FakeStream([new FakeTrack()]) as unknown as MediaStream, {
    onTrack: () => undefined,
    onSending: () => undefined,
  });
  opened.push(outgoing);
  outgoing.setActivation(wanted.enabled, wanted.threshold, wanted.automatic, wanted.ceiling);
  await new Promise((done) => setImmediate(done));
  const audio = processor;
  assert.ok(audio !== null);
  return {
    outgoing,
    hear: (samples) => {
      const sent: boolean[] = [];
      const start = clock;
      for (let at = 0; at + BLOCK <= samples.length; at += BLOCK) {
        clock = start + ((at + BLOCK) / RATE) * 1_000;
        audio.process([[samples.subarray(at, at + BLOCK)]]);
        const window = Math.floor((clock - start) / WINDOW_MS);
        sent[window] = outgoing.track?.enabled === true;
      }
      return sent;
    },
  };
}

function share(sent: boolean[], from: number, to: number): number {
  const part = sent.slice(Math.round((from * 1_000) / WINDOW_MS), Math.round((to * 1_000) / WINDOW_MS));
  return part.filter(Boolean).length / part.length;
}

function prefs(patch: Partial<AudioPrefs> = {}): AudioPrefs {
  return { ...DEFAULT_AUDIO_PREFS, ...patch };
}

const ROOM = 0.0004;
const NORMAL = 0.09;
const QUIET = 0.012;

const TALK = over(hum(9, ROOM), [
  [1, speak(2, NORMAL)],
  [4, speak(0.6, QUIET)],
  [6, speak(1.5, QUIET)],
]);

test("a voice that drops after a normal sentence still goes out, with nobody having chosen a threshold", async () => {
  for (const chosen of [prefs(), prefs({ inputProfile: "isolation" })]) {
    const mic = await microphone(activation(chosen));
    const sent = mic.hear(TALK);
    assert.ok(share(sent, 1, 3) > 0.95, `normal sentence ${share(sent, 1, 3)}`);
    assert.ok(share(sent, 4, 4.6) > 0.8, `short quiet words ${share(sent, 4, 4.6)}`);
    assert.ok(share(sent, 6, 7.5) > 0.9, `quiet sentence ${share(sent, 6, 7.5)}`);
    assert.ok(share(sent, 4.12, 4.6) === 1, "no hole once the quiet words have started");
    assert.equal(share(sent, 0.2, 1), 0, "the room is silent before the first word");
    assert.equal(share(sent, 5.1, 6), 0, "the room is silent between two sentences");
    assert.equal(share(sent, 8, 9), 0, "the room is silent after the last word");
  }
});

test("a threshold set by hand keeps its exact value and its 180 ms hold", async () => {
  const mic = await microphone(activation(prefs(), { ptt_enabled: false, vad_threshold: 0.03 }));
  assert.equal(mic.outgoing.sensitivity, 0.03);
  const sent = mic.hear(TALK);
  assert.ok(share(sent, 1, 3) > 0.95);
  assert.equal(share(sent, 3.22, 9), 0, "a voice under the chosen threshold stays out");
  assert.equal(mic.outgoing.sensitivity, 0.03);
  const standard = await microphone(activation(prefs({ inputProfile: "custom" })));
  assert.equal(share(standard.hear(TALK), 4, 9), 0, "a manual profile left at 2 % is a choice too");
});

test("the automatic switch of the custom profile keeps its own rule, window by window", async () => {
  const mic = await microphone(activation(prefs({ inputProfile: "custom", autoSensitivity: true })));
  const typing = Array.from({ length: 12 }, (_unused, index): [number, Float32Array] => [7.6 + index * 0.11, click(0.09)]);
  const heard = over(TALK, typing);
  const sent = mic.hear(heard);
  const size = (RATE * WINDOW_MS) / 1_000;
  let gate = CLOSED_GATE;
  let floor: number | null = null;
  const wanted: boolean[] = [];
  for (let at = 0; at + size <= heard.length; at += size) {
    const level = Math.sqrt(heard.subarray(at, at + size).reduce((sum, sample) => sum + sample * sample, 0) / size);
    floor = trackFloor(floor, level);
    gate = stepGate(gate, level, autoThreshold(floor), (Math.ceil((at + size) / BLOCK) * BLOCK * 1_000) / RATE);
    wanted.push(gate.open);
  }
  assert.ok(wanted.filter(Boolean).length > 150 && wanted.filter((open) => !open).length > 100);
  assert.deepEqual(sent.slice(1), wanted.slice(0, sent.length - 1));
});

test("push-to-talk and the studio profile never use the detection", async () => {
  const held = inputMode(prefs(), { ptt_enabled: true, vad_threshold: STANDARD_VAD_THRESHOLD });
  assert.equal(held.gate, false);
  assert.equal(held.pushToTalk, true);
  const studio = inputMode(prefs({ inputProfile: "studio" }), TUNING);
  assert.equal(studio.gate, false);
  const mic = await microphone(activation(prefs()));
  mic.outgoing.setActivation(held.gate, held.threshold, held.auto, held.ceiling);
  assert.equal(mic.outgoing.track?.enabled, true);
  mic.outgoing.setTransmitting(false);
  assert.equal(mic.outgoing.track?.enabled, false);
});

test("keys, a fan and a quiet room do not open the microphone", async () => {
  const typing = Array.from({ length: 50 }, (_unused, index): [number, Float32Array] => [0.5 + index * 0.15, click(0.09)]);
  const keys = await microphone(activation(prefs()));
  assert.equal(share(keys.hear(over(hum(9, ROOM), typing)), 0.1, 9), 0, "typing below the loud level");
  const fan = await microphone(activation(prefs()));
  assert.equal(share(fan.hear(hum(9, 0.003)), 0.1, 9), 0, "a steady fan");
  const late = await microphone(activation(prefs()));
  late.hear(hum(2, ROOM));
  const started = late.hear(hum(12, 0.012));
  assert.equal(share(started, 7, 12), 0, "a louder fan switched on later is learnt within seven seconds");
});

test("a muted microphone does not forget the noise of the room", async () => {
  const mic = await microphone(activation(prefs()));
  assert.equal(share(mic.hear(hum(3, 0.012)), 0.1, 3), 0);
  mic.outgoing.setTransmitting(false);
  assert.equal(share(mic.hear(new Float32Array(10 * RATE)), 0, 10), 0);
  mic.outgoing.setTransmitting(true);
  assert.equal(share(mic.hear(hum(3, 0.012)), 0, 3), 0);
});

test("a noise that was already there when the microphone starts, comes back or changes is not sent", async () => {
  const silent = (seconds: number): Float32Array => new Float32Array(Math.round(seconds * RATE));
  const fan = hum(6, 0.012);
  const joining = await microphone(activation(prefs()));
  joining.hear(silent(0.2));
  assert.equal(share(joining.hear(fan), 0, 6), 0, "a fan already running at the start of the call");
  joining.hear(silent(2));
  assert.equal(share(joining.hear(fan), 0, 6), 0, "a microphone with its own mute button");
  const replaced = await microphone(activation(prefs()));
  replaced.hear(hum(2, ROOM));
  replaced.outgoing.rebind(new FakeStream([new FakeTrack()]) as unknown as MediaStream);
  assert.equal(share(replaced.hear(fan), 0, 6), 0, "another microphone, in a louder room");
  const talking = await microphone(activation(prefs()));
  talking.hear(silent(0.2));
  assert.ok(share(talking.hear(TALK), 4.12, 4.6) === 1, "quiet words still go out after a silent start");
});

test("a sentence said before a change of profile does not leave the microphone open after it", async () => {
  const custom = activation(prefs({ inputProfile: "custom" }));
  const isolation = activation(prefs({ inputProfile: "isolation" }));
  const mic = await microphone(custom);
  mic.hear(speak(1, NORMAL));
  assert.equal(mic.outgoing.track?.enabled, true);
  mic.outgoing.setActivation(isolation.enabled, isolation.threshold, isolation.automatic, isolation.ceiling);
  mic.hear(hum(2, ROOM));
  mic.outgoing.setActivation(custom.enabled, custom.threshold, custom.automatic, custom.ceiling);
  assert.equal(mic.outgoing.track?.enabled, false);
});

test("without a chosen threshold the detection is never stricter than the former fixed one", () => {
  const next = noise(3);
  let state = IDLE_DETECTOR;
  for (let step = 0; step < 20_000; step += 1) {
    const level = Math.abs(next()) ** 3 * 0.08;
    state = stepDetector(state, level, STANDARD_VAD_THRESHOLD, step * WINDOW_MS);
    assert.ok(level < STANDARD_VAD_THRESHOLD || state.open, `level ${level} at step ${step}`);
  }
});

test("the detection needs a lasting quiet sound, holds longer after speech and survives broken levels", () => {
  const quiet = 0.01;
  let state = stepDetector(IDLE_DETECTOR, ROOM, LOUD_LEVEL, 0);
  state = stepDetector(state, quiet, LOUD_LEVEL, 20);
  state = stepDetector(state, quiet, LOUD_LEVEL, 40);
  assert.equal(state.open, false);
  assert.equal(detectorSensitivity(state, LOUD_LEVEL), LOUD_LEVEL);
  state = stepDetector(state, quiet, LOUD_LEVEL, 60);
  assert.equal(state.open, true);
  assert.ok(detectorSensitivity(state, LOUD_LEVEL) < quiet, "the speaking ring follows the open microphone");
  assert.equal(stepDetector(state, ROOM, LOUD_LEVEL, 60 + SPEECH_HOLD_MS - 1).open, true);
  assert.equal(stepDetector(state, ROOM, LOUD_LEVEL, 60 + SPEECH_HOLD_MS).open, false);
  const knock = stepDetector(stepDetector(IDLE_DETECTOR, ROOM, LOUD_LEVEL, 0), 0.05, LOUD_LEVEL, 20);
  assert.equal(knock.open, true);
  assert.equal(stepDetector(knock, ROOM, LOUD_LEVEL, 20 + GATE_HOLD_MS - 1).open, true);
  assert.equal(stepDetector(knock, ROOM, LOUD_LEVEL, 20 + GATE_HOLD_MS).open, false);
  const broken = stepDetector(state, Number.NaN, LOUD_LEVEL, 80);
  assert.equal(broken.streak, 0);
  assert.equal(broken.floor, state.floor);
  assert.equal(stepDetector(IDLE_DETECTOR, Number.POSITIVE_INFINITY, LOUD_LEVEL, 0).open, false);
});

test("a long sentence does not raise the detection above the voice that says it", () => {
  let state = stepDetector(IDLE_DETECTOR, ROOM, AUTO_THRESHOLD_MAX, 0);
  for (let step = 1; step <= 500; step += 1) {
    const level = step % 40 < 3 ? 0.002 : 0.03;
    state = stepDetector(state, level, AUTO_THRESHOLD_MAX, step * WINDOW_MS);
    assert.ok(step < 3 || state.open, `closed after ${step * WINDOW_MS} ms`);
  }
  assert.ok((state.floor ?? 0) >= ROOM_FLOOR_MIN / 2);
});

test("the noise switch turns the automatic detection on only when nobody chose a profile", () => {
  const after = (stored: AudioPrefs, ui: VoiceTuning, mode: "off" | "standard"): ReturnType<typeof inputMode> => {
    const before = inputMode(stored, ui);
    const patch = noiseModePatch(before.profile, before.processing.noiseSuppression, mode);
    return inputMode(patchAudioPrefs(stored, keepDetection(patch, stored)), ui);
  };
  const untouched = after(prefs(), TUNING, "off");
  assert.deepEqual([untouched.profile, untouched.auto, untouched.gate], ["custom", true, true]);
  for (const [inputProfile, mode] of [["isolation", "off"], ["studio", "standard"], ["custom", "off"]] as const) {
    const kept = after(prefs({ inputProfile, autoSensitivity: false }), TUNING, mode);
    assert.deepEqual([kept.profile, kept.auto], ["custom", false], `automatic left off, then ${inputProfile}`);
    assert.equal(after(prefs({ inputProfile, autoSensitivity: true }), TUNING, mode).auto, true);
  }
  const byHand = after(prefs(), { ptt_enabled: false, vad_threshold: 0.05 }, "off");
  assert.deepEqual([byHand.auto, byHand.threshold], [false, 0.05]);
  const held = { ptt_enabled: true, vad_threshold: STANDARD_VAD_THRESHOLD };
  for (const stored of [prefs(), prefs({ inputProfile: "isolation" })]) {
    const pressed = after(stored, held, "off");
    assert.deepEqual([pressed.pushToTalk, pressed.gate, pressed.auto], [true, false, false]);
  }
  assert.deepEqual(keepDetection(noiseModePatch("isolation", true, "ai"), prefs()), { noiseEngine: "rnnoise" });
});

test("a gate that could not be loaded is told, lets everything out, and closes the silences once it is back", async () => {
  const wanted = activation(prefs());
  const told: boolean[] = [];
  const settle = (): Promise<void> => new Promise((done) => setImmediate(done));
  unreachable = true;
  clock = 1_000;
  const outgoing = new OutgoingAudio(new FakeStream([new FakeTrack()]) as unknown as MediaStream, {
    onTrack: () => undefined,
    onSending: () => undefined,
    onUngated: (ungated) => told.push(ungated),
  });
  opened.push(outgoing);
  outgoing.setActivation(wanted.enabled, wanted.threshold, wanted.automatic, wanted.ceiling);
  await settle();
  assert.deepEqual(told, [true]);
  assert.equal(outgoing.track?.enabled, true, "everything goes out without the gate");
  assert.equal(await outgoing.retryGate(), false);
  assert.deepEqual(told, [true], "a failed retry changes nothing");
  outgoing.setActivation(false, wanted.threshold);
  assert.deepEqual(told, [true, false], "push to talk and studio never needed the gate");
  outgoing.setActivation(wanted.enabled, wanted.threshold, wanted.automatic, wanted.ceiling);
  assert.deepEqual(told, [true, false, true]);
  unreachable = false;
  processor = null;
  assert.equal(await outgoing.retryGate(), true);
  assert.deepEqual(told, [true, false, true, false]);
  const audio = processor as Processor | null;
  assert.ok(audio !== null);
  for (let block = 0; block * BLOCK < RATE / 10; block += 1) {
    audio.process([[new Float32Array(BLOCK)]]);
  }
  assert.equal(outgoing.track?.enabled, false, "the silence is cut again");
  outgoing.rebind(new FakeStream([new FakeTrack()]) as unknown as MediaStream);
  assert.equal(outgoing.track?.enabled, false, "another microphone keeps the gate");
});

test("without a microphone nothing goes out and nothing is told", async () => {
  const told: boolean[] = [];
  unreachable = true;
  const outgoing = new OutgoingAudio(null, {
    onTrack: () => undefined,
    onSending: () => undefined,
    onUngated: (ungated) => told.push(ungated),
  });
  opened.push(outgoing);
  const wanted = activation(prefs());
  outgoing.setActivation(wanted.enabled, wanted.threshold, wanted.automatic, wanted.ceiling);
  await new Promise((done) => setImmediate(done));
  unreachable = false;
  assert.deepEqual(told, []);
});

test("a gate that loads but never measures anything is told too", async (context) => {
  context.mock.timers.enable({ apis: ["setInterval"] });
  const told: boolean[] = [];
  clock = 1_000;
  const outgoing = new OutgoingAudio(new FakeStream([new FakeTrack()]) as unknown as MediaStream, {
    onTrack: () => undefined,
    onSending: () => undefined,
    onUngated: (ungated) => told.push(ungated),
  });
  opened.push(outgoing);
  const wanted = activation(prefs());
  outgoing.setActivation(wanted.enabled, wanted.threshold, wanted.automatic, wanted.ceiling);
  await new Promise((done) => setImmediate(done));
  context.mock.timers.tick(2_000);
  assert.deepEqual(told, [], "a slow start is not a failure");
  context.mock.timers.tick(1_000);
  assert.deepEqual(told, [true]);
  processor = null;
  assert.equal(await outgoing.retryGate(), true);
  assert.deepEqual(told, [true, false]);
  assert.ok(processor !== null, "a second measure replaces the silent one");
  outgoing.close();
});
