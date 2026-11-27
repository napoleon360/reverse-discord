import assert from "node:assert/strict";
import test from "node:test";
import {
  DEFAULT_AUDIO_PREFS,
  inputMode,
  normalizeAudioPrefs,
  patchAudioPrefs,
  sameProcessing,
} from "../src/lib/audioPrefs.ts";
import {
  MotionMask,
  coverRect,
  lumaOf,
  maskAlpha,
  portraitPrior,
  readBackdrop,
} from "../src/lib/cameraMask.ts";
import {
  bindIssue,
  canonicalCombo,
  comboFromKey,
  comboFromMouse,
  describeCombo,
  findConflicts,
  matchesKey,
  matchesMouse,
  nextBindId,
  normalizeCustomKeybinds,
} from "../src/lib/customKeybinds.ts";
import type { CustomKeybind } from "../src/lib/customKeybinds.ts";
import { LATENCY, SpectralDenoiser } from "../src/lib/noise-worklet.js";
import {
  effectiveNoiseMode,
  microphoneConstraints,
  noiseModeOf,
  noiseModePatch,
  workletSupported,
} from "../src/lib/noiseSuppression.ts";
import { gradeQuality, qualityColor } from "../src/lib/voiceQuality.ts";
import { codecName, formatKbps, ratesBetween, readCounters, transportName } from "../src/lib/voiceStats.ts";
import {
  inviteRefusal,
  liveInvites,
  previewAge,
  previewBox,
  previewFits,
  readVoiceInvite,
} from "../src/lib/voicePro.ts";

const STANDARD = { ptt_enabled: false, vad_threshold: 0.02 };

function key(text: string, code: string, modifiers: Partial<Record<"ctrlKey" | "altKey" | "shiftKey" | "metaKey", boolean>> = {}) {
  return { key: text, code, ctrlKey: false, altKey: false, shiftKey: false, metaKey: false, ...modifiers };
}

function bind(id: string, combo: string, extra: Partial<CustomKeybind> = {}): CustomKeybind {
  return { id, action: "toggle-mute", combo, enabled: true, global: false, ...extra };
}

test("custom combos are parsed, recorded from the keyboard and the side buttons, and described", () => {
  assert.equal(canonicalCombo("Shift+Ctrl+m"), "Ctrl+Shift+M");
  assert.equal(canonicalCombo("Ctrl++"), "Ctrl++");
  assert.equal(canonicalCombo("Ctrl+Ctrl+A"), null);
  assert.equal(canonicalCombo("Hyper+A"), null);
  assert.equal(canonicalCombo("Ctrl+Shift"), null);
  assert.equal(comboFromKey(key("m", "KeyM", { ctrlKey: true, shiftKey: true })), "Ctrl+Shift+M");
  assert.equal(comboFromKey(key("q", "KeyA", { altKey: true })), "Alt+Q", "letters follow the active layout");
  assert.equal(comboFromKey(key("F8", "F8")), "F8");
  assert.equal(comboFromKey(key("1", "Numpad1")), "1");
  assert.equal(comboFromKey(key("End", "Numpad1")), "Numpad1");
  assert.equal(comboFromKey(key("Control", "ControlLeft", { ctrlKey: true })), null);
  const mouse = (button: number, ctrlKey = false) => ({ button, ctrlKey, altKey: false, shiftKey: false, metaKey: false });
  assert.equal(comboFromMouse(mouse(3)), "Mouse4");
  assert.equal(comboFromMouse(mouse(4, true)), "Ctrl+Mouse5");
  assert.equal(comboFromMouse(mouse(0)), null);
  assert.equal(comboFromMouse(mouse(2)), null);
  assert.ok(matchesKey(key("M", "KeyM", { ctrlKey: true, shiftKey: true }), "Shift+Ctrl+M"));
  assert.equal(matchesKey(key("m", "KeyM", { ctrlKey: true }), "Ctrl+Shift+M"), false);
  assert.ok(matchesMouse(mouse(3), "Mouse4"));
  assert.equal(matchesMouse(mouse(3), "Ctrl+Mouse4"), false);
  assert.equal(describeCombo("Ctrl+Shift+M"), "Ctrl + Maj + M");
  assert.equal(describeCombo("Mouse5"), "Bouton latéral avant");
  assert.equal(describeCombo(null), "Aucun");
});

test("custom keybinds report invalid, reserved and unsafe combinations", () => {
  assert.equal(bindIssue(bind("a", "Ctrl+M")), null);
  assert.equal(bindIssue(bind("a", "F9")), null);
  assert.equal(bindIssue(bind("a", "Mouse4")), null);
  assert.equal(bindIssue(bind("a", "M")), "needs-modifier", "a bare letter would fire while typing");
  assert.equal(bindIssue(bind("a", "Ctrl+Shift")), "modifier-only");
  assert.equal(bindIssue(bind("a", "Escape")), "reserved");
  assert.equal(bindIssue(bind("a", "Ctrl+Shift+F12")), "reserved");
  assert.equal(bindIssue(bind("a", "Mouse5", { global: true })), "global-mouse");
  assert.equal(bindIssue(bind("a", "Alt+1", { action: "soundboard" })), "sound-missing");
  assert.equal(bindIssue(bind("a", "Alt+1", { action: "soundboard", sound: "airhorn" })), null);
  assert.equal(bindIssue(bind("a", "Alt+1", { action: "soundboard", sound: "123456789" })), null);
});

test("conflicts are found between enabled custom keybinds and with the fixed shortcuts", () => {
  const binds = [
    bind("a", "Ctrl+M"),
    bind("b", "Ctrl+m", { action: "toggle-camera" }),
    bind("c", "Ctrl+M", { enabled: false }),
    bind("d", "Ctrl+K"),
    bind("e", "F9"),
  ];
  const fixed = [
    { id: "local:palette", label: "Palette", combo: "Ctrl+K" },
    { id: "global:toggle-deafen", label: "Sourdine", combo: null },
  ];
  const conflicts = findConflicts(binds, fixed);
  assert.deepEqual(
    conflicts.map((entry) => [entry.id, entry.with]),
    [
      ["a", ["b"]],
      ["b", ["a"]],
      ["d", ["local:palette"]],
    ],
  );
  assert.deepEqual(findConflicts([bind("a", "F9")], fixed), []);
});

test("custom keybinds from the server are normalized and bounded", () => {
  const listed = normalizeCustomKeybinds({
    keybinds: [
      { id: "mute", action: "toggle-mute", combo: "Shift+Ctrl+m", global: true },
      { id: "mute", action: "toggle-deafen", combo: "F2" },
      { id: "bad id", action: "toggle-mute", combo: "F3" },
      { id: "rocket", action: "launch", combo: "F4" },
      { id: "side", action: "push-to-talk", combo: "Mouse4", global: true },
      { id: "horn", action: "soundboard", combo: "Alt+1", sound: "airhorn", enabled: false },
    ],
  });
  assert.deepEqual(listed, [
    { id: "mute", action: "toggle-mute", combo: "Ctrl+Shift+M", enabled: true, global: true },
    { id: "side", action: "push-to-talk", combo: "Mouse4", enabled: true, global: false },
    { id: "horn", action: "soundboard", combo: "Alt+1", enabled: false, global: false, sound: "airhorn" },
  ]);
  assert.deepEqual(normalizeCustomKeybinds(null), []);
  const many = Array.from({ length: 60 }, (_, index) => ({ id: `k${index}`, action: "toggle-mute", combo: "F8" }));
  assert.equal(normalizeCustomKeybinds(many).length, 50);
  assert.equal(nextBindId([bind("kb-2", "F1"), bind("kb-3", "F2")]), "kb-4");
  assert.equal(nextBindId([]), "kb-1");
});

test("network quality is graded green, yellow or red from ping, loss and jitter", () => {
  assert.equal(gradeQuality(40, 0, 5), "good");
  assert.equal(gradeQuality(null, null, null), "good");
  assert.equal(gradeQuality(151, 0, 0), "fair");
  assert.equal(gradeQuality(60, 2.5, 0), "fair");
  assert.equal(gradeQuality(60, 0, 31), "fair");
  assert.equal(gradeQuality(401, 0, 0), "poor");
  assert.equal(gradeQuality(60, 9, 0), "poor");
  assert.equal(gradeQuality(60, 0, 81), "poor");
  assert.equal(qualityColor("good"), "green");
  assert.equal(qualityColor(null), "green");
  assert.equal(qualityColor("fair"), "yellow");
  assert.equal(qualityColor("poor"), "red");
});

test("bitrates, codecs and the transport mode are read from getStats reports", () => {
  const first = readCounters(
    [
      [
        { type: "codec", id: "c1", mimeType: "audio/opus", clockRate: 48000, channels: 2 },
        { type: "codec", id: "c2", mimeType: "video/VP8", clockRate: 90000 },
        { type: "outbound-rtp", kind: "audio", bytesSent: 1_000, codecId: "c1" },
        { type: "outbound-rtp", kind: "video", bytesSent: 10_000, codecId: "c2" },
        { type: "inbound-rtp", kind: "audio", bytesReceived: 2_000, codecId: "c1" },
      ],
      [{ type: "inbound-rtp", kind: "video", bytesReceived: 50_000 }],
    ],
    1_000,
  );
  assert.equal(first.audioCodec, "Opus · 48 kHz, stéréo");
  assert.equal(first.videoCodec, "VP8 · 90 kHz");
  assert.equal(first.videoIn, 50_000);
  const second = readCounters(
    [
      [
        { type: "outbound-rtp", kind: "audio", bytesSent: 5_000 },
        { type: "outbound-rtp", kind: "video", bytesSent: 135_000 },
        { type: "inbound-rtp", kind: "audio", bytesReceived: 6_000 },
        { type: "inbound-rtp", kind: "video", bytesReceived: 40_000 },
      ],
    ],
    2_000,
  );
  assert.deepEqual(ratesBetween(first, second), {
    audioInKbps: 32,
    audioOutKbps: 32,
    videoInKbps: 0,
    videoOutKbps: 1000,
  });
  assert.equal(codecName("video/H264"), "H.264");
  assert.equal(codecName("nonsense"), null);
  assert.equal(transportName("sfu", "direct"), "SFU");
  assert.equal(transportName("p2p", "direct"), "P2P");
  assert.equal(transportName("sfu", "relay"), "Relais");
  assert.equal(transportName(null, "pending"), null);
  assert.equal(formatKbps(null), "—");
  assert.equal(formatKbps(31.6), "32 kbit/s");
  assert.equal(formatKbps(1500), "1,5 Mbit/s");
});

test("the noise suppression switch moves between off, standard and the local filter", () => {
  const custom = { ...DEFAULT_AUDIO_PREFS, inputProfile: "custom" as const };
  const advanced = inputMode(patchAudioPrefs(custom, { noiseEngine: "advanced" }), STANDARD);
  assert.equal(noiseModeOf(advanced.processing), "advanced");
  assert.equal(advanced.processing.noiseSuppression, false, "the browser filter stays off under the local one");
  const standard = inputMode(custom, STANDARD);
  assert.equal(noiseModeOf(standard.processing), "standard");
  assert.equal(sameProcessing(advanced.processing, standard.processing), false, "switching reopens the microphone");
  const off = inputMode({ ...custom, noiseSuppression: false, noiseEngine: "advanced" }, STANDARD);
  assert.equal(noiseModeOf(off.processing), "off");
  const isolation = inputMode({ ...DEFAULT_AUDIO_PREFS, noiseEngine: "advanced" }, STANDARD);
  assert.equal(isolation.profile, "isolation");
  assert.equal(noiseModeOf(isolation.processing), "advanced");
  const studio = inputMode({ ...DEFAULT_AUDIO_PREFS, inputProfile: "studio", noiseEngine: "advanced" }, STANDARD);
  assert.equal(noiseModeOf(studio.processing), "off");

  assert.deepEqual(noiseModePatch("custom", true, "advanced"), { noiseEngine: "advanced" });
  assert.deepEqual(noiseModePatch("isolation", true, "standard"), { noiseEngine: "standard" });
  assert.deepEqual(noiseModePatch("isolation", true, "off"), { inputProfile: "custom", noiseSuppression: false });
  assert.deepEqual(noiseModePatch("studio", false, "advanced"), {
    noiseEngine: "advanced",
    inputProfile: "custom",
    noiseSuppression: true,
  });
  assert.deepEqual(noiseModePatch("studio", false, "off"), {});

  assert.equal(workletSupported({}), false);
  assert.equal(workletSupported({ AudioWorkletNode: function () {}, AudioContext: function () {} }), true);
  assert.equal(effectiveNoiseMode("advanced", false), "standard", "falls back cleanly without AudioWorklet");
  assert.equal(effectiveNoiseMode("advanced", true), "advanced");
  assert.equal(effectiveNoiseMode("off", false), "off");
  assert.deepEqual(microphoneConstraints(advanced.processing, false), {
    echoCancellation: true,
    noiseSuppression: true,
    autoGainControl: true,
  });
  assert.equal(microphoneConstraints(advanced.processing, true).noiseSuppression, false);
  assert.equal(normalizeAudioPrefs({ noiseEngine: "rnnoise-cloud" }).noiseEngine, "standard");
  assert.equal(normalizeAudioPrefs({ cameraEffect: "blur", cameraColor: "#FF0000" }).cameraColor, "#ff0000");
  assert.equal(normalizeAudioPrefs({ cameraEffect: "sparkles", cameraColor: "red" }).cameraEffect, "none");
});

function run(signal: Float32Array, options: { enabled?: boolean } = {}): Float32Array {
  const denoiser = new SpectralDenoiser(48_000, options);
  const output = new Float32Array(signal.length);
  for (let index = 0; index < signal.length; index += 128) {
    denoiser.process(signal.subarray(index, index + 128), output.subarray(index, index + 128));
  }
  return output;
}

function rms(samples: Float32Array, start: number, end: number): number {
  let energy = 0;
  for (let index = start; index < end; index += 1) {
    energy += samples[index] * samples[index];
  }
  return Math.sqrt(energy / (end - start));
}

function decibels(ratio: number): number {
  return 20 * Math.log10(ratio);
}

function noise(length: number, amplitude: number): Float32Array {
  let seed = 11;
  return Float32Array.from({ length }, () => {
    seed = (seed * 1_103_515_245 + 12_345) % 2_147_483_648;
    return (seed / 2_147_483_648) * 2 * amplitude - amplitude;
  });
}

test("the local spectral filter removes steady hiss, keeps a voice and dampens key clicks", () => {
  const rate = 48_000;
  const length = rate * 2;
  const hiss = noise(length, 0.05);
  const cleaned = run(hiss);
  assert.ok(decibels(rms(cleaned, rate, length) / rms(hiss, rate - LATENCY, length - LATENCY)) < -12);

  const voice = (index: number): number => {
    let sum = 0;
    for (let harmonic = 1; harmonic <= 10; harmonic += 1) {
      sum += Math.sin((2 * Math.PI * 140 * harmonic * index) / rate) / harmonic;
    }
    return 0.12 * sum;
  };
  const speech = Float32Array.from(hiss, (value, index) => value * 0.4 + (index >= rate ? voice(index) : 0));
  const kept = run(speech);
  const pure = Float32Array.from({ length }, (_, index) => (index >= rate ? voice(index) : 0));
  const level = decibels(rms(kept, rate + LATENCY, length) / rms(pure, rate, length - LATENCY));
  assert.ok(Math.abs(level) < 1.5, `voice level moved by ${level.toFixed(2)} dB`);

  const clicks = Float32Array.from(hiss, (value) => value * 0.2);
  for (let start = rate / 2; start + 96 < length; start += 4_800) {
    for (let offset = 0; offset < 96; offset += 1) {
      clicks[start + offset] += (offset % 2 === 0 ? 1 : -1) * 0.8 * Math.exp(-offset / 20);
    }
  }
  const softened = run(clicks);
  let peakIn = 0;
  let peakOut = 0;
  for (let index = rate; index < length - LATENCY; index += 1) {
    peakIn = Math.max(peakIn, Math.abs(clicks[index]));
    peakOut = Math.max(peakOut, Math.abs(softened[index + LATENCY]));
  }
  assert.ok(decibels(peakOut / peakIn) < -6, "key clicks lose at least 6 dB");

  const bypass = run(speech, { enabled: false });
  let error = 0;
  for (let index = LATENCY; index < length; index += 1) {
    error = Math.max(error, Math.abs(bypass[index] - speech[index - LATENCY]));
  }
  assert.ok(error < 1e-5, "with the filter off the signal comes back untouched");
});

test("the webcam mask keeps the centre sharp and follows what moves", () => {
  const prior = portraitPrior(64, 36);
  assert.ok(prior[20 * 64 + 32] > 0.99, "the face area is kept");
  assert.ok(prior[0] < 0.01 && prior[63] < 0.01, "the top corners are background");
  const mask = new MotionMask(64, 36);
  const still = new Float32Array(64 * 36).fill(80);
  mask.update(still);
  const moved = Float32Array.from(still);
  moved[5 * 64 + 2] = 200;
  const lit = mask.update(moved)[5 * 64 + 2];
  assert.ok(lit > 0.3, "a moving pixel outside the centre stays visible");
  let faded = lit;
  for (let step = 0; step < 90; step += 1) {
    faded = mask.update(still)[5 * 64 + 2];
  }
  assert.ok(faded < lit / 4, "and fades back into the background once still");
  const luma = lumaOf([255, 0, 0, 255, 0, 0, 255, 255], new Float32Array(2));
  assert.ok(Math.abs(luma[0] - 76.245) < 0.01 && Math.abs(luma[1] - 29.07) < 0.01);
  const alpha = maskAlpha(Float32Array.from([0, 0.5, 1]), new Uint8ClampedArray(12));
  assert.deepEqual([alpha[3], alpha[7], alpha[11]], [0, 128, 255]);
  assert.equal(readBackdrop("data:image/png;base64,iVBORw0KGgo="), "data:image/png;base64,iVBORw0KGgo=");
  assert.equal(readBackdrop("data:text/html;base64,PGI+"), null);
  assert.equal(readBackdrop("https://example.com/fond.jpg"), null);
  assert.deepEqual(coverRect(100, 50, 100, 100), { x: -50, y: 0, width: 200, height: 100 });
});

test("stream previews stay small and voice invites are read, deduplicated and expired", () => {
  assert.deepEqual(previewBox(1920, 1080), { width: 320, height: 180 });
  assert.deepEqual(previewBox(1080, 1920), { width: 101, height: 180 });
  assert.deepEqual(previewBox(200, 100), { width: 200, height: 100 });
  assert.deepEqual(previewBox(0, 0), { width: 320, height: 180 });
  assert.ok(previewFits(25 * 1024));
  assert.equal(previewFits(25 * 1024 + 1), false);
  assert.equal(previewFits(0), false);
  assert.equal(previewAge(100, 102), "Aperçu à l'instant");
  assert.equal(previewAge(100, 112), "Aperçu d'il y a 12 s");
  const payload = {
    id: "9",
    from: { id: "1", username: "alice", display_name: "Alice" },
    guild_id: "5",
    guild_name: "QG",
    channel_id: "7",
    channel_name: "Salon",
    created_at: 100,
    expires_at: 220,
  };
  const invite = readVoiceInvite(payload);
  assert.equal(invite?.fromName, "Alice");
  assert.equal(readVoiceInvite({ ...payload, channel_id: 7 }), null);
  const later = { ...invite!, id: "10", expiresAt: 300 };
  const other = { ...invite!, id: "11", fromId: "2", expiresAt: 300 };
  assert.deepEqual(
    liveInvites([invite!, later, other], 150).map((entry) => entry.id),
    ["10", "11"],
  );
  assert.deepEqual(liveInvites([invite!], 230), []);
  assert.match(inviteRefusal(40084, 403), /bloqué/);
  assert.match(inviteRefusal(null, 429), /patientez/);
  assert.match(inviteRefusal(null, 400, "this member is already in your voice channel"), /déjà/);
});
