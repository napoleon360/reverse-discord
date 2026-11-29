export type SoundEvent =
  | "voice_join"
  | "voice_leave"
  | "peer_join"
  | "peer_leave"
  | "mute"
  | "unmute"
  | "deafen"
  | "undeafen"
  | "ptt_on"
  | "ptt_off"
  | "stream_start"
  | "stream_stop"
  | "call_outgoing"
  | "call_incoming"
  | "message_in"
  | "mention"
  | "vip_alert"
  | "reminder"
  | "whisper"
  | "timer";

export type LoopEvent = "call_outgoing" | "call_incoming";

export type SoundProfile = "crystal" | "soft" | "minimal";

export type SoundFxPrefs = {
  profile: SoundProfile;
  volume: number;
  enabled: Record<SoundEvent, boolean>;
};

export type SoundFxPatch = {
  profile?: SoundProfile;
  volume?: number;
  enabled?: Partial<Record<SoundEvent, boolean>>;
};

export type Voice = {
  frequency: number;
  glideTo: number | null;
  wave: OscillatorType;
  start: number;
  end: number;
  peak: number;
  attack: number;
  decay: number;
  sustain: number;
  warmth: number;
};

export type Recipe = { voices: Voice[]; length: number; period: number | null; cutoff: number };

export type RecipeOptions = { calm?: boolean };

export type ToneParam = {
  setValueAtTime: (value: number, time: number) => unknown;
  linearRampToValueAtTime: (value: number, time: number) => unknown;
  exponentialRampToValueAtTime: (value: number, time: number) => unknown;
  cancelScheduledValues: (time: number) => unknown;
};

export type ToneNode = { connect: (target: never) => unknown; disconnect: () => void };

export type ToneOscillator = ToneNode & {
  type: OscillatorType;
  frequency: ToneParam;
  start: (when: number) => void;
  stop: (when: number) => void;
  onended: (() => void) | null;
};

export type ToneGain = ToneNode & { gain: ToneParam & { value: number } };

export type ToneFilter = ToneNode & { type: BiquadFilterType; frequency: ToneParam; Q: ToneParam };

export type ToneContext = {
  currentTime: number;
  destination: unknown;
  createOscillator: () => ToneOscillator;
  createGain: () => ToneGain;
  createBiquadFilter: () => ToneFilter;
};

export type ScheduledPlay = { master: ToneGain; filter: ToneFilter; oscillators: ToneOscillator[]; end: number };

type Tone = { frequency: number; start: number; duration: number; glide?: number };

type Motif = { tones: readonly Tone[]; peak: number; period?: number };

type Shape = {
  wave: OscillatorType;
  pitch: number;
  stretch: number;
  level: number;
  attack: number;
  partial: number;
  brightness: number;
};

export const SOUNDFX_KEY = "rcord.soundfx";
export const SOUNDFX_VOLUME_MAX = 100;
export const ENVELOPE_RELEASE = 0.02;
export const ENVELOPE_FLOOR = 0.0001;
export const SCHEDULE_LEAD = 0.02;
export const WARMTH = 0.22;
export const WARM_RATIO = 0.5;
export const WARM_DETUNE = 1.0023;
export const SUSTAIN_LEVEL = 0.55;
export const DECAY_SHARE = 0.35;
export const DECAY_MAX = 0.08;
export const CALM_ATTACK = 0.015;
export const CUTOFF_MIN = 1_200;
export const CUTOFF_MAX = 12_000;
export const FILTER_Q = 0.5;

export const SOUND_EVENTS: readonly SoundEvent[] = [
  "voice_join",
  "voice_leave",
  "peer_join",
  "peer_leave",
  "mute",
  "unmute",
  "deafen",
  "undeafen",
  "ptt_on",
  "ptt_off",
  "stream_start",
  "stream_stop",
  "call_outgoing",
  "call_incoming",
  "message_in",
  "mention",
  "vip_alert",
  "reminder",
  "whisper",
  "timer",
];

export const ROOM_EVENTS: readonly SoundEvent[] = [
  "peer_join",
  "peer_leave",
  "stream_start",
  "stream_stop",
  "whisper",
];

export const SOUND_PROFILES: readonly SoundProfile[] = ["crystal", "soft", "minimal"];

export const PROFILE_LABELS: Readonly<Record<SoundProfile, { label: string; help: string }>> = {
  crystal: { label: "Cristal", help: "Timbre clair et brillant, avec une harmonique de cloche." },
  soft: { label: "Doux", help: "Plus grave, plus feutré, attaques lentes." },
  minimal: { label: "Minimal", help: "Notes brèves et discrètes, sans harmonique." },
};

export const SOUND_LABELS: Readonly<Record<SoundEvent, string>> = {
  voice_join: "Je rejoins un salon vocal ou un appel",
  voice_leave: "Je quitte un salon vocal ou un appel",
  peer_join: "Quelqu'un rejoint mon salon ou mon appel",
  peer_leave: "Quelqu'un quitte mon salon ou mon appel",
  mute: "Micro coupé",
  unmute: "Micro rétabli",
  deafen: "Sourdine activée",
  undeafen: "Sourdine désactivée",
  ptt_on: "Appuyer-pour-parler : appui",
  ptt_off: "Appuyer-pour-parler : relâchement",
  stream_start: "Partage d'écran lancé dans mon salon",
  stream_stop: "Partage d'écran arrêté dans mon salon",
  call_outgoing: "Appel sortant, tant que personne n'a décroché",
  call_incoming: "Sonnerie d'appel entrant",
  message_in: "Nouveau message",
  mention: "Mention de mon nom, d'un de mes rôles ou de @everyone",
  vip_alert: "Ami proche en « Ne pas déranger »",
  reminder: "Rappel d'un message arrivé à échéance",
  whisper: "Quelqu'un me chuchote",
  timer: "Un minuteur d'Echo arrive à échéance",
};

export const LOOP_EVENTS: readonly LoopEvent[] = ["call_outgoing", "call_incoming"];

const MOTIFS: Readonly<Record<SoundEvent, Motif>> = {
  voice_join: {
    peak: 0.06,
    tones: [
      { frequency: 587.33, start: 0, duration: 0.11 },
      { frequency: 880, start: 0.09, duration: 0.2 },
    ],
  },
  voice_leave: {
    peak: 0.06,
    tones: [
      { frequency: 830.61, start: 0, duration: 0.11 },
      { frequency: 554.37, start: 0.09, duration: 0.22 },
    ],
  },
  peer_join: {
    peak: 0.045,
    tones: [
      { frequency: 659.25, start: 0, duration: 0.09 },
      { frequency: 987.77, start: 0.08, duration: 0.15 },
    ],
  },
  peer_leave: {
    peak: 0.045,
    tones: [
      { frequency: 739.99, start: 0, duration: 0.09 },
      { frequency: 493.88, start: 0.08, duration: 0.17 },
    ],
  },
  mute: {
    peak: 0.055,
    tones: [
      { frequency: 523.25, start: 0, duration: 0.07 },
      { frequency: 392, start: 0.06, duration: 0.1 },
    ],
  },
  unmute: {
    peak: 0.055,
    tones: [
      { frequency: 415.3, start: 0, duration: 0.07 },
      { frequency: 554.37, start: 0.06, duration: 0.1 },
    ],
  },
  deafen: {
    peak: 0.055,
    tones: [
      { frequency: 466.16, start: 0, duration: 0.08 },
      { frequency: 349.23, start: 0.07, duration: 0.08 },
      { frequency: 261.63, start: 0.14, duration: 0.15 },
    ],
  },
  undeafen: {
    peak: 0.055,
    tones: [
      { frequency: 277.18, start: 0, duration: 0.08 },
      { frequency: 369.99, start: 0.07, duration: 0.08 },
      { frequency: 493.88, start: 0.14, duration: 0.15 },
    ],
  },
  ptt_on: { peak: 0.035, tones: [{ frequency: 1046.5, start: 0, duration: 0.045, glide: 1.06 }] },
  ptt_off: { peak: 0.03, tones: [{ frequency: 932.33, start: 0, duration: 0.05, glide: 0.94 }] },
  stream_start: {
    peak: 0.05,
    tones: [
      { frequency: 440, start: 0, duration: 0.08 },
      { frequency: 554.37, start: 0.07, duration: 0.08 },
      { frequency: 659.25, start: 0.14, duration: 0.08 },
      { frequency: 880, start: 0.21, duration: 0.18 },
    ],
  },
  stream_stop: {
    peak: 0.05,
    tones: [
      { frequency: 698.46, start: 0, duration: 0.08 },
      { frequency: 523.25, start: 0.07, duration: 0.08 },
      { frequency: 349.23, start: 0.14, duration: 0.2 },
    ],
  },
  call_outgoing: {
    peak: 0.035,
    period: 3,
    tones: [
      { frequency: 622.25, start: 0, duration: 0.42 },
      { frequency: 622.25, start: 0.55, duration: 0.42 },
    ],
  },
  call_incoming: {
    peak: 0.045,
    period: 2.8,
    tones: [
      { frequency: 783.99, start: 0, duration: 0.24 },
      { frequency: 987.77, start: 0.22, duration: 0.24 },
      { frequency: 1174.66, start: 0.44, duration: 0.3 },
      { frequency: 987.77, start: 0.8, duration: 0.5 },
    ],
  },
  message_in: {
    peak: 0.065,
    tones: [
      { frequency: 880, start: 0, duration: 0.14 },
      { frequency: 1174.66, start: 0.12, duration: 0.24 },
    ],
  },
  mention: {
    peak: 0.06,
    tones: [
      { frequency: 987.77, start: 0, duration: 0.1 },
      { frequency: 1318.51, start: 0.08, duration: 0.12 },
      { frequency: 1567.98, start: 0.17, duration: 0.26 },
    ],
  },
  vip_alert: {
    peak: 0.07,
    tones: [
      { frequency: 1318.51, start: 0, duration: 0.12 },
      { frequency: 1567.98, start: 0.1, duration: 0.12 },
      { frequency: 2093, start: 0.2, duration: 0.3 },
      { frequency: 1567.98, start: 0.42, duration: 0.12 },
      { frequency: 2093, start: 0.52, duration: 0.36 },
    ],
  },
  reminder: {
    peak: 0.05,
    tones: [
      { frequency: 493.88, start: 0, duration: 0.2 },
      { frequency: 739.99, start: 0.18, duration: 0.2 },
      { frequency: 987.77, start: 0.36, duration: 0.45 },
    ],
  },
  whisper: {
    peak: 0.03,
    tones: [
      { frequency: 1244.51, start: 0, duration: 0.09 },
      { frequency: 1108.73, start: 0.08, duration: 0.16 },
    ],
  },
  timer: {
    peak: 0.04,
    tones: [
      { frequency: 1174.66, start: 0, duration: 0.22 },
      { frequency: 880, start: 0.2, duration: 0.24 },
      { frequency: 1174.66, start: 0.48, duration: 0.5 },
    ],
  },
};

const SHAPES: Readonly<Record<SoundProfile, Shape>> = {
  crystal: { wave: "sine", pitch: 1, stretch: 1, level: 0.8, attack: 0.006, partial: 0.18, brightness: 4 },
  soft: { wave: "triangle", pitch: 0.75, stretch: 1.35, level: 1, attack: 0.03, partial: 0, brightness: 1.8 },
  minimal: { wave: "sine", pitch: 1, stretch: 0.6, level: 0.81, attack: 0.005, partial: 0, brightness: 3 },
};

const MIN_GAP_MS: Readonly<Partial<Record<SoundEvent, number>>> = {
  message_in: 1500,
  mention: 1500,
  vip_alert: 1500,
  reminder: 1500,
  timer: 1500,
};
const DEFAULT_GAP_MS = 60;
const RESUME_PATIENCE_MS = 500;
const FADE_OUT = 0.04;
const UNLOCK_EVENTS: readonly string[] = ["pointerdown", "keydown"];

export const DEFAULT_SOUNDFX: SoundFxPrefs = {
  profile: "crystal",
  volume: 100,
  enabled: Object.fromEntries(SOUND_EVENTS.map((event) => [event, true])) as Record<SoundEvent, boolean>,
};

const LEGACY_GROUPS: Readonly<Record<string, readonly SoundEvent[]>> = {
  voice: ["voice_join", "voice_leave", "peer_join", "peer_leave"],
  mute: ["mute", "unmute"],
  deafen: ["deafen", "undeafen"],
};

export function isSoundProfile(value: unknown): value is SoundProfile {
  return typeof value === "string" && (SOUND_PROFILES as readonly string[]).includes(value);
}

function record(value: unknown): Record<string, unknown> | null {
  return typeof value === "object" && value !== null && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : null;
}

function boundedVolume(value: unknown, fallback: number): number {
  if (typeof value !== "number" || !Number.isFinite(value)) {
    return fallback;
  }
  return Math.min(Math.max(Math.round(value), 0), SOUNDFX_VOLUME_MAX);
}

export function normalizeSoundFx(value: unknown): SoundFxPrefs {
  const raw = record(value);
  if (raw === null) {
    return DEFAULT_SOUNDFX;
  }
  const flags = record(raw.enabled) ?? {};
  const enabled = { ...DEFAULT_SOUNDFX.enabled };
  for (const event of SOUND_EVENTS) {
    const flag = flags[event];
    if (typeof flag === "boolean") {
      enabled[event] = flag;
    }
  }
  if (typeof flags.mention !== "boolean" && typeof flags.message_in === "boolean") {
    enabled.mention = flags.message_in;
  }
  return {
    profile: isSoundProfile(raw.profile) ? raw.profile : DEFAULT_SOUNDFX.profile,
    volume: boundedVolume(raw.volume, DEFAULT_SOUNDFX.volume),
    enabled,
  };
}

function legacyEnabled(legacyAudio: string | null): Record<SoundEvent, boolean> {
  const enabled = { ...DEFAULT_SOUNDFX.enabled };
  if (legacyAudio === null) {
    return enabled;
  }
  try {
    const groups = record(record(JSON.parse(legacyAudio))?.sounds);
    for (const [group, events] of Object.entries(LEGACY_GROUPS)) {
      if (groups?.[group] === false) {
        for (const event of events) {
          enabled[event] = false;
        }
      }
    }
  } catch {
    return enabled;
  }
  return enabled;
}

export function readSoundFx(stored: string | null, legacyAudio: string | null): SoundFxPrefs {
  if (stored === null) {
    return { ...DEFAULT_SOUNDFX, enabled: legacyEnabled(legacyAudio) };
  }
  try {
    return normalizeSoundFx(JSON.parse(stored));
  } catch {
    return DEFAULT_SOUNDFX;
  }
}

export function patchSoundFx(prefs: SoundFxPrefs, patch: SoundFxPatch): SoundFxPrefs {
  return normalizeSoundFx({
    profile: patch.profile ?? prefs.profile,
    volume: patch.volume ?? prefs.volume,
    enabled: { ...prefs.enabled, ...patch.enabled },
  });
}

export function volumeGain(volume: number): number {
  const ratio = boundedVolume(volume, 0) / SOUNDFX_VOLUME_MAX;
  return ratio * ratio;
}

function cutoffFor(voices: readonly Voice[], brightness: number): number {
  const highest = voices.reduce((top, voice) => Math.max(top, voice.frequency, voice.glideTo ?? 0), 0);
  return Math.round(Math.min(Math.max(highest * brightness, CUTOFF_MIN), CUTOFF_MAX));
}

export function soundRecipe(profile: SoundProfile, event: SoundEvent, options: RecipeOptions = {}): Recipe {
  const motif = MOTIFS[event];
  const shape = SHAPES[profile];
  const calm = options.calm === true;
  const voices: Voice[] = [];
  let length = 0;
  for (const tone of motif.tones) {
    const start = tone.start * shape.stretch;
    const end = start + tone.duration * shape.stretch;
    const span = end - start;
    const frequency = tone.frequency * shape.pitch;
    const peak = motif.peak * shape.level;
    const attack = Math.min(calm ? Math.max(shape.attack, CALM_ATTACK) : shape.attack, span / 3);
    const decay = Math.min(DECAY_MAX, (span - attack) * DECAY_SHARE);
    const glideTo = tone.glide === undefined || calm ? null : frequency * tone.glide;
    voices.push({
      frequency,
      glideTo,
      wave: shape.wave,
      start,
      end,
      peak,
      attack,
      decay,
      sustain: SUSTAIN_LEVEL,
      warmth: WARMTH,
    });
    if (shape.partial > 0) {
      const partialEnd = start + span * 0.6;
      voices.push({
        frequency: frequency * 2,
        glideTo: glideTo === null ? null : glideTo * 2,
        wave: "sine",
        start,
        end: partialEnd,
        peak: peak * shape.partial,
        attack,
        decay: Math.min(DECAY_MAX, (partialEnd - start - attack) * DECAY_SHARE),
        sustain: SUSTAIN_LEVEL,
        warmth: 0,
      });
    }
    length = Math.max(length, end + ENVELOPE_RELEASE);
  }
  const period = motif.period === undefined ? null : Math.max(motif.period, length + 0.2);
  return { voices, length, period, cutoff: cutoffFor(voices, shape.brightness) };
}

export function soundSignature(profile: SoundProfile, event: SoundEvent): number {
  const first = soundRecipe(profile, event).voices[0];
  return Math.round((first?.frequency ?? 0) * 100) / 100;
}

function shapeEnvelope(param: ToneParam, voice: Voice, level: number, start: number, stop: number): void {
  const top = Math.max(level, ENVELOPE_FLOOR * 2);
  const held = Math.max(top * voice.sustain, ENVELOPE_FLOOR * 2);
  const crest = start + voice.attack;
  const knee = Math.min(crest + voice.decay, stop - 0.001);
  param.setValueAtTime(ENVELOPE_FLOOR, start);
  param.linearRampToValueAtTime(top, crest);
  param.exponentialRampToValueAtTime(held, knee);
  param.exponentialRampToValueAtTime(ENVELOPE_FLOOR, stop);
  param.linearRampToValueAtTime(0, stop + ENVELOPE_RELEASE);
}

function shapePitch(param: ToneParam, from: number, to: number | null, start: number, stop: number): void {
  param.setValueAtTime(from, start);
  if (to !== null) {
    param.exponentialRampToValueAtTime(to, stop);
  }
}

export function scheduleRecipe(
  context: ToneContext,
  recipe: Recipe,
  gain: number,
  at: number,
): ScheduledPlay {
  const master = context.createGain();
  master.gain.setValueAtTime(gain, at);
  master.connect(context.destination as never);
  const filter = context.createBiquadFilter();
  filter.type = "lowpass";
  filter.frequency.setValueAtTime(recipe.cutoff, at);
  filter.Q.setValueAtTime(FILTER_Q, at);
  filter.connect(master as never);
  const oscillators: ToneOscillator[] = [];
  let end = at;
  let latest: ToneOscillator | null = null;
  for (const voice of recipe.voices) {
    const start = at + voice.start;
    const stop = at + voice.end;
    const finish = stop + ENVELOPE_RELEASE + 0.01;
    const envelope = context.createGain();
    shapeEnvelope(envelope.gain, voice, voice.peak / (1 + voice.warmth), start, stop);
    envelope.connect(filter as never);
    const main = context.createOscillator();
    main.type = voice.wave;
    shapePitch(main.frequency, voice.frequency, voice.glideTo, start, stop);
    main.connect(envelope as never);
    main.start(start);
    main.stop(finish);
    main.onended = () => {
      main.disconnect();
      envelope.disconnect();
    };
    oscillators.push(main);
    if (voice.warmth > 0) {
      const body = context.createOscillator();
      const blend = context.createGain();
      body.type = "sine";
      shapePitch(
        body.frequency,
        voice.frequency * WARM_RATIO * WARM_DETUNE,
        voice.glideTo === null ? null : voice.glideTo * WARM_RATIO * WARM_DETUNE,
        start,
        stop,
      );
      blend.gain.setValueAtTime(voice.warmth, start);
      body.connect(blend as never);
      blend.connect(envelope as never);
      body.start(start);
      body.stop(finish);
      body.onended = () => {
        body.disconnect();
        blend.disconnect();
      };
      oscillators.push(body);
    }
    if (finish >= end) {
      end = finish;
      latest = main;
    }
  }
  if (latest !== null) {
    const last = latest;
    const release = last.onended;
    last.onended = () => {
      release?.();
      filter.disconnect();
      master.disconnect();
    };
  }
  return { master, filter, oscillators, end };
}

export function fadeOut(context: ToneContext, play: ScheduledPlay): void {
  const now = context.currentTime;
  if (play.end <= now) {
    return;
  }
  play.master.gain.cancelScheduledValues(now);
  play.master.gain.setValueAtTime(play.master.gain.value, now);
  play.master.gain.linearRampToValueAtTime(0, now + FADE_OUT);
  for (const oscillator of play.oscillators) {
    try {
      oscillator.stop(now + FADE_OUT + 0.01);
    } catch {
      continue;
    }
  }
}

let shared: AudioContext | null = null;
let unlockInstalled = false;
let calmSounds = false;
const lastPlayed = new Map<SoundEvent, number>();
const loops = new Map<LoopEvent, { timer: ReturnType<typeof setInterval>; play: ScheduledPlay | null }>();

export function setCalmSounds(calm: boolean): void {
  calmSounds = calm;
}

function audioContext(): AudioContext | null {
  if (shared !== null) {
    return shared;
  }
  if (typeof AudioContext === "undefined") {
    return null;
  }
  try {
    shared = new AudioContext();
  } catch {
    shared = null;
  }
  return shared;
}

export function primeAudio(): void {
  const context = audioContext();
  if (context !== null && context.state === "suspended") {
    void context.resume().catch(() => undefined);
  }
}

export function installAudioUnlock(): void {
  if (unlockInstalled || typeof window === "undefined") {
    return;
  }
  unlockInstalled = true;
  const unlock = (): void => {
    primeAudio();
    if (shared !== null && shared.state === "running") {
      for (const name of UNLOCK_EVENTS) {
        window.removeEventListener(name, unlock);
      }
    }
  };
  for (const name of UNLOCK_EVENTS) {
    window.addEventListener(name, unlock, { passive: true });
  }
}

function render(event: SoundEvent, prefs: SoundFxPrefs): ScheduledPlay | null {
  const context = audioContext();
  if (context === null || context.state !== "running") {
    return null;
  }
  const tones = context as unknown as ToneContext;
  return scheduleRecipe(
    tones,
    soundRecipe(prefs.profile, event, { calm: calmSounds }),
    volumeGain(prefs.volume),
    context.currentTime + SCHEDULE_LEAD,
  );
}

function renderWhenRunning(event: SoundEvent, prefs: SoundFxPrefs): boolean {
  const context = audioContext();
  if (context === null) {
    return false;
  }
  if (context.state === "running") {
    return render(event, prefs) !== null;
  }
  const requested = Date.now();
  void context
    .resume()
    .then(() => {
      if (Date.now() - requested <= RESUME_PATIENCE_MS) {
        render(event, prefs);
      }
    })
    .catch(() => undefined);
  return false;
}

export function soundAllowed(event: SoundEvent, prefs: SoundFxPrefs): boolean {
  return prefs.enabled[event] && prefs.volume > 0;
}

export function playSound(event: SoundEvent, prefs: SoundFxPrefs): boolean {
  if (!soundAllowed(event, prefs)) {
    return false;
  }
  const now = Date.now();
  const gap = MIN_GAP_MS[event] ?? DEFAULT_GAP_MS;
  if (now - (lastPlayed.get(event) ?? 0) < gap) {
    return false;
  }
  lastPlayed.set(event, now);
  return renderWhenRunning(event, prefs);
}

export async function previewSound(event: SoundEvent, prefs: SoundFxPrefs): Promise<boolean> {
  const context = audioContext();
  if (context === null) {
    return false;
  }
  if (context.state === "suspended") {
    try {
      await context.resume();
    } catch {
      return false;
    }
  }
  return render(event, prefs) !== null;
}

export function loopRunning(event: LoopEvent): boolean {
  return loops.has(event);
}

export function startLoop(event: LoopEvent, prefs: () => SoundFxPrefs): void {
  if (loops.has(event)) {
    return;
  }
  const period = soundRecipe(prefs().profile, event).period ?? 3;
  const tick = (): void => {
    const current = prefs();
    const entry = loops.get(event);
    if (entry === undefined || !soundAllowed(event, current)) {
      return;
    }
    const context = audioContext();
    if (context !== null && context.state === "suspended") {
      void context.resume().catch(() => undefined);
    }
    entry.play = render(event, current);
  };
  loops.set(event, { timer: setInterval(tick, period * 1000), play: null });
  tick();
}

export function stopLoop(event: LoopEvent): void {
  const entry = loops.get(event);
  if (entry === undefined) {
    return;
  }
  loops.delete(event);
  clearInterval(entry.timer);
  const context = audioContext();
  if (entry.play !== null && context !== null) {
    fadeOut(context as unknown as ToneContext, entry.play);
  }
}
