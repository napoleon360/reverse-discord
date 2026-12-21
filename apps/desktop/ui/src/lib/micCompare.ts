import type { LocalEngine } from "./noiseSuppression";

export const COMPARE_SECONDS = 5;
export const COMPARE_RATE = 48_000;
const WINDOW = 480;
const QUIET_SHARE = 0.2;
const READY_TIMEOUT_MS = 5000;

export type CompareSample = { raw: Float32Array; filtered: Float32Array; floorDb: number | null; engine: LocalEngine };

export type ComparePlayback = { stop: () => void; done: Promise<void> };

function quietFloor(samples: Float32Array): number {
  const levels: number[] = [];
  for (let start = 0; start + WINDOW <= samples.length; start += WINDOW) {
    let energy = 0;
    for (let index = start; index < start + WINDOW; index += 1) {
      energy += samples[index] * samples[index];
    }
    levels.push(energy / WINDOW);
  }
  if (levels.length === 0) {
    return 0;
  }
  levels.sort((left, right) => left - right);
  const kept = levels.slice(0, Math.max(1, Math.floor(levels.length * QUIET_SHARE)));
  return kept.reduce((sum, value) => sum + value, 0) / kept.length;
}

export function floorReduction(raw: Float32Array, filtered: Float32Array): number | null {
  const before = quietFloor(raw);
  const after = quietFloor(filtered);
  if (before <= 1e-12) {
    return null;
  }
  const ratio = Math.max(after, 1e-12) / before;
  return Math.round(-10 * Math.log10(ratio) * 10) / 10;
}

export function describeReduction(floorDb: number | null): string {
  if (floorDb === null) {
    return "Aucun bruit de fond mesurable pendant l'enregistrement.";
  }
  const value = Math.abs(floorDb).toLocaleString("fr-FR", { maximumFractionDigits: 1 });
  return floorDb >= 0
    ? `Bruit de fond réduit de ${value} dB par le filtre.`
    : `Bruit de fond augmenté de ${value} dB : le filtre n'aide pas sur ce micro.`;
}

function recorderType(): string | undefined {
  const candidates = ["audio/webm;codecs=opus", "audio/webm", "audio/ogg;codecs=opus"];
  return candidates.find((type) => typeof MediaRecorder.isTypeSupported === "function" && MediaRecorder.isTypeSupported(type));
}

export async function recordRaw(stream: MediaStream, seconds = COMPARE_SECONDS): Promise<Float32Array> {
  const type = recorderType();
  const recorder = new MediaRecorder(stream, type === undefined ? undefined : { mimeType: type });
  const chunks: Blob[] = [];
  recorder.ondataavailable = (event) => {
    if (event.data.size > 0) {
      chunks.push(event.data);
    }
  };
  const stopped = new Promise<void>((resolve, reject) => {
    recorder.onstop = () => resolve();
    recorder.onerror = () => reject(new Error("recorder"));
  });
  recorder.start();
  const timer = setTimeout(() => recorder.stop(), seconds * 1000);
  try {
    await stopped;
  } finally {
    clearTimeout(timer);
  }
  const context = new OfflineAudioContext(1, 1, COMPARE_RATE);
  const decoded = await context.decodeAudioData(await new Blob(chunks, { type: recorder.mimeType }).arrayBuffer());
  return Float32Array.from(decoded.getChannelData(0));
}

async function rnnoiseModule(): Promise<WebAssembly.Module> {
  const response = await fetch(new URL("./audio/rcord-denoise.wasm", import.meta.url));
  if (!response.ok) {
    throw new Error(`module ${response.status}`);
  }
  return WebAssembly.compile(await response.arrayBuffer());
}

function waitReady(node: AudioWorkletNode): Promise<void> {
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => reject(new Error("timeout")), READY_TIMEOUT_MS);
    node.port.onmessage = (event: MessageEvent) => {
      const data = event.data as { type?: unknown } | null;
      if (data?.type === "ready") {
        clearTimeout(timer);
        resolve();
      } else if (data?.type === "fallback") {
        clearTimeout(timer);
        reject(new Error("fallback"));
      }
    };
  });
}

export async function filterOffline(raw: Float32Array, engine: LocalEngine): Promise<Float32Array> {
  const context = new OfflineAudioContext(1, raw.length, COMPARE_RATE);
  await context.audioWorklet.addModule(new URL("./noise-worklet.js?no-inline", import.meta.url));
  const buffer = context.createBuffer(1, raw.length, COMPARE_RATE);
  buffer.copyToChannel(Float32Array.from(raw), 0);
  const source = context.createBufferSource();
  source.buffer = buffer;
  const filter = new AudioWorkletNode(context, "rcord-denoise", {
    numberOfInputs: 1,
    numberOfOutputs: 1,
    outputChannelCount: [1],
    channelCount: 1,
    channelCountMode: "explicit",
  });
  if (engine === "rnnoise") {
    const ready = waitReady(filter);
    filter.port.postMessage({ type: "module", module: await rnnoiseModule() });
    await ready;
  }
  source.connect(filter);
  filter.connect(context.destination);
  source.start();
  const rendered = await context.startRendering();
  filter.port.onmessage = null;
  return Float32Array.from(rendered.getChannelData(0));
}

export async function compareSample(stream: MediaStream, engine: LocalEngine): Promise<CompareSample> {
  const raw = await recordRaw(stream);
  const filtered = await filterOffline(raw, engine);
  return { raw, filtered, floorDb: floorReduction(raw, filtered), engine };
}

type SinkContext = AudioContext & { setSinkId?: (id: string) => Promise<void> };

export function playSample(samples: Float32Array, outputDeviceId: string | null): ComparePlayback {
  const context = new AudioContext({ sampleRate: COMPARE_RATE }) as SinkContext;
  const buffer = context.createBuffer(1, samples.length, COMPARE_RATE);
  buffer.copyToChannel(Float32Array.from(samples), 0);
  const source = context.createBufferSource();
  source.buffer = buffer;
  source.connect(context.destination);
  let finished = false;
  let settle: () => void = () => undefined;
  const done = new Promise<void>((resolve) => {
    settle = resolve;
  });
  const finish = (): void => {
    if (finished) {
      return;
    }
    finished = true;
    void context.close().catch(() => undefined);
    settle();
  };
  source.onended = finish;
  const sink = outputDeviceId !== null && typeof context.setSinkId === "function" ? context.setSinkId(outputDeviceId) : Promise.resolve();
  void sink
    .catch(() => undefined)
    .then(() => {
      if (!finished) {
        source.start();
      }
    });
  return {
    stop: () => {
      if (!finished) {
        try {
          source.stop();
        } catch {
          finish();
          return;
        }
        finish();
      }
    },
    done,
  };
}
