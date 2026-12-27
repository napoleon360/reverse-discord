export type InputProfile = "isolation" | "studio" | "custom";

export type Processing = {
  echoCancellation: boolean;
  noiseSuppression: boolean;
  autoGainControl: boolean;
  advancedNoise: boolean;
  aiNoise: boolean;
};

export type NoiseEngine = "standard" | "advanced" | "rnnoise";

export type CameraEffect =
  | "none"
  | "blur"
  | "blur-strong"
  | "color"
  | "image"
  | "office"
  | "studio"
  | "gradient"
  | "library"
  | "lounge"
  | "dawn";

export type AudioPrefs = {
  inputProfile: InputProfile | null;
  inputVolume: number;
  outputVolume: number;
  autoSensitivity: boolean;
  noiseSuppression: boolean;
  noiseEngine: NoiseEngine;
  echoCancellation: boolean;
  autoGainControl: boolean;
  soundboardVolume: number;
  entranceSounds: boolean;
  cameraId: string | null;
  cameraEffect: CameraEffect;
  cameraColor: string;
  shareProfile: string | null;
  shareAudio: boolean;
};

export type AudioPrefsPatch = Partial<AudioPrefs>;

export type VoiceTuning = { ptt_enabled: boolean; vad_threshold: number };

export type InputMode = {
  profile: InputProfile;
  pushToTalk: boolean;
  gate: boolean;
  auto: boolean;
  threshold: number;
  ceiling?: number;
  processing: Processing;
};

export const AUDIO_PREFS_KEY = "rcord.audio";
export const AUDIO_VOLUME_MAX = 200;
export const SOUNDBOARD_VOLUME_MAX = 100;
export const STANDARD_VAD_THRESHOLD = 0.02;
export const INPUT_PROFILES: readonly InputProfile[] = ["isolation", "studio", "custom"];
export const NOISE_ENGINES: readonly NoiseEngine[] = ["standard", "advanced", "rnnoise"];
export const CAMERA_EFFECTS: readonly CameraEffect[] = [
  "none",
  "blur",
  "blur-strong",
  "color",
  "image",
  "office",
  "studio",
  "gradient",
  "library",
  "lounge",
  "dawn",
];
export const DEFAULT_CAMERA_COLOR = "#1e2a3a";

export const DEFAULT_AUDIO_PREFS: AudioPrefs = {
  inputProfile: null,
  inputVolume: 100,
  outputVolume: 100,
  autoSensitivity: false,
  noiseSuppression: true,
  noiseEngine: "standard",
  echoCancellation: true,
  autoGainControl: true,
  soundboardVolume: 100,
  entranceSounds: true,
  cameraId: null,
  cameraEffect: "none",
  cameraColor: DEFAULT_CAMERA_COLOR,
  shareProfile: null,
  shareAudio: true,
};

const RAW_PROCESSING: Processing = {
  echoCancellation: false,
  noiseSuppression: false,
  autoGainControl: false,
  advancedNoise: false,
  aiNoise: false,
};
const SHARE_PROFILE = /^(720|1080|1440)p(30|60)$/;
const HEX_COLOR = /^#[0-9a-f]{6}$/;
const DEVICE_ID_MAX = 512;

function percent(value: unknown, fallback: number, ceiling: number): number {
  if (typeof value !== "number" || !Number.isFinite(value)) {
    return fallback;
  }
  return Math.min(Math.max(Math.round(value), 0), ceiling);
}

function flag(value: unknown, fallback: boolean): boolean {
  return typeof value === "boolean" ? value : fallback;
}

function profile(value: unknown): InputProfile | null {
  return INPUT_PROFILES.find((entry) => entry === value) ?? null;
}

function deviceId(value: unknown): string | null {
  return typeof value === "string" && value !== "" && value.length <= DEVICE_ID_MAX ? value : null;
}

function shareProfile(value: unknown): string | null {
  return typeof value === "string" && SHARE_PROFILE.test(value) ? value : null;
}

function noiseEngine(value: unknown): NoiseEngine {
  return NOISE_ENGINES.find((entry) => entry === value) ?? "standard";
}

function cameraEffect(value: unknown): CameraEffect {
  return CAMERA_EFFECTS.find((entry) => entry === value) ?? "none";
}

function cameraColor(value: unknown): string {
  const lowered = typeof value === "string" ? value.toLowerCase() : "";
  return HEX_COLOR.test(lowered) ? lowered : DEFAULT_CAMERA_COLOR;
}

export function noiseProcessing(
  enabled: boolean,
  engine: NoiseEngine,
): Pick<Processing, "noiseSuppression" | "advancedNoise" | "aiNoise"> {
  return {
    noiseSuppression: enabled && engine === "standard",
    advancedNoise: enabled && engine === "advanced",
    aiNoise: enabled && engine === "rnnoise",
  };
}

export function normalizeAudioPrefs(value: unknown): AudioPrefs {
  if (typeof value !== "object" || value === null || Array.isArray(value)) {
    return DEFAULT_AUDIO_PREFS;
  }
  const raw = value as Record<string, unknown>;
  const base = DEFAULT_AUDIO_PREFS;
  return {
    inputProfile: profile(raw.inputProfile),
    inputVolume: percent(raw.inputVolume, base.inputVolume, AUDIO_VOLUME_MAX),
    outputVolume: percent(raw.outputVolume, base.outputVolume, AUDIO_VOLUME_MAX),
    autoSensitivity: flag(raw.autoSensitivity, base.autoSensitivity),
    noiseSuppression: flag(raw.noiseSuppression, base.noiseSuppression),
    noiseEngine: noiseEngine(raw.noiseEngine),
    echoCancellation: flag(raw.echoCancellation, base.echoCancellation),
    autoGainControl: flag(raw.autoGainControl, base.autoGainControl),
    soundboardVolume: percent(raw.soundboardVolume, base.soundboardVolume, SOUNDBOARD_VOLUME_MAX),
    entranceSounds: flag(raw.entranceSounds, base.entranceSounds),
    cameraId: deviceId(raw.cameraId),
    cameraEffect: cameraEffect(raw.cameraEffect),
    cameraColor: cameraColor(raw.cameraColor),
    shareProfile: shareProfile(raw.shareProfile),
    shareAudio: flag(raw.shareAudio, base.shareAudio),
  };
}

export function readAudioPrefs(stored: string | null): AudioPrefs {
  if (stored === null) {
    return DEFAULT_AUDIO_PREFS;
  }
  try {
    return normalizeAudioPrefs(JSON.parse(stored));
  } catch {
    return DEFAULT_AUDIO_PREFS;
  }
}

export function patchAudioPrefs(prefs: AudioPrefs, patch: AudioPrefsPatch): AudioPrefs {
  return normalizeAudioPrefs({ ...prefs, ...patch });
}

export function defaultProfile(tuning: VoiceTuning): InputProfile {
  return tuning.ptt_enabled || tuning.vad_threshold !== STANDARD_VAD_THRESHOLD ? "custom" : "isolation";
}

export function chosenProfile(prefs: AudioPrefs, tuning: VoiceTuning): InputProfile {
  return prefs.inputProfile ?? defaultProfile(tuning);
}

export function inputMode(prefs: AudioPrefs, tuning: VoiceTuning): InputMode {
  const chosen = chosenProfile(prefs, tuning);
  if (chosen === "studio") {
    return {
      profile: chosen,
      pushToTalk: false,
      gate: false,
      auto: false,
      threshold: STANDARD_VAD_THRESHOLD,
      processing: RAW_PROCESSING,
    };
  }
  if (chosen === "isolation") {
    return {
      profile: chosen,
      pushToTalk: false,
      gate: true,
      auto: true,
      threshold: STANDARD_VAD_THRESHOLD,
      ceiling: STANDARD_VAD_THRESHOLD,
      processing: { echoCancellation: true, autoGainControl: true, ...noiseProcessing(true, prefs.noiseEngine) },
    };
  }
  return {
    profile: chosen,
    pushToTalk: tuning.ptt_enabled,
    gate: !tuning.ptt_enabled,
    auto: prefs.autoSensitivity,
    threshold: tuning.vad_threshold,
    processing: {
      echoCancellation: prefs.echoCancellation,
      autoGainControl: prefs.autoGainControl,
      ...noiseProcessing(prefs.noiseSuppression, prefs.noiseEngine),
    },
  };
}

export function sameProcessing(left: Processing, right: Processing): boolean {
  return (
    left.echoCancellation === right.echoCancellation &&
    left.noiseSuppression === right.noiseSuppression &&
    left.autoGainControl === right.autoGainControl &&
    left.advancedNoise === right.advancedNoise &&
    left.aiNoise === right.aiNoise
  );
}

export function gainOf(volumePercent: number): number {
  return percent(volumePercent, 100, AUDIO_VOLUME_MAX) / 100;
}

export function formatElapsed(seconds: number): string {
  const total = Number.isFinite(seconds) ? Math.max(0, Math.floor(seconds)) : 0;
  const hours = Math.floor(total / 3600);
  const minutes = Math.floor((total % 3600) / 60);
  const pad = (value: number): string => String(value).padStart(2, "0");
  const tail = `${pad(minutes)}:${pad(total % 60)}`;
  return hours > 0 ? `${pad(hours)}:${tail}` : tail;
}

export function occupancyStart(
  participants: ReadonlyArray<{ channelId: string; since: number | null }>,
  channelId: string,
): number | null {
  let start: number | null = null;
  for (const entry of participants) {
    if (entry.channelId === channelId && entry.since !== null && (start === null || entry.since < start)) {
      start = entry.since;
    }
  }
  return start;
}
