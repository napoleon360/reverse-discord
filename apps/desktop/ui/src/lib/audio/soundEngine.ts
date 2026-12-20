import type { SoundId } from "./soundManifest";

export type SoundFormat = "webm" | "m4a";

export type EngineParam = {
  value: number;
  setValueAtTime: (value: number, time: number) => unknown;
  linearRampToValueAtTime: (value: number, time: number) => unknown;
  cancelScheduledValues: (time: number) => unknown;
};

export type EngineNode = { connect: (target: never) => unknown; disconnect: () => void };

export type EngineGain = EngineNode & { gain: EngineParam };

export type EngineFilter = EngineNode & { type: BiquadFilterType; frequency: EngineParam };

export type EngineBuffer = {
  duration: number;
  sampleRate?: number;
  numberOfChannels?: number;
  getChannelData?: (channel: number) => Float32Array;
};

export type SoundOverride = { packId: string; bytes: ArrayBuffer; shape: (buffer: EngineBuffer) => void };

export type PreviewId = SoundId | "pack.preview";

export type EngineSource = EngineNode & {
  buffer: EngineBuffer | null;
  start: (when: number) => void;
  stop: (when: number) => void;
  onended: (() => void) | null;
};

export type EngineContext = {
  state: string;
  currentTime: number;
  destination: unknown;
  resume: () => Promise<void>;
  createGain: () => EngineGain;
  createBiquadFilter: () => EngineFilter;
  createBufferSource: () => EngineSource;
  decodeAudioData: (data: ArrayBuffer) => Promise<EngineBuffer>;
};

export type EngineEnv = {
  createContext: () => EngineContext | null;
  fetchBytes: (url: string) => Promise<ArrayBuffer | null>;
  canPlayWebm: () => boolean;
  now: () => number;
  setTimer: (run: () => void, delay: number) => unknown;
  clearTimer: (timer: unknown) => void;
  listen: (run: () => void) => () => void;
};

type Voice = { id: PreviewId; source: EngineSource; gain: EngineGain; started: number };

type Loop = { timer: unknown; gain: () => number; voice: Voice | null };

export const SOUND_PATH = "/assets/sounds/";
export const SOUND_ASSET_VERSION = "455cf737";
export const CACHE_LIMIT = 48;
export const RAW_LIMIT = 64;
export const MAX_VOICES = 8;
export const MAX_PER_SOUND = 2;
export const LATE_MS = 500;
export const RETRY_MS = 30_000;
export const LOOP_GAP_S = 0.7;
export const LOOP_MIN_S = 1.6;
export const LOOP_FIRST_MS = 3_000;
export const FADE_S = 0.04;
export const CALM_CUTOFF = 4_500;
export const OPEN_CUTOFF = 20_000;
export const DEFAULT_GAP_MS = 60;

const GAPS: Readonly<Partial<Record<SoundId, number>>> = {
  "chat.message": 1_500,
  "chat.mention": 1_500,
  "chat.vip": 1_500,
  "chat.reminder": 1_500,
  "chat.super_reaction": 1_000,
  "ui.activity_invite": 1_500,
  "ui.error": 250,
  "connect4.hover": 45,
  "game.countdown_tick": 400,
  "game.timer_low": 900,
  "game.lobby_join": 400,
  "sketch.warm": 1_200,
  "sketch.react": 120,
  "gartic.react": 120,
};

function browserEnv(): EngineEnv {
  return {
    createContext: () => {
      if (typeof AudioContext === "undefined") {
        return null;
      }
      try {
        return new AudioContext() as unknown as EngineContext;
      } catch {
        return null;
      }
    },
    fetchBytes: async (url) => {
      try {
        const response = await fetch(url, { credentials: "same-origin" });
        return response.ok ? await response.arrayBuffer() : null;
      } catch {
        return null;
      }
    },
    canPlayWebm: () => {
      if (typeof document === "undefined") {
        return true;
      }
      return document.createElement("audio").canPlayType('audio/webm; codecs="opus"') !== "";
    },
    now: () => Date.now(),
    setTimer: (run, delay) => setTimeout(run, delay),
    clearTimer: (timer) => clearTimeout(timer as ReturnType<typeof setTimeout>),
    listen: (run) => {
      if (typeof window === "undefined") {
        return () => undefined;
      }
      const options = { capture: true, passive: true };
      window.addEventListener("pointerdown", run, options);
      window.addEventListener("keydown", run, options);
      return () => {
        window.removeEventListener("pointerdown", run, options);
        window.removeEventListener("keydown", run, options);
      };
    },
  };
}

let env: EngineEnv = browserEnv();
let context: EngineContext | null = null;
let bus: EngineGain | null = null;
let tone: EngineFilter | null = null;
let format: SoundFormat | null = null;
let calm = false;
let stopListening: (() => void) | null = null;
const decoded = new Map<SoundId, EngineBuffer>();
const raw = new Map<SoundId, ArrayBuffer>();
const fetching = new Map<SoundId, Promise<ArrayBuffer | null>>();
const decoding = new Map<SoundId, Promise<EngineBuffer | null>>();
const failedAt = new Map<SoundId, number>();
const lastPlayed = new Map<SoundId, number>();
const voices: Voice[] = [];
const loops = new Map<SoundId, Loop>();
let overrides = new Map<SoundId, SoundOverride>();
let packLayer = new Map<SoundId, SoundOverride>();
let pluginLayer = new Map<SoundId, SoundOverride>();
const packFailed = new Set<SoundId>();
const generations = new Map<SoundId, number>();

export function configureSoundEngine(next: Partial<EngineEnv>): void {
  for (const voice of voices.splice(0)) {
    voice.source.onended = null;
  }
  for (const loop of loops.values()) {
    env.clearTimer(loop.timer);
  }
  loops.clear();
  stopListening?.();
  stopListening = null;
  env = { ...browserEnv(), ...next };
  context = null;
  bus = null;
  tone = null;
  format = null;
  calm = false;
  decoded.clear();
  raw.clear();
  fetching.clear();
  decoding.clear();
  failedAt.clear();
  lastPlayed.clear();
  overrides = new Map();
  packLayer = new Map();
  pluginLayer = new Map();
  packFailed.clear();
  generations.clear();
}

function silence(id: PreviewId): void {
  const audio = running();
  for (const voice of voices.filter((entry) => entry.id === id)) {
    if (audio !== null) {
      fade(audio, voice);
      detach(voice);
    } else {
      release(voice);
    }
  }
}

export function setSoundOverrides(next: ReadonlyMap<SoundId, SoundOverride>): void {
  if (next.size === 0) {
    silence("pack.preview");
  }
  packLayer = new Map(next);
  applyLayers();
}

export function setPluginSoundOverrides(next: ReadonlyMap<SoundId, SoundOverride>): void {
  pluginLayer = new Map(next);
  applyLayers();
}

function applyLayers(): void {
  const next = new Map<SoundId, SoundOverride>([...packLayer, ...pluginLayer]);
  const ids = new Set<SoundId>([...overrides.keys(), ...next.keys()]);
  for (const id of ids) {
    const before = overrides.get(id);
    const after = next.get(id);
    if (before?.packId === after?.packId && before?.bytes === after?.bytes && before?.shape === after?.shape) {
      continue;
    }
    generations.set(id, (generations.get(id) ?? 0) + 1);
    decoded.delete(id);
    raw.delete(id);
    fetching.delete(id);
    decoding.delete(id);
    failedAt.delete(id);
    packFailed.delete(id);
    silence(id);
  }
  overrides = new Map(next);
}

export function soundSource(id: SoundId): "pack" | "native" {
  return overrides.has(id) && !packFailed.has(id) ? "pack" : "native";
}

export function soundFormat(): SoundFormat {
  if (format === null) {
    format = env.canPlayWebm() ? "webm" : "m4a";
  }
  return format;
}

export function soundUrl(id: SoundId, kind: SoundFormat = soundFormat()): string {
  return `${SOUND_PATH}${id}.${kind}?v=${SOUND_ASSET_VERSION}`;
}

function remember<T>(map: Map<SoundId, T>, id: SoundId, value: T, limit: number): void {
  map.delete(id);
  map.set(id, value);
  while (map.size > limit) {
    const oldest = map.keys().next().value;
    if (oldest === undefined) {
      break;
    }
    map.delete(oldest);
  }
}

function running(): EngineContext | null {
  return context !== null && context.state === "running" ? context : null;
}

function output(audio: EngineContext): EngineGain {
  if (bus === null || tone === null) {
    tone = audio.createBiquadFilter();
    tone.type = "lowpass";
    tone.frequency.setValueAtTime(calm ? CALM_CUTOFF : OPEN_CUTOFF, audio.currentTime);
    tone.connect(audio.destination as never);
    bus = audio.createGain();
    bus.gain.setValueAtTime(1, audio.currentTime);
    bus.connect(tone as never);
  }
  return bus;
}

export function setCalmSounds(next: boolean): void {
  calm = next;
  if (tone !== null && context !== null) {
    tone.frequency.setValueAtTime(calm ? CALM_CUTOFF : OPEN_CUTOFF, context.currentTime);
  }
}

function fetchRaw(id: SoundId): Promise<ArrayBuffer | null> {
  const cached = raw.get(id);
  if (cached !== undefined) {
    return Promise.resolve(cached);
  }
  const pending = fetching.get(id);
  if (pending !== undefined) {
    return pending;
  }
  if (env.now() - (failedAt.get(id) ?? -RETRY_MS) < RETRY_MS) {
    return Promise.resolve(null);
  }
  const kind = soundFormat();
  const request = env.fetchBytes(soundUrl(id, kind)).then((bytes) => {
    fetching.delete(id);
    if (bytes === null || bytes.byteLength === 0) {
      failedAt.set(id, env.now());
      return null;
    }
    if (kind === soundFormat()) {
      remember(raw, id, bytes, RAW_LIMIT);
    }
    return bytes;
  });
  fetching.set(id, request);
  return request;
}

function current(id: SoundId, generation: number): boolean {
  return (generations.get(id) ?? 0) === generation;
}

async function decodeOverride(audio: EngineContext, id: SoundId, override: SoundOverride, generation: number): Promise<EngineBuffer | null> {
  try {
    const buffer = await audio.decodeAudioData(override.bytes.slice(0));
    override.shape(buffer);
    if (current(id, generation)) {
      remember(decoded, id, buffer, CACHE_LIMIT);
    }
    return buffer;
  } catch {
    if (current(id, generation)) {
      packFailed.add(id);
    }
    return null;
  }
}

async function decodeWith(audio: EngineContext, id: SoundId, retried: boolean, generation: number): Promise<EngineBuffer | null> {
  const override = overrides.get(id);
  if (override !== undefined && !packFailed.has(id)) {
    const shaped = await decodeOverride(audio, id, override, generation);
    if (shaped !== null) {
      return shaped;
    }
  }
  const bytes = await fetchRaw(id);
  if (bytes === null) {
    return null;
  }
  try {
    const buffer = await audio.decodeAudioData(bytes.slice(0));
    raw.delete(id);
    if (current(id, generation)) {
      remember(decoded, id, buffer, CACHE_LIMIT);
    }
    return buffer;
  } catch {
    raw.delete(id);
    if (!retried && soundFormat() === "webm") {
      format = "m4a";
      raw.clear();
      return decodeWith(audio, id, true, generation);
    }
    failedAt.set(id, env.now());
    return null;
  }
}

function load(id: SoundId): Promise<EngineBuffer | null> {
  const ready = decoded.get(id);
  if (ready !== undefined) {
    remember(decoded, id, ready, CACHE_LIMIT);
    return Promise.resolve(ready);
  }
  const audio = context;
  if (audio === null) {
    return overrides.has(id) ? Promise.resolve(null) : fetchRaw(id).then(() => null);
  }
  const pending = decoding.get(id);
  if (pending !== undefined) {
    return pending;
  }
  const generation = generations.get(id) ?? 0;
  const work: Promise<EngineBuffer | null> = decodeWith(audio, id, false, generation)
    .then((buffer) => (current(id, generation) ? buffer : null))
    .finally(() => {
      if (decoding.get(id) === work) {
        decoding.delete(id);
      }
    });
  decoding.set(id, work);
  return work;
}

function detach(voice: Voice): void {
  const index = voices.indexOf(voice);
  if (index >= 0) {
    voices.splice(index, 1);
  }
}

function release(voice: Voice): void {
  detach(voice);
  voice.source.disconnect();
  voice.gain.disconnect();
}

function fade(audio: EngineContext, voice: Voice): void {
  const now = audio.currentTime;
  voice.gain.gain.cancelScheduledValues(now);
  voice.gain.gain.setValueAtTime(voice.gain.gain.value, now);
  voice.gain.gain.linearRampToValueAtTime(0, now + FADE_S);
  try {
    voice.source.stop(now + FADE_S + 0.005);
  } catch {
    release(voice);
  }
}

function makeRoom(audio: EngineContext, id: PreviewId): void {
  const same = voices.filter((voice) => voice.id === id);
  if (same.length >= MAX_PER_SOUND && same[0] !== undefined) {
    fade(audio, same[0]);
    detach(same[0]);
  }
  while (voices.length >= MAX_VOICES && voices[0] !== undefined) {
    const oldest = voices[0];
    fade(audio, oldest);
    detach(oldest);
  }
}

function start(audio: EngineContext, id: PreviewId, buffer: EngineBuffer, level: number): Voice {
  makeRoom(audio, id);
  const source = audio.createBufferSource();
  source.buffer = buffer;
  const gain = audio.createGain();
  gain.gain.setValueAtTime(level, audio.currentTime);
  source.connect(gain as never);
  gain.connect(output(audio) as never);
  const voice: Voice = { id, source, gain, started: env.now() };
  source.onended = () => release(voice);
  voices.push(voice);
  source.start(audio.currentTime);
  return voice;
}

export function activeVoices(): number {
  return voices.length;
}

export function cachedSounds(): number {
  return decoded.size;
}

export function cooldownFor(id: SoundId): number {
  return GAPS[id] ?? DEFAULT_GAP_MS;
}

export function playSound(id: SoundId, level: number): boolean {
  if (!(level > 0)) {
    return false;
  }
  const now = env.now();
  if (now - (lastPlayed.get(id) ?? -Infinity) < cooldownFor(id)) {
    return false;
  }
  lastPlayed.set(id, now);
  const audio = running();
  if (audio === null) {
    void load(id);
    return false;
  }
  const buffer = decoded.get(id);
  if (buffer !== undefined) {
    remember(decoded, id, buffer, CACHE_LIMIT);
    start(audio, id, buffer, level);
    return true;
  }
  void load(id).then((ready) => {
    const live = running();
    if (ready !== null && live !== null && env.now() - now <= LATE_MS) {
      start(live, id, ready, level);
    }
  });
  return true;
}

export function preloadSounds(ids: readonly SoundId[]): void {
  for (const id of ids) {
    void load(id);
  }
}

function ensureContext(): EngineContext | null {
  if (context === null) {
    context = env.createContext();
  }
  return context;
}

async function wake(): Promise<EngineContext | null> {
  const audio = ensureContext();
  if (audio === null) {
    return null;
  }
  if (audio.state !== "running") {
    try {
      await audio.resume();
    } catch {
      return null;
    }
  }
  if (audio.state !== "running") {
    return null;
  }
  for (const id of Array.from(raw.keys())) {
    void load(id);
  }
  return audio;
}

export function unlockAudio(): void {
  void wake().then((audio) => {
    if (audio !== null) {
      stopListening?.();
      stopListening = null;
    }
  });
}

export function installAudioUnlock(): void {
  if (stopListening !== null) {
    return;
  }
  stopListening = env.listen(unlockAudio);
}

export async function previewSound(id: SoundId, level: number): Promise<boolean> {
  const audio = await wake();
  if (audio === null || !(level > 0)) {
    return false;
  }
  const buffer = await load(id);
  const live = running();
  if (buffer === null || live === null) {
    return false;
  }
  start(live, id, buffer, level);
  return true;
}

export async function previewBytes(
  bytes: ArrayBuffer,
  level: number,
  shape: (buffer: EngineBuffer) => void,
): Promise<number | null> {
  const audio = await wake();
  if (audio === null || !(level > 0)) {
    return null;
  }
  let buffer: EngineBuffer;
  try {
    buffer = await audio.decodeAudioData(bytes.slice(0));
  } catch {
    return null;
  }
  shape(buffer);
  const live = running();
  if (live === null) {
    return null;
  }
  start(live, "pack.preview", buffer, level);
  return buffer.duration;
}

export function stopPreviews(): void {
  silence("pack.preview");
}

function loopPeriod(id: SoundId): number {
  const buffer = decoded.get(id);
  if (buffer === undefined) {
    return LOOP_FIRST_MS;
  }
  return Math.round(Math.max(buffer.duration + LOOP_GAP_S, LOOP_MIN_S) * 1000);
}

export function loopRunning(id: SoundId): boolean {
  return loops.has(id);
}

function arm(id: SoundId, loop: Loop): void {
  env.clearTimer(loop.timer);
  loop.timer = env.setTimer(() => {
    if (loops.get(id) === loop) {
      loop.voice = null;
      ring(id);
    }
  }, loopPeriod(id));
}

function ring(id: SoundId): void {
  const loop = loops.get(id);
  if (loop === undefined) {
    return;
  }
  const level = loop.gain();
  const audio = running();
  const buffer = decoded.get(id);
  if (level > 0 && audio !== null && buffer !== undefined) {
    loop.voice = start(audio, id, buffer, level);
  } else if (level > 0) {
    void load(id).then((ready) => {
      const live = running();
      if (ready !== null && live !== null && loops.get(id) === loop && loop.voice === null) {
        loop.voice = start(live, id, ready, loop.gain());
        arm(id, loop);
      }
    });
  }
  arm(id, loop);
}

export function startLoop(id: SoundId, gain: () => number): void {
  if (loops.has(id)) {
    return;
  }
  loops.set(id, { timer: null, gain, voice: null });
  ring(id);
}

export function stopLoop(id: SoundId): void {
  const loop = loops.get(id);
  if (loop === undefined) {
    return;
  }
  loops.delete(id);
  env.clearTimer(loop.timer);
  silence(id);
}
