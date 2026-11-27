import type { AudioPrefsPatch, InputProfile, NoiseEngine, Processing } from "./audioPrefs";

export type NoiseMode = "off" | "standard" | "advanced";

export type NoiseScope = { AudioWorkletNode?: unknown; AudioContext?: unknown };

export type DenoisedMicrophone = { stream: MediaStream; release: () => void };

export const NOISE_MODES: readonly NoiseMode[] = ["off", "standard", "advanced"];

export const NOISE_LABELS: Readonly<Record<NoiseMode, string>> = {
  off: "Désactivée",
  standard: "Standard (navigateur)",
  advanced: "Avancée (locale)",
};

export const NOISE_HINTS: Readonly<Record<NoiseMode, string>> = {
  off: "Le micro part tel quel, sans filtre de bruit.",
  standard: "Le filtre intégré au navigateur, léger et toujours disponible.",
  advanced:
    "Filtre spectral exécuté sur cet appareil : souffle, ventilateur et frappes de clavier atténués, sans réseau ni charge sur le serveur.",
};

export const NOISE_FALLBACK =
  "Ce navigateur n'a pas d'AudioWorklet : le filtre avancé est remplacé par le filtre standard.";

const DENOISE_PROCESSOR = "rcord-denoise";

export function noiseModeOf(processing: Pick<Processing, "noiseSuppression" | "advancedNoise">): NoiseMode {
  if (processing.advancedNoise) {
    return "advanced";
  }
  return processing.noiseSuppression ? "standard" : "off";
}

export function workletSupported(scope: NoiseScope = globalThis as NoiseScope): boolean {
  return typeof scope.AudioWorkletNode === "function" && typeof scope.AudioContext === "function";
}

export function effectiveNoiseMode(requested: NoiseMode, supported: boolean): NoiseMode {
  return requested === "advanced" && !supported ? "standard" : requested;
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
  const engine: NoiseEngine | null = mode === "off" ? null : mode;
  const wanted = mode !== "off";
  const patch: AudioPrefsPatch = engine === null ? {} : { noiseEngine: engine };
  if (wanted === enabled) {
    return patch;
  }
  return profile === "custom"
    ? { ...patch, noiseSuppression: wanted }
    : { ...patch, inputProfile: "custom", noiseSuppression: wanted };
}

export async function denoiseMicrophone(raw: MediaStream): Promise<DenoisedMicrophone | null> {
  const track = raw.getAudioTracks()[0];
  if (track === undefined || !workletSupported()) {
    return null;
  }
  let context: AudioContext;
  try {
    context = new AudioContext({ latencyHint: "interactive" });
  } catch {
    return null;
  }
  try {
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
    const release = (): void => {
      if (released) {
        return;
      }
      released = true;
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
