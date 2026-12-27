import assert from "node:assert/strict";
import { test } from "node:test";
import {
  AUDIO_VOLUME_MAX,
  DEFAULT_AUDIO_PREFS,
  STANDARD_VAD_THRESHOLD,
  chosenProfile,
  defaultProfile,
  formatElapsed,
  gainOf,
  inputMode,
  normalizeAudioPrefs,
  occupancyStart,
  patchAudioPrefs,
  readAudioPrefs,
  sameProcessing,
} from "../src/lib/audioPrefs.ts";
import {
  AUTO_THRESHOLD_MAX,
  AUTO_THRESHOLD_MIN,
  autoThreshold,
  stepGate,
  CLOSED_GATE,
  trackFloor,
} from "../src/lib/voiceGate.ts";

const STANDARD = { ptt_enabled: false, vad_threshold: STANDARD_VAD_THRESHOLD };

test("stored audio preferences are bounded and unknown values fall back to the defaults", () => {
  assert.deepEqual(readAudioPrefs(null), DEFAULT_AUDIO_PREFS);
  assert.deepEqual(readAudioPrefs("{broken"), DEFAULT_AUDIO_PREFS);
  assert.deepEqual(readAudioPrefs("[1,2]"), DEFAULT_AUDIO_PREFS);
  const read = readAudioPrefs(
    JSON.stringify({
      inputProfile: "studio",
      inputVolume: 512,
      outputVolume: -4,
      autoSensitivity: true,
      noiseSuppression: "yes",
      soundboardVolume: 180,
      cameraId: "",
      shareProfile: "4320p120",
      shareAudio: false,
    }),
  );
  assert.equal(read.inputProfile, "studio");
  assert.equal(read.inputVolume, AUDIO_VOLUME_MAX);
  assert.equal(read.outputVolume, 0);
  assert.equal(read.autoSensitivity, true);
  assert.equal(read.noiseSuppression, true);
  assert.equal(read.soundboardVolume, 100);
  assert.equal(read.cameraId, null);
  assert.equal(read.shareProfile, null);
  assert.equal(read.shareAudio, false);
  assert.equal(normalizeAudioPrefs({ inputProfile: "radio" }).inputProfile, null);
  assert.equal(normalizeAudioPrefs({ shareProfile: "1440p60" }).shareProfile, "1440p60");
});

test("a patch keeps the other preferences", () => {
  const patched = patchAudioPrefs(DEFAULT_AUDIO_PREFS, { inputVolume: 150, shareAudio: false });
  assert.equal(patched.inputVolume, 150);
  assert.equal(patched.outputVolume, 100);
  assert.equal(patched.shareAudio, false);
  const again = patchAudioPrefs(patched, { outputVolume: 37.6, inputProfile: "custom" });
  assert.equal(again.inputVolume, 150);
  assert.equal(again.outputVolume, 38);
  assert.equal(again.inputProfile, "custom");
  assert.deepEqual(readAudioPrefs(JSON.stringify(again)), again);
  assert.equal(gainOf(150), 1.5);
  assert.equal(gainOf(900), 2);
  assert.equal(gainOf(Number.NaN), 1);
});

test("without a stored choice the profile keeps what the account already did", () => {
  assert.equal(defaultProfile(STANDARD), "isolation");
  assert.equal(defaultProfile({ ptt_enabled: true, vad_threshold: STANDARD_VAD_THRESHOLD }), "custom");
  assert.equal(defaultProfile({ ptt_enabled: false, vad_threshold: 0.05 }), "custom");
  assert.equal(chosenProfile(DEFAULT_AUDIO_PREFS, STANDARD), "isolation");
  assert.equal(chosenProfile({ ...DEFAULT_AUDIO_PREFS, inputProfile: "studio" }, STANDARD), "studio");
  const original = inputMode(DEFAULT_AUDIO_PREFS, STANDARD);
  assert.deepEqual(original, {
    profile: "isolation",
    pushToTalk: false,
    gate: true,
    auto: true,
    threshold: STANDARD_VAD_THRESHOLD,
    ceiling: STANDARD_VAD_THRESHOLD,
    processing: {
      echoCancellation: true,
      noiseSuppression: true,
      autoGainControl: true,
      advancedNoise: false,
      aiNoise: false,
    },
  });
  const held = inputMode(DEFAULT_AUDIO_PREFS, { ptt_enabled: true, vad_threshold: 0.02 });
  assert.equal(held.profile, "custom");
  assert.equal(held.pushToTalk, true);
  assert.equal(held.gate, false);
  assert.ok(sameProcessing(held.processing, original.processing));
});

test("each input profile sets the processing, the gate and push-to-talk", () => {
  const tuned = { ptt_enabled: true, vad_threshold: 0.07 };
  const studio = inputMode({ ...DEFAULT_AUDIO_PREFS, inputProfile: "studio" }, tuned);
  assert.equal(studio.pushToTalk, false);
  assert.equal(studio.gate, false);
  assert.deepEqual(studio.processing, {
    echoCancellation: false,
    noiseSuppression: false,
    autoGainControl: false,
    advancedNoise: false,
    aiNoise: false,
  });
  const isolation = inputMode({ ...DEFAULT_AUDIO_PREFS, inputProfile: "isolation" }, tuned);
  assert.equal(isolation.pushToTalk, false);
  assert.equal(isolation.gate, true);
  assert.equal(isolation.threshold, STANDARD_VAD_THRESHOLD);
  const custom = inputMode(
    {
      ...DEFAULT_AUDIO_PREFS,
      inputProfile: "custom",
      autoSensitivity: true,
      noiseSuppression: false,
      autoGainControl: false,
    },
    { ptt_enabled: false, vad_threshold: 0.07 },
  );
  assert.equal(custom.gate, true);
  assert.equal(custom.auto, true);
  assert.equal(custom.threshold, 0.07);
  assert.deepEqual(custom.processing, {
    echoCancellation: true,
    noiseSuppression: false,
    autoGainControl: false,
    advancedNoise: false,
    aiNoise: false,
  });
  assert.equal(sameProcessing(custom.processing, isolation.processing), false);
});

test("the occupancy timer reads MM:SS, then HH:MM:SS, from the earliest known start", () => {
  assert.equal(formatElapsed(0), "00:00");
  assert.equal(formatElapsed(-12), "00:00");
  assert.equal(formatElapsed(59.9), "00:59");
  assert.equal(formatElapsed(61), "01:01");
  assert.equal(formatElapsed(3599), "59:59");
  assert.equal(formatElapsed(3600), "01:00:00");
  assert.equal(formatElapsed(36_061), "10:01:01");
  assert.equal(formatElapsed(Number.NaN), "00:00");
  const states = [
    { channelId: "10", since: 5_000 },
    { channelId: "10", since: 3_000 },
    { channelId: "10", since: null },
    { channelId: "11", since: 1_000 },
  ];
  assert.equal(occupancyStart(states, "10"), 3_000);
  assert.equal(occupancyStart(states, "11"), 1_000);
  assert.equal(occupancyStart(states, "12"), null);
  assert.equal(occupancyStart([{ channelId: "10", since: null }], "10"), null);
});

test("the automatic sensitivity follows the noise floor and stays within its bounds", () => {
  assert.equal(autoThreshold(null), AUTO_THRESHOLD_MIN);
  assert.equal(trackFloor(null, 0.01), 0.01);
  assert.equal(trackFloor(0.01, Number.NaN), 0.01);
  let floor: number | null = null;
  for (let step = 0; step < 200; step += 1) {
    floor = trackFloor(floor, 0.002);
  }
  const quiet = autoThreshold(floor);
  assert.ok(quiet > 0.002 && quiet < 0.02, `quiet room threshold ${quiet}`);
  assert.equal(stepGate(CLOSED_GATE, 0.05, quiet, 0).open, true);
  assert.equal(stepGate(CLOSED_GATE, 0.002, quiet, 0).open, false);
  for (let step = 0; step < 50; step += 1) {
    floor = trackFloor(floor, 0.2);
  }
  assert.ok(autoThreshold(floor) < 0.2, "a sentence does not close the gate on itself");
  for (let step = 0; step < 20; step += 1) {
    floor = trackFloor(floor, 0.002);
  }
  assert.ok(Math.abs(autoThreshold(floor) - quiet) < 0.002, "the floor falls back within a pause");
  let noisy: number | null = null;
  for (let step = 0; step < 2_000; step += 1) {
    noisy = trackFloor(noisy, 0.4);
  }
  assert.equal(autoThreshold(noisy), AUTO_THRESHOLD_MAX);
  assert.equal(autoThreshold(0), AUTO_THRESHOLD_MIN);
});
