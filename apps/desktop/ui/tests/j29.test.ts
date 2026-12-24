import assert from "node:assert/strict";
import { test } from "node:test";
import { AGC_DEFAULTS, SILENCE_DB, agcStep, dbToGain, rmsDb } from "../src/lib/agc.ts";
import { DEFAULT_NORMALIZE, normalizedFor, readNormalizePrefs, toggleNormalized } from "../src/lib/normalizePrefs.ts";
import {
  DEFAULT_REPLAY_PREFS,
  REPLAY_TERMS,
  patchReplayPrefs,
  readReplayPrefs,
  replayWanted,
} from "../src/lib/replayPrefs.ts";
import {
  STAGE_MAX_STREAMS,
  evictedForWatch,
  gridColumns,
  mainKey,
  pipFeatures,
  stageSlots,
  toggledVolume,
} from "../src/lib/stageGrid.ts";
import { REPLAY_SAMPLE_RATE, ReplayBuffer, WAV_HEADER_BYTES, encodeWav, replayFileName } from "../src/lib/voiceReplay.ts";
import {
  USER_VOLUMES_MAX,
  changedVolumeUsers,
  readUserVolumes,
  sameVolumes,
  volumesAtReady,
} from "../src/lib/volumeSync.ts";

function tone(length: number, amplitude: number, frequency = 440, rate = 48_000): Float32Array {
  const samples = new Float32Array(length);
  for (let index = 0; index < length; index += 1) {
    samples[index] = amplitude * Math.sin((2 * Math.PI * frequency * index) / rate);
  }
  return samples;
}

function feedSeconds(buffer: ReplayBuffer, source: string, seconds: number, value: number, start = 0): number {
  const chunk = 2048;
  const total = Math.round(seconds * buffer.sampleRate);
  let frame = start;
  while (frame < start + total) {
    const length = Math.min(chunk, start + total - frame);
    buffer.write(source, buffer.epoch(source), frame, new Float32Array(length).fill(value));
    frame += length;
  }
  return frame;
}

test("the replay ring keeps exactly the last 30 seconds of each consenting voice", () => {
  const buffer = new ReplayBuffer(8_000, 30);
  assert.equal(buffer.capacity, 240_000);
  const end = feedSeconds(buffer, "1", 31, 0.25);
  feedSeconds(buffer, "2", 31, -0.25);
  assert.deepEqual(buffer.sources().sort(), ["1", "2"]);
  const mix = buffer.mix();
  assert.equal(mix.sampleRate, 8_000);
  assert.equal(mix.samples.length, buffer.capacity);
  assert.ok(Math.abs(mix.samples[0] ?? 1) < 1e-3);
  const alone = new ReplayBuffer(8_000, 30);
  feedSeconds(alone, "1", 2, 0.5);
  feedSeconds(alone, "1", 30, 0.1, 2 * 8_000);
  const kept = alone.mix();
  assert.equal(kept.samples.length, 240_000);
  assert.ok(kept.samples.every((value) => Math.abs(value - 0.1) < 1e-3), "the first two seconds rolled out");
  assert.equal(end, 31 * 8_000);
});

test("withdrawing consent purges a voice at once and drops its late chunks", () => {
  const buffer = new ReplayBuffer(8_000, 30);
  const consentEpoch = buffer.epoch("7");
  feedSeconds(buffer, "7", 3, 0.4);
  feedSeconds(buffer, "8", 3, 0.2);
  assert.ok(buffer.has("7"));
  const next = buffer.purge("7");
  assert.equal(next, consentEpoch + 1);
  assert.ok(!buffer.has("7"));
  assert.equal(buffer.write("7", consentEpoch, 3 * 8_000, new Float32Array(512).fill(0.9)), false);
  assert.ok(!buffer.has("7"));
  const mix = buffer.mix();
  assert.deepEqual(mix.sources, ["8"]);
  assert.ok(mix.samples.every((value) => Math.abs(value - 0.2) < 1e-3));
  assert.equal(buffer.write("7", next, 3 * 8_000, new Float32Array(512).fill(0.3)), true);
  assert.ok(buffer.has("7"));
  buffer.clear();
  assert.deepEqual(buffer.sources(), []);
  assert.equal(buffer.mix().samples.length, 0);
  assert.equal(buffer.write("8", 0, 0, new Float32Array(16)), false);
});

test("gaps in a voice are filled with silence and overlapping chunks are not doubled", () => {
  const buffer = new ReplayBuffer(1_000, 30);
  buffer.write("1", 0, 0, new Float32Array(100).fill(0.5));
  buffer.write("1", 0, 50, new Float32Array(100).fill(0.5));
  buffer.write("1", 0, 400, new Float32Array(100).fill(0.5));
  const mix = buffer.mix();
  assert.equal(mix.samples.length, 500);
  assert.ok(Math.abs((mix.samples[120] ?? 0) - 0.5) < 1e-3);
  assert.equal(mix.samples[200], 0);
  assert.equal(mix.samples[399], 0);
  assert.ok(Math.abs((mix.samples[450] ?? 0) - 0.5) < 1e-3);
  const loud = new ReplayBuffer(1_000, 30);
  loud.write("1", 0, 0, new Float32Array(10).fill(0.9));
  loud.write("2", 0, 0, new Float32Array(10).fill(0.9));
  assert.ok(loud.mix().samples.every((value) => value <= 1 && value > 0.99));
});

test("the replay encodes to a valid 16-bit mono PCM WAV file", () => {
  const samples = Float32Array.from([0, 0.5, -0.5, 1, -1, 2, -2]);
  const bytes = encodeWav(samples, REPLAY_SAMPLE_RATE);
  const view = new DataView(bytes.buffer);
  const text = (offset: number, length: number) => String.fromCharCode(...bytes.slice(offset, offset + length));
  assert.equal(bytes.length, WAV_HEADER_BYTES + samples.length * 2);
  assert.equal(text(0, 4), "RIFF");
  assert.equal(view.getUint32(4, true), bytes.length - 8);
  assert.equal(text(8, 4), "WAVE");
  assert.equal(text(12, 4), "fmt ");
  assert.equal(view.getUint32(16, true), 16);
  assert.equal(view.getUint16(20, true), 1);
  assert.equal(view.getUint16(22, true), 1);
  assert.equal(view.getUint32(24, true), 48_000);
  assert.equal(view.getUint32(28, true), 96_000);
  assert.equal(view.getUint16(32, true), 2);
  assert.equal(view.getUint16(34, true), 16);
  assert.equal(text(36, 4), "data");
  assert.equal(view.getUint32(40, true), samples.length * 2);
  const pcm = [...Array(samples.length).keys()].map((index) => view.getInt16(WAV_HEADER_BYTES + index * 2, true));
  assert.deepEqual(pcm, [0, 16384, -16384, 32767, -32768, 32767, -32768]);
  const thirty = new ReplayBuffer();
  feedSeconds(thirty, "1", 30, 0.1);
  const file = encodeWav(thirty.mix().samples, thirty.sampleRate);
  assert.equal(file.length, WAV_HEADER_BYTES + 30 * 48_000 * 2);
  assert.equal(replayFileName(new Date(2026, 10, 24, 9, 5, 7)), "replay-2026-11-24-090507.wav");
});

test("replay consent defaults to off and follows channel overrides", () => {
  assert.deepEqual(readReplayPrefs(null), DEFAULT_REPLAY_PREFS);
  assert.deepEqual(readReplayPrefs("pas du json"), DEFAULT_REPLAY_PREFS);
  assert.equal(replayWanted(DEFAULT_REPLAY_PREFS, "10"), false);
  assert.equal(replayWanted({ enabled: true, channels: {} }, null), false);
  const read = readReplayPrefs(JSON.stringify({ enabled: true, channels: { "10": false, "x": true, "11": "oui" }, terms: REPLAY_TERMS }));
  assert.deepEqual(read, { enabled: true, channels: { "10": false } });
  assert.equal(replayWanted(read, "10"), false);
  assert.equal(replayWanted(read, "12"), true);
  const opted = patchReplayPrefs(DEFAULT_REPLAY_PREFS, { channel: { id: "20", wanted: true } });
  assert.equal(replayWanted(opted, "20"), true);
  assert.equal(replayWanted(opted, "21"), false);
  assert.deepEqual(patchReplayPrefs(opted, { channel: { id: "20", wanted: null } }), DEFAULT_REPLAY_PREFS);
  assert.equal(patchReplayPrefs(opted, { enabled: true }).enabled, true);
});

test("per-user volumes are bounded, merged at READY and diffed for the live call", () => {
  assert.deepEqual(readUserVolumes(null), {});
  assert.deepEqual(readUserVolumes({ "1": 150, "2": 100, "3": 250, "4": -5, abc: 50, "5": "70", "6": 42.6 }), {
    "1": 150,
    "3": 200,
    "4": 0,
    "6": 43,
  });
  const crowd = Object.fromEntries([...Array(USER_VOLUMES_MAX + 10).keys()].map((index) => [String(index + 1), 50]));
  assert.equal(Object.keys(readUserVolumes(crowd)).length, USER_VOLUMES_MAX);
  assert.ok(sameVolumes({ "1": 50, "2": 0 }, { "2": 0, "1": 50 }));
  assert.ok(!sameVolumes({ "1": 50 }, { "1": 60 }));
  assert.ok(!sameVolumes({ "1": 50 }, {}));
  assert.deepEqual(changedVolumeUsers({ "1": 50, "2": 0 }, { "2": 0, "3": 130 }).sort(), ["1", "3"]);
  const fresh = { userId: "9", synced: false, owner: null };
  assert.deepEqual(volumesAtReady({ "1": 40 }, {}, fresh), { volumes: { "1": 40 }, upload: true });
  assert.deepEqual(volumesAtReady({ "1": 40 }, {}, { ...fresh, owner: "9" }), { volumes: { "1": 40 }, upload: true });
  assert.deepEqual(volumesAtReady({ "1": 40 }, { "2": 180 }, fresh), { volumes: { "2": 180 }, upload: false });
  assert.deepEqual(volumesAtReady({}, {}, fresh), { volumes: {}, upload: false });
  assert.deepEqual(volumesAtReady({ "1": 40 }, {}, { ...fresh, synced: true }), { volumes: {}, upload: false });
  assert.deepEqual(volumesAtReady({ "1": 40 }, {}, { ...fresh, owner: "8" }), { volumes: {}, upload: false });
});

test("the automatic gain control lifts quiet voices, tames loud ones and holds during silence", () => {
  const quiet = rmsDb(tone(1024, 0.01));
  const loud = rmsDb(tone(1024, 0.9));
  assert.ok(quiet < -40 && quiet > -45);
  assert.ok(loud > -5 && loud < -3);
  assert.equal(rmsDb(new Float32Array(1024)), SILENCE_DB);
  assert.equal(rmsDb([]), SILENCE_DB);
  let lifted = 0;
  for (let step = 0; step < 400; step += 1) {
    lifted = agcStep(lifted, quiet, 50);
  }
  assert.ok(Math.abs(lifted - AGC_DEFAULTS.maxBoostDb) < 0.01, `${lifted}`);
  let tamed = 0;
  for (let step = 0; step < 40; step += 1) {
    tamed = agcStep(tamed, loud, 50);
  }
  assert.ok(tamed < -10 && tamed >= AGC_DEFAULTS.maxCutDb, `${tamed}`);
  const attack = agcStep(0, loud, 50);
  const release = agcStep(0, quiet, 50);
  assert.ok(Math.abs(attack) > Math.abs(release) * 0.6, "cuts react faster than boosts");
  assert.equal(agcStep(6, SILENCE_DB, 50), 6);
  assert.equal(agcStep(6, -60, 50), 6);
  assert.equal(agcStep(6, Number.NaN, 50), 6);
  assert.equal(agcStep(6, -30, 0), 6);
  const target = agcStep(0, AGC_DEFAULTS.targetDb, 10_000);
  assert.ok(Math.abs(target) < 1e-6);
  assert.ok(Math.abs(dbToGain(-6) - 0.501) < 0.001);
  assert.equal(dbToGain(0), 1);
});

test("normalisation can be set for everyone or toggled per participant", () => {
  assert.deepEqual(readNormalizePrefs(null), DEFAULT_NORMALIZE);
  const read = readNormalizePrefs(JSON.stringify({ all: false, users: ["1", "1", "x", 3, "2"] }));
  assert.deepEqual(read, { all: false, users: ["1", "2"] });
  assert.ok(normalizedFor(read, "1"));
  assert.ok(!normalizedFor(read, "3"));
  assert.ok(normalizedFor({ ...read, all: true }, "3"));
  assert.deepEqual(toggleNormalized(read, "1").users, ["2"]);
  assert.deepEqual(toggleNormalized(read, "3").users, ["1", "2", "3"]);
});

test("the stage shows up to four streams in a shared grid or one pinned in focus", () => {
  assert.equal(STAGE_MAX_STREAMS, 4);
  assert.equal(evictedForWatch(["a", "b", "c"], "a", "d"), null);
  assert.equal(evictedForWatch(["a", "b", "c", "d"], "a", "e"), "b");
  assert.equal(evictedForWatch(["a", "b", "c", "d"], "b", "e"), "a");
  assert.equal(evictedForWatch(["a", "b", "c", "d"], null, "c"), null);
  assert.equal(gridColumns(1), 1);
  assert.equal(gridColumns(2), 2);
  assert.equal(gridColumns(4), 2);
  assert.equal(mainKey(["a", "b"], "b"), "b");
  assert.equal(mainKey(["a", "b"], "z"), "a");
  assert.equal(mainKey([], null), null);
  assert.deepEqual(stageSlots(["a"], null, "grid"), [{ key: "a", main: true }]);
  assert.deepEqual(stageSlots(["a", "b", "c"], "b", "grid"), [
    { key: "a", main: false },
    { key: "b", main: false },
    { key: "c", main: false },
  ]);
  assert.deepEqual(stageSlots(["a", "b", "c"], "c", "focus"), [
    { key: "c", main: true },
    { key: "a", main: false },
    { key: "b", main: false },
  ]);
  assert.equal(
    pipFeatures({ availLeft: 0, availTop: 0, availWidth: 1920, availHeight: 1040 }),
    "popup=yes,width=480,height=270,left=1416,top=746",
  );
  assert.equal(
    pipFeatures({ availLeft: -1280, availTop: 0, availWidth: 300, availHeight: 200 }),
    "popup=yes,width=480,height=270,left=-1280,top=0",
  );
  assert.deepEqual(toggledVolume(80, undefined), { next: 0, remember: 80 });
  assert.deepEqual(toggledVolume(0, 80), { next: 80, remember: undefined });
  assert.deepEqual(toggledVolume(0, undefined), { next: 100, remember: undefined });
});
