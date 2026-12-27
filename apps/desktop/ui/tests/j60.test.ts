import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import test, { mock } from "node:test";
import { writable } from "svelte/store";
import { CAMERA_EFFECTS, normalizeAudioPrefs } from "../src/lib/audioPrefs.ts";
import { EFFECT_GROUPS, PRESET_EFFECTS, isPreset, paintPreset, seeded } from "../src/lib/cameraBackdrops.ts";
import type { Painter2D } from "../src/lib/cameraBackdrops.ts";
import { BudgetWatch, FRAME_BUDGET_MS, OVER_BUDGET_MS, describeLoad } from "../src/lib/cameraBudget.ts";
import { EFFECT_LABELS, MaskSmoother } from "../src/lib/cameraMask.ts";
import { voiceStatusIssue } from "../src/lib/channelTexts.ts";
import {
  DEVICE_KIND_LABELS,
  DEVICE_KIND_PATHS,
  classifyInput,
  classifyOutput,
  factorFor,
  readFormFactor,
} from "../src/lib/deviceKinds.ts";
import { describeReduction, floorReduction } from "../src/lib/micCompare.ts";
import {
  LATENCY,
  RNNOISE_FRAME,
  RNNOISE_LATENCY,
  RNNOISE_QUANTUM,
  RnnoiseChain,
  SpectralDenoiser,
  rnnoiseFrom,
} from "../src/lib/noise-worklet.js";
import { NoiseTracker } from "../src/lib/noiseStatus.ts";
import {
  AI_FALLBACK,
  NOISE_LABELS,
  NOISE_MODES,
  effectiveNoiseMode,
  microphoneConstraints,
  noiseModeOf,
  noiseModePatch,
  startRnnoise,
  wasmSupported,
} from "../src/lib/noiseSuppression.ts";
import { OS_DUCKING_DEFAULT, driveOsDucking, readOsDucking, setOsDucking, shouldDuck } from "../src/lib/osDucking.ts";
import { renderComponent } from "./support/render.ts";
import { THEMES, colorIn, rulesOf, styled } from "./support/themes.ts";
import { contrastOf } from "../src/lib/cosmeticIds.ts";

const RATE = 48_000;
const WASM = new URL("../src/lib/audio/rcord-denoise.wasm", import.meta.url);
const WASM_SUM = new URL("../src/lib/audio/rcord-denoise.wasm.sha256", import.meta.url);
const MODEL = new URL("../src/lib/camera/selfie_segmenter_landscape.tflite", import.meta.url);
const MODEL_SUM = new URL("../src/lib/camera/selfie_segmenter_landscape.tflite.sha256", import.meta.url);

function module(): WebAssembly.Module {
  return new WebAssembly.Module(readFileSync(WASM));
}

function chain(): RnnoiseChain {
  const made = rnnoiseFrom(module(), RATE);
  assert.ok(made.chain !== null, `rnnoise refused: ${made.reason}`);
  return made.chain;
}

function runRnnoise(signal: Float32Array): Float32Array {
  const filter = chain();
  const output = new Float32Array(signal.length);
  for (let index = 0; index < signal.length; index += RNNOISE_QUANTUM) {
    filter.process(signal.subarray(index, index + RNNOISE_QUANTUM), output.subarray(index, index + RNNOISE_QUANTUM));
  }
  assert.equal(filter.underruns, 0, "the ring never runs dry once primed");
  filter.release();
  return output;
}

function runSpectral(signal: Float32Array): Float32Array {
  const denoiser = new SpectralDenoiser(RATE, {});
  const output = new Float32Array(signal.length);
  for (let index = 0; index < signal.length; index += RNNOISE_QUANTUM) {
    denoiser.process(signal.subarray(index, index + RNNOISE_QUANTUM), output.subarray(index, index + RNNOISE_QUANTUM));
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

function voice(index: number): number {
  let sum = 0;
  for (let harmonic = 1; harmonic <= 10; harmonic += 1) {
    sum += Math.sin((2 * Math.PI * 140 * harmonic * index) / RATE) / harmonic;
  }
  return 0.12 * sum;
}

function gliding(length: number): Float32Array {
  let phase = 0;
  return Float32Array.from({ length }, (_, index) => {
    const pitch = 120 + 80 * Math.sin((2 * Math.PI * index) / (RATE * 0.7));
    phase += (2 * Math.PI * pitch) / RATE;
    let sum = 0;
    for (let harmonic = 1; harmonic <= 8; harmonic += 1) {
      sum += Math.sin(harmonic * phase) / harmonic;
    }
    const syllable = 0.55 + 0.45 * Math.sin((2 * Math.PI * index) / (RATE * 0.23));
    return 0.15 * syllable * sum;
  });
}

test("the committed RNNoise module matches its recorded fingerprint and exports the minimal API", () => {
  const bytes = readFileSync(WASM);
  const recorded = readFileSync(WASM_SUM, "utf8").trim().split(/\s+/)[0];
  assert.equal(createHash("sha256").update(bytes).digest("hex"), recorded);
  const names = WebAssembly.Module.exports(module()).map((entry) => entry.name);
  for (const name of [
    "rcord_denoise_create",
    "rcord_denoise_input",
    "rcord_denoise_output",
    "rcord_denoise_process",
    "rcord_denoise_free",
    "memory",
  ]) {
    assert.ok(names.includes(name), name);
  }
  assert.deepEqual(WebAssembly.Module.imports(module()), [], "the module needs no JavaScript glue");
  const model = readFileSync(MODEL);
  assert.equal(createHash("sha256").update(model).digest("hex"), readFileSync(MODEL_SUM, "utf8").trim().split(/\s+/)[0]);
});

test("128-sample quanta are regrouped into 480-sample frames with a fixed, measured delay", () => {
  const filter = chain();
  const quanta = 30;
  const output = new Float32Array(RNNOISE_QUANTUM);
  for (let round = 0; round < quanta; round += 1) {
    filter.process(new Float32Array(RNNOISE_QUANTUM).fill(0.01), output);
  }
  assert.equal(filter.frames, Math.floor((quanta * RNNOISE_QUANTUM) / RNNOISE_FRAME));
  assert.equal(filter.underruns, 0);
  filter.release();

  const length = RATE * 3;
  const signal = gliding(length);
  const cleaned = runRnnoise(signal);
  let best = 0;
  let bestScore = -Infinity;
  for (let lag = 0; lag <= 2000; lag += 1) {
    let score = 0;
    for (let index = RATE; index < length - 2000; index += 1) {
      score += signal[index] * cleaned[index + lag];
    }
    if (score > bestScore) {
      bestScore = score;
      best = lag;
    }
  }
  assert.ok(Math.abs(best - RNNOISE_LATENCY) <= 2, `measured delay ${best} samples`);
  assert.equal(RNNOISE_LATENCY, 928);
  assert.ok(((RNNOISE_LATENCY / RATE) * 1000).toFixed(2) === "19.33");
});

test("RNNoise removes the J39 hiss at least as well as the spectral filter and keeps the J39 voice", () => {
  const length = RATE * 2;
  const hiss = noise(length, 0.05);
  const spectral = runSpectral(hiss);
  const rnnoise = runRnnoise(hiss);
  const spectralDrop = decibels(rms(spectral, RATE, length) / rms(hiss, RATE - LATENCY, length - LATENCY));
  const rnnoiseDrop = decibels(rms(rnnoise, RATE, length) / rms(hiss, RATE - RNNOISE_LATENCY, length - RNNOISE_LATENCY));
  assert.ok(rnnoiseDrop <= spectralDrop, `rnnoise ${rnnoiseDrop.toFixed(2)} dB, spectral ${spectralDrop.toFixed(2)} dB`);
  assert.ok(rnnoiseDrop < -12);

  const speech = Float32Array.from(hiss, (value, index) => value * 0.4 + (index >= RATE ? voice(index) : 0));
  const kept = runRnnoise(speech);
  const pure = Float32Array.from({ length }, (_, index) => (index >= RATE ? voice(index) : 0));
  const level = decibels(rms(kept, RATE + RNNOISE_LATENCY, length) / rms(pure, RATE, length - RNNOISE_LATENCY));
  assert.ok(Math.abs(level) <= 1.5, `voice level moved by ${level.toFixed(2)} dB`);
});

test("broken input never poisons the RNNoise state and states are released", () => {
  const filter = chain();
  const output = new Float32Array(RNNOISE_QUANTUM);
  const broken = Float32Array.from({ length: RNNOISE_QUANTUM }, (_, index) => (index % 3 === 0 ? Number.NaN : index % 3 === 1 ? 9 : -Infinity));
  for (let round = 0; round < 12; round += 1) {
    filter.process(broken, output);
  }
  for (let round = 0; round < 12; round += 1) {
    filter.process(new Float32Array(RNNOISE_QUANTUM).fill(0.02), output);
  }
  assert.ok(output.every((value) => Number.isFinite(value) && Math.abs(value) <= 1));
  filter.release();
  filter.release();
  assert.equal(filter.handle, 0);
});

test("the AI mode falls back to the spectral filter when the module cannot run", () => {
  assert.deepEqual(rnnoiseFrom(module(), 44_100), { chain: null, reason: "rate" });
  const empty = new WebAssembly.Module(Uint8Array.from([0, 97, 115, 109, 1, 0, 0, 0]));
  assert.deepEqual(rnnoiseFrom(empty, RATE), { chain: null, reason: "instance" });
  assert.equal(effectiveNoiseMode("ai", false), "standard");
  assert.equal(effectiveNoiseMode("ai", true), "ai");
  assert.equal(wasmSupported({ WebAssembly: undefined }), false);
  assert.equal(wasmSupported({ WebAssembly: { compile: () => undefined } }), true);
  assert.match(AI_FALLBACK, /filtre avancé/);

  const tracker = new NoiseTracker();
  const call = tracker.begin("rnnoise");
  assert.equal(tracker.current().phase, "loading");
  tracker.fallback(call, AI_FALLBACK, RATE);
  assert.equal(tracker.current().engine, "spectral");
  assert.equal(tracker.current().phase, "fallback");
  assert.equal(tracker.current().notice, AI_FALLBACK);
  assert.equal(tracker.current().latencyMs, 10.7);
});

test("the noise status follows the newest live session and falls back to the call when a test ends", () => {
  const tracker = new NoiseTracker();
  const call = tracker.begin("rnnoise");
  tracker.ready(call, 19.333);
  const probe = tracker.begin("spectral");
  tracker.ready(probe, 10.666);
  assert.equal(tracker.current().engine, "spectral");
  tracker.end(probe);
  assert.equal(tracker.current().engine, "rnnoise");
  assert.equal(tracker.current().latencyMs, 19.3);
  tracker.voice(call, 0.81);
  assert.equal(tracker.current().voice, 0.81);
  tracker.voice(call, 5);
  assert.equal(tracker.current().voice, 1);
  tracker.end(call);
  assert.equal(tracker.current().phase, "idle");
  tracker.ready(call, 3);
  assert.equal(tracker.current().phase, "idle", "late messages from an ended session are ignored");
});

test("the four noise modes map onto stored preferences", () => {
  assert.deepEqual(NOISE_MODES, ["off", "standard", "advanced", "ai"]);
  assert.equal(NOISE_LABELS.ai, "IA locale (RNNoise)");
  assert.equal(NOISE_LABELS.standard, "Standard du navigateur");
  const ai = { echoCancellation: true, noiseSuppression: true, autoGainControl: true, advancedNoise: false, aiNoise: true };
  assert.equal(noiseModeOf(ai), "ai");
  assert.deepEqual(microphoneConstraints(ai, true), { echoCancellation: true, noiseSuppression: false, autoGainControl: true });
  assert.deepEqual(microphoneConstraints(ai, false), { echoCancellation: true, noiseSuppression: true, autoGainControl: true });
  assert.deepEqual(noiseModePatch("custom", true, "ai"), { noiseEngine: "rnnoise" });
  assert.deepEqual(noiseModePatch("isolation", false, "ai"), { noiseEngine: "rnnoise", inputProfile: "custom", noiseSuppression: true });
  assert.equal(normalizeAudioPrefs({ noiseEngine: "rnnoise" }).noiseEngine, "rnnoise");
});

test("devices are classified from their labels and the Windows form factor", () => {
  assert.equal(classifyInput("Micro-casque (HyperX Cloud II)"), "headset");
  assert.equal(classifyInput("Microphone (Yeti Stereo Microphone)"), "studio-mic");
  assert.equal(classifyInput("Microphone (USB Audio Device)"), "studio-mic");
  assert.equal(classifyInput("Réseau de microphones (Intel® Smart Sound)"), "builtin-mic");
  assert.equal(classifyInput("Microphone Array (Realtek(R) Audio)"), "builtin-mic");
  assert.equal(classifyInput("Line In (Generic)"), "generic-mic");
  assert.equal(classifyInput("Entrée 2", "headset"), "headset");
  assert.equal(classifyInput("Entrée 3", "microphone"), "studio-mic");
  assert.equal(classifyOutput("Casque (Arctis 7 Game)"), "headset");
  assert.equal(classifyOutput("Écouteurs (AirPods Pro)"), "headset");
  assert.equal(classifyOutput("Casque pour téléphone"), "headphones");
  assert.equal(classifyOutput("Haut-parleurs (Realtek(R) Audio)"), "speakers");
  assert.equal(classifyOutput("Speakers (High Definition Audio Device)"), "speakers");
  assert.equal(classifyOutput("DELL U2720Q (NVIDIA High Definition Audio)"), "speakers");
  assert.equal(classifyOutput("Sortie 4", "headphones"), "headphones");
  assert.equal(classifyOutput("Sortie 5"), "generic-output");
  assert.equal(readFormFactor("headset"), "headset");
  assert.equal(readFormFactor("<script>"), "unknown");
  assert.equal(readFormFactor(4), "unknown");
  const entries = [
    { name: "Haut-parleurs (Realtek(R) Audio)", flow: "render" as const, factor: "speakers" as const },
    { name: "Microphone (Realtek(R) Audio)", flow: "capture" as const, factor: "microphone" as const },
  ];
  assert.equal(factorFor("Haut-parleurs (Realtek(R) Audio)", "render", entries), "speakers");
  assert.equal(factorFor("Haut-parleurs (Realtek(R) Audio)", "capture", entries), "unknown");
  assert.equal(factorFor("", "render", entries), "unknown");
  for (const kind of Object.keys(DEVICE_KIND_LABELS) as Array<keyof typeof DEVICE_KIND_LABELS>) {
    assert.ok(DEVICE_KIND_PATHS[kind].length > 0, kind);
    assert.ok(DEVICE_KIND_PATHS[kind].every((path) => /^M[0-9 .,\-a-zA-Z]+$/.test(path)), kind);
  }
});

function painter(): Painter2D & { calls: string[] } {
  const calls: string[] = [];
  const gradient = { addColorStop: (offset: number, color: string) => calls.push(`stop ${offset.toFixed(2)} ${color}`) };
  return {
    calls,
    fillStyle: "",
    filter: "none",
    globalAlpha: 1,
    fillRect: (x, y, width, height) => calls.push(`rect ${x.toFixed(1)} ${y.toFixed(1)} ${width.toFixed(1)} ${height.toFixed(1)}`),
    beginPath: () => calls.push("path"),
    arc: () => calls.push("arc"),
    ellipse: () => calls.push("ellipse"),
    fill: () => calls.push("fill"),
    createLinearGradient: () => gradient as unknown as CanvasGradient,
    createRadialGradient: () => gradient as unknown as CanvasGradient,
    save: () => calls.push("save"),
    restore: () => calls.push("restore"),
  };
}

test("camera modes cover blur, colour, a personal image and six locally drawn presets", () => {
  assert.deepEqual(
    EFFECT_GROUPS.flatMap((group) => group.effects).sort(),
    [...CAMERA_EFFECTS].sort(),
    "every stored effect is offered once",
  );
  for (const effect of CAMERA_EFFECTS) {
    assert.ok(EFFECT_LABELS[effect].length > 0, effect);
    assert.equal(normalizeAudioPrefs({ cameraEffect: effect }).cameraEffect, effect);
  }
  assert.equal(PRESET_EFFECTS.length, 6);
  assert.ok(CAMERA_EFFECTS.includes("blur") && CAMERA_EFFECTS.includes("blur-strong"));
  for (const effect of PRESET_EFFECTS) {
    assert.ok(isPreset(effect));
    const first = painter();
    const second = painter();
    paintPreset(first, effect, 640, 360);
    paintPreset(second, effect, 640, 360);
    assert.ok(first.calls.length > 2, effect);
    assert.deepEqual(first.calls, second.calls, `${effect} is drawn the same way every time`);
    assert.ok(!first.calls.some((call) => call.includes("http")), "presets never load a remote image");
  }
  assert.equal(isPreset("image"), false);
  const random = seeded(7);
  const again = seeded(7);
  assert.equal(random(), again());
});

test("the segmentation budget hands over to the motion mask after three seconds over one frame", () => {
  assert.equal(OVER_BUDGET_MS, 3000);
  assert.equal(Math.round(1000 / FRAME_BUDGET_MS), 15);
  const watch = new BudgetWatch();
  assert.equal(describeLoad(watch.load()), "Charge : mesure en cours…");
  assert.equal(watch.record(20, 0), "ok");
  assert.equal(watch.record(FRAME_BUDGET_MS + 10, 100), "over");
  assert.equal(watch.record(FRAME_BUDGET_MS + 10, 100 + OVER_BUDGET_MS - 1), "over");
  assert.equal(watch.record(10, 100 + OVER_BUDGET_MS), "ok", "a fast frame resets the clock");
  assert.equal(watch.record(FRAME_BUDGET_MS + 5, 5000), "over");
  assert.equal(watch.record(FRAME_BUDGET_MS + 5, 5000 + OVER_BUDGET_MS), "fallback");
  assert.ok(watch.fallen);
  assert.equal(watch.record(1, 9000), "fallback");
  const load = watch.load();
  assert.ok(load !== null && load.percent > 0);
  assert.match(describeLoad({ averageMs: 12.5, percent: 19 }), /12,5 ms par image, 19 % du budget de 15 images par seconde/);
  watch.reset();
  assert.equal(watch.fallen, false);
  assert.equal(watch.stalled(0, FRAME_BUDGET_MS / 2), "ok");
  assert.equal(watch.record(Number.NaN, 0), "ok");
});

test("the segmentation mask is eased between frames and sharpened around the edge", () => {
  const smoother = new MaskSmoother();
  const first = smoother.update(Float32Array.from([0, 0.5, 1, 0.1]), 2, 2);
  assert.deepEqual(Array.from(first, (value) => Number(value.toFixed(3))), [0, 0.5, 1, 0]);
  const second = smoother.update(Float32Array.from([1, 0.5, 0, 0.1]), 2, 2);
  assert.ok(second[0] > 0.4 && second[0] < 0.7, `eased ${second[0]}`);
  assert.ok(second[2] > 0.3 && second[2] < 0.6, `eased ${second[2]}`);
  const resized = smoother.update(Float32Array.from([1, 1]), 2, 1);
  assert.deepEqual(Array.from(resized), [1, 1]);
});

test("the before and after comparison reports the background noise drop", () => {
  const raw = noise(RATE, 0.05);
  const quieter = Float32Array.from(raw, (value) => value / 10);
  assert.equal(floorReduction(raw, quieter), 20);
  assert.equal(floorReduction(new Float32Array(RATE), quieter), null);
  assert.equal(describeReduction(20), "Bruit de fond réduit de 20 dB par le filtre.");
  assert.match(describeReduction(-3.5), /augmenté de 3,5 dB/);
  assert.match(describeReduction(null), /Aucun bruit de fond mesurable/);
});

test("other applications are lowered only on desktop prefs and only for people in the same call", () => {
  assert.deepEqual(readOsDucking(null), OS_DUCKING_DEFAULT);
  assert.deepEqual(readOsDucking("{\"enabled\":true,\"whenSelf\":\"yes\",\"amount\":250}"), {
    enabled: true,
    whenSelf: false,
    amount: 100,
  });
  assert.deepEqual(readOsDucking("not json"), OS_DUCKING_DEFAULT);
  const prefs = { enabled: true, whenSelf: false, amount: 60 };
  const base = {
    connected: true,
    channelId: "10",
    self: "1",
    sending: false,
    deafened: false,
    speaking: {} as Record<string, boolean>,
    states: { "1": { channelId: "10" }, "2": { channelId: "10" }, "3": { channelId: "11" } },
  };
  assert.equal(shouldDuck(prefs, base), false);
  assert.equal(shouldDuck(prefs, { ...base, speaking: { "2": true } }), true);
  assert.equal(shouldDuck(prefs, { ...base, speaking: { "3": true } }), false, "another channel never lowers apps");
  assert.equal(shouldDuck(prefs, { ...base, speaking: { "1": true }, sending: true }), false);
  assert.equal(shouldDuck({ ...prefs, whenSelf: true }, { ...base, sending: true }), true);
  assert.equal(shouldDuck(prefs, { ...base, speaking: { "2": true }, deafened: true }), false);
  assert.equal(shouldDuck({ ...prefs, enabled: false }, { ...base, speaking: { "2": true } }), false);
  assert.equal(shouldDuck({ ...prefs, amount: 0 }, { ...base, speaking: { "2": true } }), false);
  assert.equal(shouldDuck(prefs, { ...base, connected: false, speaking: { "2": true } }), false);
});

test("lowering other applications is off by default and its section says that it is experimental", async () => {
  const shown = async (): Promise<string> => (await renderComponent("OsDuckingSettings", {})).replace(/<!--.*?-->/gs, "");
  const switchOf = (html: string, testid: string): string => new RegExp(`<button[^>]*data-testid="${testid}"[^>]*>`).exec(html)?.[0] ?? "";
  assert.deepEqual(OS_DUCKING_DEFAULT, { enabled: false, whenSelf: false, amount: 50 });
  const html = await shown();
  assert.match(switchOf(html, "attenuation-enabled"), /role="switch"/);
  assert.match(switchOf(html, "attenuation-enabled"), /aria-checked="false"/);
  assert.match(switchOf(html, "attenuation-self"), /aria-checked="false"[^>]*disabled/);
  const heading = /<section[^>]*aria-labelledby="([^"]+)"/.exec(html)?.[1] ?? "";
  const title = new RegExp(`<h3 id="${heading}"[^>]*>([\\s\\S]*?)</h3>`).exec(html)?.[1] ?? "";
  assert.equal(title.replace(/<[^>]*>/g, "").replace(/\s+/g, " ").trim(), "Atténuation des autres applications Expérimental");
  assert.doesNotMatch(title, /aria-hidden|hidden=/);
  const words = html.replace(/<[^>]*>/g, " ").replace(/\s+/g, " ");
  assert.match(words, /peut laisser un volume baissé/);
  assert.match(words, /le remettre dans le mélangeur de volume de Windows/);
  const slowest = /STALE_SLOW_TICK: Duration = Duration::from_secs\((\d+)\);/.exec(readFileSync(new URL("../../src-tauri/src/attenuation.rs", import.meta.url), "utf8"))?.[1];
  assert.equal(Number(slowest), 60);
  assert.match(words, /en une minute au plus/, "the page names the slowest pace of the program");
  assert.doesNotMatch(words, /sans risque|toujours|jamais/);
  setOsDucking({ enabled: true });
  try {
    assert.match(switchOf(await shown(), "attenuation-enabled"), /aria-checked="true"/, "the default is read from the setting, not written in the page");
  } finally {
    setOsDucking(OS_DUCKING_DEFAULT);
  }
});

test("when Windows refuses the file of the volumes, the section says that nothing is lowered, and stops saying it once it works again", async () => {
  const shown = (): Promise<string> => renderComponent("OsDuckingSettings", {});
  const input = writable({ connected: true, channelId: "5", self: "1", sending: false, deafened: false, speaking: { "2": true }, states: { "2": { channelId: "5" } } });
  let blocked = true;
  setOsDucking({ enabled: true });
  mock.timers.enable({ apis: ["setInterval"] });
  const stop = driveOsDucking(input, async (command) => (command === "set_attenuation" ? !blocked : undefined));
  try {
    await new Promise((resolve) => setImmediate(resolve));
    assert.match(await shown(), /role="status" data-testid="attenuation-blocked">\s*rcord ne baisse plus les autres applications/);
    blocked = false;
    mock.timers.tick(1_000);
    await new Promise((resolve) => setImmediate(resolve));
    assert.doesNotMatch(await shown(), /attenuation-blocked/);
  } finally {
    stop();
    mock.timers.reset();
    setOsDucking(OS_DUCKING_DEFAULT);
  }
});

test("the AI mode really hands over to the spectral filter when the module is refused, missing or fails in the worklet", async () => {
  type Port = { onmessage: ((event: MessageEvent) => void) | null; posted: unknown[]; postMessage: (message: unknown) => void };
  const makePort = (): Port => {
    const port: Port = { onmessage: null, posted: [], postMessage: (message) => port.posted.push(message) };
    return port;
  };
  const settleAll = async (tracker: NoiseTracker, port: Port): Promise<void> => {
    for (let waited = 0; tracker.current().phase === "loading" && port.posted.length === 0 && waited < 200; waited += 1) {
      await new Promise((resolve) => setTimeout(resolve, 10));
    }
  };
  const bytes = readFileSync(WASM);
  const realFetch = globalThis.fetch;
  const realCompile = WebAssembly.compile;
  const run = async (
    answer: () => Promise<Response>,
    rate = RATE,
  ): Promise<{ tracker: NoiseTracker; port: Port; id: number }> => {
    globalThis.fetch = (async () => answer()) as typeof fetch;
    const tracker = new NoiseTracker();
    const port = makePort();
    const id = startRnnoise(
      tracker,
      { port } as unknown as AudioWorkletNode,
      { sampleRate: rate } as unknown as AudioContext,
      () => true,
    );
    await settleAll(tracker, port);
    return { tracker, port, id };
  };
  try {
    const missing = await run(async () => new Response(null, { status: 404 }));
    assert.equal(missing.tracker.current().phase, "fallback");
    assert.equal(missing.tracker.current().engine, "spectral");
    assert.equal(missing.tracker.current().notice, AI_FALLBACK);
    assert.equal(missing.port.posted.length, 0);

    WebAssembly.compile = (async () => {
      throw new WebAssembly.CompileError("Refused to compile or instantiate WebAssembly module because 'wasm-unsafe-eval' is not an allowed source");
    }) as typeof WebAssembly.compile;
    const refused = await run(async () => new Response(bytes, { status: 200 }));
    assert.equal(refused.tracker.current().phase, "fallback");
    assert.equal(refused.tracker.current().notice, AI_FALLBACK);
    assert.equal(refused.port.posted.length, 0);
    WebAssembly.compile = realCompile;

    const odd = await run(async () => new Response(bytes, { status: 200 }), 44_100);
    assert.equal(odd.tracker.current().phase, "fallback");
    assert.equal(odd.tracker.current().latencyMs, 11.6);

    const loaded = await run(async () => new Response(bytes, { status: 200 }));
    assert.equal(loaded.tracker.current().phase, "loading");
    const sent = loaded.port.posted[0] as { type: string; module: WebAssembly.Module };
    assert.equal(sent.type, "module");
    assert.ok(sent.module instanceof WebAssembly.Module);
    loaded.port.onmessage?.({ data: { type: "ready", latency: RNNOISE_LATENCY / RATE } } as MessageEvent);
    assert.equal(loaded.tracker.current().phase, "active");
    assert.equal(loaded.tracker.current().latencyMs, 19.3);
    loaded.port.onmessage?.({ data: { type: "fallback", reason: "instance" } } as MessageEvent);
    assert.equal(loaded.tracker.current().phase, "fallback");
    assert.equal(loaded.tracker.current().engine, "spectral");
  } finally {
    globalThis.fetch = realFetch;
    WebAssembly.compile = realCompile;
  }
});

test("the voice status editor explains in French why hidden, control or direction characters are refused", () => {
  const hidden = "Le statut ne peut pas contenir de caractère de contrôle ni de marque de sens d'écriture";
  for (const status of ["Chill\u0000", "En\tgame", "Mu\u0085sique", "\u202Eemag nE", "Chill\u2067", "Chill\u200F", "Chill\u007F"]) {
    assert.equal(voiceStatusIssue(status), hidden, JSON.stringify(status));
  }
  for (const status of ["En\u2028game", "Chill\u2029musique"]) {
    assert.equal(voiceStatusIssue(status), "Le statut tient sur une seule ligne", JSON.stringify(status));
  }
  for (const status of ["\u200B", " \u2060\u200B ", "\u3164", "\uFE0F", "\u2800 \u2800", "\u2065", "\uFFF0\uFFFB", "\u{E0080}\u{E01F0}"]) {
    assert.equal(voiceStatusIssue(status), "Le statut doit contenir au moins un caractère visible", JSON.stringify(status));
  }
  for (const status of ["🎮 En game", "❤\uFE0F Chill", "👨\u200D👩\u200D👧 Famille", "\u200BChill", "\u2800\u28FF", "", "\uFEFF"]) {
    assert.equal(voiceStatusIssue(status), null, JSON.stringify(status));
  }
});

test("a slider that is switched off is announced by its own control, and its label and value stay readable in the six themes", async () => {
  const slider = async (disabled: boolean): Promise<string> => renderComponent("RcordSlider", { value: 50, min: 0, max: 100, label: "Niveau", disabled, format: (value: number) => `${value} %` });
  const control = (html: string): string => /<input[^>]*type="range"[^>]*>/.exec(html)?.[0] ?? "";
  const off = await slider(true);
  assert.match(control(off), /\sdisabled(?=[\s=>/])/);
  assert.match(control(off), /aria-label="Niveau"/);
  assert.match(control(off), /aria-valuetext="50 %"/);
  assert.doesNotMatch(control(await slider(false)), /\sdisabled(?=[\s=>/])/);
  assert.doesNotMatch(off, /aria-disabled/, "a box without a role has no state to announce, and axe would stop reading its text");
  const rules = rulesOf("RcordSlider");
  assert.deepEqual(rules.filter((rule) => rule.declarations.opacity !== undefined).map((rule) => rule.selector), [], "nothing fades the label nor the value");
  assert.match(control(off), /class="rcord-range[ "]/);
  assert.match(readFileSync(new URL("../src/theme.css", import.meta.url), "utf8"), /\n\.rcord-range:disabled \{\r?\n {2}opacity: var\(--rcord-state-disabled-opacity\);/, "the rail and the thumb show to the eye that it is off");
  for (const theme of THEMES) {
    for (const surface of ["var(--rcord-surface-main)", "var(--rcord-surface-raised)", "var(--rcord-surface-inset)"]) {
      for (const text of [styled(rules, ".slider.disabled .label").color, styled(rules, ".value").color]) {
        const seen = contrastOf(colorIn(theme, text), colorIn(theme, surface));
        assert.ok(seen >= 4.5, `${theme} ${text} on ${surface}: ${seen.toFixed(2)}`);
      }
    }
  }
});
