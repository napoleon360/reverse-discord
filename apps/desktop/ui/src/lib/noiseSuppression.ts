import type { AudioPrefs, AudioPrefsPatch, InputProfile, NoiseEngine, Processing } from "./audioPrefs";
import type { NoiseTracker } from "./noiseStatus";

export type NoiseMode = "off" | "standard" | "advanced" | "ai";

export type NoiseScope = { AudioWorkletNode?: unknown; AudioContext?: unknown; WebAssembly?: unknown };

export type DenoisedMicrophone = { stream: MediaStream; release: () => void };

export type LocalEngine = "advanced" | "rnnoise";

export const NOISE_MODES: readonly NoiseMode[] = ["off", "standard", "advanced", "ai"];

export const NOISE_LABELS: Readonly<Record<NoiseMode, string>> = {
  off: "Désactivé",
  standard: "Standard du navigateur",
  advanced: "Avancé (filtre léger)",
  ai: "IA locale (RNNoise)",
};

export const NOISE_HINTS: Readonly<Record<NoiseMode, string>> = {
  off: "Le micro part tel quel, sans filtre de bruit.",
  standard: "Le filtre intégré au navigateur, léger et toujours disponible.",
  advanced:
    "Filtre spectral exécuté sur cet appareil : souffle, ventilateur et frappes de clavier atténués, sans réseau ni charge sur le serveur.",
  ai: "Réseau de neurones RNNoise exécuté sur cet appareil : bruits de fond réguliers comme un ventilateur ou un souffle retirés, sans rien envoyer. Chargé seulement quand vous le choisissez.",
};

export const NOISE_FALLBACK =
  "Ce navigateur n'a pas d'AudioWorklet : le filtre avancé est remplacé par le filtre standard.";

export const AI_FALLBACK =
  "L'IA locale n'a pas pu démarrer sur cet appareil : le filtre avancé (spectral) la remplace pour cet appel.";

const DENOISE_PROCESSOR = "rcord-denoise";
const RNNOISE_RATE = 48_000;
const SPECTRAL_LATENCY_SAMPLES = 512;

export function noiseModeOf(processing: Pick<Processing, "noiseSuppression" | "advancedNoise" | "aiNoise">): NoiseMode {
  if (processing.aiNoise) {
    return "ai";
  }
  if (processing.advancedNoise) {
    return "advanced";
  }
  return processing.noiseSuppression ? "standard" : "off";
}

export function workletSupported(scope: NoiseScope = globalThis as NoiseScope): boolean {
  return typeof scope.AudioWorkletNode === "function" && typeof scope.AudioContext === "function";
}

export function wasmSupported(scope: NoiseScope = globalThis as NoiseScope): boolean {
  const wasm = scope.WebAssembly as { compile?: unknown } | undefined;
  return typeof wasm === "object" && wasm !== null && typeof wasm.compile === "function";
}

export function effectiveNoiseMode(requested: NoiseMode, supported: boolean): NoiseMode {
  return (requested === "advanced" || requested === "ai") && !supported ? "standard" : requested;
}

export function microphoneConstraints(
  processing: Processing,
  supported: boolean,
): { echoCancellation: boolean; noiseSuppression: boolean; autoGainControl: boolean } {
  const mode = effectiveNoiseMode(noiseModeOf(processing), supported);
  return {
    echoCancellation: processing.echoCancellation,
    noiseSuppression: mode === "standard",
    autoGainControl: processing.autoGainControl,
  };
}

export function noiseModePatch(profile: InputProfile, enabled: boolean, mode: NoiseMode): AudioPrefsPatch {
  const engine: NoiseEngine | null = mode === "off" ? null : mode === "ai" ? "rnnoise" : mode;
  const wanted = mode !== "off";
  const patch: AudioPrefsPatch = engine === null ? {} : { noiseEngine: engine };
  if (wanted === enabled) {
    return patch;
  }
  return profile === "custom"
    ? { ...patch, noiseSuppression: wanted }
    : { ...patch, inputProfile: "custom", noiseSuppression: wanted };
}

export function keepDetection(patch: AudioPrefsPatch, current: Pick<AudioPrefs, "inputProfile">): AudioPrefsPatch {
  return patch.inputProfile === "custom" && current.inputProfile === null ? { ...patch, autoSensitivity: true } : patch;
}

async function rnnoiseModule(): Promise<WebAssembly.Module> {
  const response = await fetch(new URL("./audio/rcord-denoise.wasm", import.meta.url));
  if (!response.ok) {
    throw new Error(`module ${response.status}`);
  }
  return WebAssembly.compile(await response.arrayBuffer());
}

function openContext(engine: LocalEngine): AudioContext {
  if (engine === "rnnoise") {
    try {
      return new AudioContext({ latencyHint: "interactive", sampleRate: RNNOISE_RATE });
    } catch {
      return new AudioContext({ latencyHint: "interactive" });
    }
  }
  return new AudioContext({ latencyHint: "interactive" });
}

export function startRnnoise(
  noiseTracker: NoiseTracker,
  filter: AudioWorkletNode,
  context: AudioContext,
  isLive: () => boolean,
): number {
  const id = noiseTracker.begin("rnnoise");
  const rate = context.sampleRate;
  filter.port.onmessage = (event: MessageEvent) => {
    const data = event.data as { type?: unknown; latency?: unknown; value?: unknown } | null;
    if (data === null || typeof data !== "object") {
      return;
    }
    if (data.type === "ready" && typeof data.latency === "number") {
      noiseTracker.ready(id, data.latency * 1000);
    } else if (data.type === "fallback") {
      noiseTracker.fallback(id, AI_FALLBACK, rate);
    } else if (data.type === "voice" && typeof data.value === "number") {
      noiseTracker.voice(id, data.value);
    }
  };
  if (rate !== RNNOISE_RATE || !wasmSupported()) {
    noiseTracker.fallback(id, AI_FALLBACK, rate);
    return id;
  }
  void rnnoiseModule()
    .then((module) => {
      if (isLive()) {
        filter.port.postMessage({ type: "module", module });
      }
    })
    .catch(() => noiseTracker.fallback(id, AI_FALLBACK, rate));
  return id;
}

export async function denoiseMicrophone(raw: MediaStream, engine: LocalEngine = "advanced"): Promise<DenoisedMicrophone | null> {
  const track = raw.getAudioTracks()[0];
  if (track === undefined || !workletSupported()) {
    return null;
  }
  let context: AudioContext;
  try {
    context = openContext(engine);
  } catch {
    return null;
  }
  try {
    const { noiseTracker } = await import("./noiseStatus");
    await context.audioWorklet.addModule(new URL("./noise-worklet.js?no-inline", import.meta.url));
    const source = context.createMediaStreamSource(raw);
    const filter = new AudioWorkletNode(context, DENOISE_PROCESSOR, {
      numberOfInputs: 1,
      numberOfOutputs: 1,
      outputChannelCount: [1],
      channelCount: 1,
      channelCountMode: "explicit",
      channelInterpretation: "speakers",
    });
    const destination = context.createMediaStreamDestination();
    source.connect(filter);
    filter.connect(destination);
    void context.resume().catch(() => undefined);
    const stream = destination.stream;
    const output = stream.getAudioTracks()[0];
    let released = false;
    let session = 0;
    if (engine === "rnnoise") {
      session = startRnnoise(noiseTracker, filter, context, () => !released);
    } else {
      session = noiseTracker.begin("spectral");
      noiseTracker.ready(session, (SPECTRAL_LATENCY_SAMPLES * 1000) / context.sampleRate);
    }
    const release = (): void => {
      if (released) {
        return;
      }
      released = true;
      filter.port.onmessage = null;
      noiseTracker.end(session);
      source.disconnect();
      filter.disconnect();
      for (const piece of raw.getTracks()) {
        piece.stop();
      }
      for (const piece of stream.getTracks()) {
        piece.stop();
      }
      void context.close().catch(() => undefined);
    };
    track.addEventListener(
      "ended",
      () => {
        release();
        output?.dispatchEvent(new Event("ended"));
      },
      { once: true },
    );
    return { stream, release };
  } catch {
    void context.close().catch(() => undefined);
    return null;
  }
}
