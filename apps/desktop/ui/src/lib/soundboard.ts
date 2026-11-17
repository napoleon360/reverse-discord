export type BuiltinSound = { key: string; name: string; emoji: string; durationMs: number };

export const BUILTIN_SOUNDS: readonly BuiltinSound[] = [
  { key: "airhorn", name: "Klaxon", emoji: "📯", durationMs: 1_400 },
  { key: "applause", name: "Applaudissements", emoji: "👏", durationMs: 2_400 },
  { key: "drumroll", name: "Roulement de tambour", emoji: "🥁", durationMs: 2_200 },
  { key: "chime", name: "Carillon", emoji: "🔔", durationMs: 1_600 },
  { key: "tada", name: "Tada", emoji: "🎉", durationMs: 1_300 },
  { key: "sad-trombone", name: "Trombone triste", emoji: "🎺", durationMs: 2_500 },
];

export const SOUND_MAX_SECONDS = 5;
export const SOUND_MAX_BYTES = 512 * 1024;
export const SOUND_ACCEPT = "audio/wav,audio/x-wav,audio/mpeg,audio/ogg,.wav,.mp3,.ogg,.opus";

const RATE = 48_000;
const PEAK = 0.8;

type Voice = (time: number) => number;

function random(seed: number): () => number {
  let state = seed >>> 0;
  return () => {
    state = (state * 1_664_525 + 1_013_904_223) >>> 0;
    return state / 4_294_967_296;
  };
}

function saw(frequency: number, time: number): number {
  const phase = (frequency * time) % 1;
  return 2 * phase - 1;
}

function sine(frequency: number, time: number): number {
  return Math.sin(2 * Math.PI * frequency * time);
}

function span(time: number, start: number, end: number, fade: number): number {
  if (time < start || time > end) {
    return 0;
  }
  return Math.min(1, (time - start) / fade, (end - time) / fade);
}

function strikes(time: number, at: readonly number[], decay: number): number {
  let level = 0;
  for (const start of at) {
    if (time >= start) {
      level += Math.exp(-(time - start) / decay);
    }
  }
  return level;
}

function airhorn(): Voice {
  const pulses: Array<[number, number]> = [
    [0, 0.42],
    [0.5, 0.66],
    [0.72, 0.88],
    [0.95, 1.38],
  ];
  return (time) => {
    const envelope = pulses.reduce((sum, [start, end]) => sum + span(time, start, end, 0.015), 0);
    const wobble = 1 + 0.004 * sine(5.5, time);
    const tone = saw(466 * wobble, time) + saw(587 * wobble, time) + 0.8 * saw(698 * wobble, time);
    return envelope * tone;
  };
}

function applause(): Voice {
  const next = random(7);
  const claps = Array.from({ length: 70 }, () => next() * 2.1);
  const noise = random(11);
  let previous = 0;
  return (time) => {
    const white = noise() * 2 - 1;
    const bright = white - previous;
    previous = white;
    const crowd = strikes(time, claps, 0.011);
    return bright * Math.min(crowd, 2.5) * span(time, 0, 2.4, 0.25);
  };
}

function drumroll(): Voice {
  const hits: number[] = [];
  let at = 0;
  while (at < 1.75) {
    hits.push(at);
    at += 0.11 - 0.065 * (at / 1.75);
  }
  const noise = random(23);
  return (time) => {
    const white = noise() * 2 - 1;
    const roll = strikes(time, hits, 0.03) * (0.35 + 0.65 * Math.min(1, time / 1.75));
    const crash = time >= 1.8 ? Math.exp(-(time - 1.8) / 0.18) * 1.6 : 0;
    const body = time >= 1.8 ? 0.8 * sine(110, time) * Math.exp(-(time - 1.8) / 0.08) : 0;
    return white * (time < 1.8 ? roll : crash) + body;
  };
}

function chime(): Voice {
  const bell = (time: number, start: number, root: number): number => {
    if (time < start) {
      return 0;
    }
    const elapsed = time - start;
    return (
      Math.exp(-elapsed * 2.4) * sine(root, elapsed) +
      0.5 * Math.exp(-elapsed * 4) * sine(root * 2.76, elapsed) +
      0.25 * Math.exp(-elapsed * 7) * sine(root * 5.4, elapsed)
    );
  };
  return (time) => bell(time, 0, 880) + bell(time, 0.32, 1_174.7) + 0.8 * bell(time, 0.64, 1_318.5);
}

function tada(): Voice {
  const chord = (time: number): number => saw(523.25, time) + saw(659.25, time) + saw(783.99, time);
  return (time) => {
    const first = span(time, 0, 0.13, 0.01);
    const second = span(time, 0.18, 1.3, 0.03) * (1 + 0.15 * sine(6, time));
    return (first + second) * chord(time);
  };
}

function sadTrombone(): Voice {
  const notes: Array<[number, number, number]> = [
    [0, 0.42, 246.94],
    [0.45, 0.87, 233.08],
    [0.9, 1.32, 220],
    [1.35, 2.5, 207.65],
  ];
  return (time) => {
    let level = 0;
    for (const [start, end, frequency] of notes) {
      const gate = span(time, start, end, 0.04);
      if (gate === 0) {
        continue;
      }
      const vibrato = end > 2 ? 1 + 0.02 * sine(5, time - start) : 1;
      const wah = 0.6 + 0.4 * Math.min(1, (time - start) / 0.12);
      level += gate * wah * (saw(frequency * vibrato, time) + 0.5 * saw(frequency * 2 * vibrato, time));
    }
    return level;
  };
}

const VOICES: Record<string, () => Voice> = {
  airhorn,
  applause,
  drumroll,
  chime,
  tada,
  "sad-trombone": sadTrombone,
};

export function builtinSound(key: string): BuiltinSound | null {
  return BUILTIN_SOUNDS.find((sound) => sound.key === key) ?? null;
}

export function renderBuiltin(key: string): Float32Array | null {
  const sound = builtinSound(key);
  const make = VOICES[key];
  if (sound === null || make === undefined) {
    return null;
  }
  const voice = make();
  const length = Math.round((sound.durationMs / 1000) * RATE);
  const samples = new Float32Array(length);
  let smoothed = 0;
  let peak = 0;
  for (let index = 0; index < length; index += 1) {
    const raw = voice(index / RATE);
    smoothed += 0.35 * (raw - smoothed);
    samples[index] = smoothed;
    peak = Math.max(peak, Math.abs(smoothed));
  }
  const gain = peak > 0 ? PEAK / peak : 0;
  for (let index = 0; index < length; index += 1) {
    samples[index] *= gain;
  }
  return samples;
}

const buffers = new Map<string, Promise<AudioBuffer | null>>();

function bufferOf(samples: Float32Array<ArrayBuffer>): AudioBuffer | null {
  if (typeof AudioBuffer !== "function") {
    return null;
  }
  try {
    const buffer = new AudioBuffer({ length: samples.length, sampleRate: RATE, numberOfChannels: 1 });
    buffer.copyToChannel(samples, 0);
    return buffer;
  } catch {
    return null;
  }
}

export function builtinBuffer(key: string): Promise<AudioBuffer | null> {
  const cached = buffers.get(`builtin:${key}`);
  if (cached !== undefined) {
    return cached;
  }
  const samples = renderBuiltin(key);
  const made = Promise.resolve(samples === null ? null : bufferOf(new Float32Array(samples)));
  buffers.set(`builtin:${key}`, made);
  return made;
}

async function decode(bytes: ArrayBuffer): Promise<AudioBuffer | null> {
  if (typeof OfflineAudioContext !== "function") {
    return null;
  }
  try {
    const context = new OfflineAudioContext(1, 1, RATE);
    return await context.decodeAudioData(bytes.slice(0));
  } catch {
    return null;
  }
}

export function soundBuffer(key: string, load: () => Promise<ArrayBuffer>): Promise<AudioBuffer | null> {
  const cached = buffers.get(key);
  if (cached !== undefined) {
    return cached;
  }
  const made = load()
    .then(decode)
    .catch(() => null);
  buffers.set(key, made);
  void made.then((buffer) => {
    if (buffer === null) {
      buffers.delete(key);
    }
  });
  return made;
}

export function forgetSound(key: string): void {
  buffers.delete(key);
}
