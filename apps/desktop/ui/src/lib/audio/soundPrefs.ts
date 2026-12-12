import type { SoundId } from "./soundManifest";

export type SoundCategory = "calls" | "chat" | "games";

export type CategoryPrefs = { volume: number; enabled: boolean };

export type SoundPrefs = {
  version: 2;
  master: number;
  categories: Record<SoundCategory, CategoryPrefs>;
  off: SoundId[];
  duckWhileSpeaking: boolean;
  nightSoftening: boolean;
};

export type SoundPrefsPatch = {
  master?: number;
  categories?: Partial<Record<SoundCategory, Partial<CategoryPrefs>>>;
  sounds?: Partial<Record<SoundId, boolean>>;
  duckWhileSpeaking?: boolean;
  nightSoftening?: boolean;
};

export const SOUND_PREFS_KEY = "rcord.soundfx";
export const LEGACY_GAMES_MUTED_KEY = "rcord.games.muted";
export const VOLUME_MAX = 100;
export const OFF_MAX = 128;
export const SOUND_CATEGORIES: readonly SoundCategory[] = ["calls", "chat", "games"];
export const OUTPUT_TRIM = 0.5;
export const DUCK_GAIN = 0.45;
export const NIGHT_GAIN = 0.5;
export const NIGHT_START_HOUR = 22;
export const NIGHT_END_HOUR = 8;

const ID_PATTERN = /^[a-z0-9]+\.[a-z0-9_]+$/;

const LEGACY_EVENTS: Readonly<Record<string, SoundId>> = {
  voice_join: "voice.join_self",
  voice_leave: "voice.leave_self",
  peer_join: "voice.join_other",
  peer_leave: "voice.leave_other",
  mute: "voice.mute",
  unmute: "voice.unmute",
  deafen: "voice.deafen",
  undeafen: "voice.undeafen",
  ptt_on: "voice.ptt_on",
  ptt_off: "voice.ptt_off",
  stream_start: "stream.start",
  stream_stop: "stream.stop",
  call_outgoing: "call.outgoing",
  call_incoming: "call.incoming",
  message_in: "chat.message",
  mention: "chat.mention",
  vip_alert: "chat.vip",
  reminder: "chat.reminder",
  whisper: "voice.whisper",
};

const LEGACY_GROUPS: Readonly<Record<string, readonly SoundId[]>> = {
  voice: ["voice.join_self", "voice.leave_self", "voice.join_other", "voice.leave_other"],
  mute: ["voice.mute", "voice.unmute"],
  deafen: ["voice.deafen", "voice.undeafen"],
};

export const DEFAULT_SOUND_PREFS: SoundPrefs = {
  version: 2,
  master: VOLUME_MAX,
  categories: {
    calls: { volume: VOLUME_MAX, enabled: true },
    chat: { volume: VOLUME_MAX, enabled: true },
    games: { volume: 80, enabled: true },
  },
  off: [],
  duckWhileSpeaking: true,
  nightSoftening: false,
};

export function soundCategory(id: string): SoundCategory {
  const family = id.slice(0, id.indexOf("."));
  if (family === "call" || family === "voice" || family === "stream") {
    return "calls";
  }
  return family === "chat" || family === "ui" ? "chat" : "games";
}

function record(value: unknown): Record<string, unknown> | null {
  return typeof value === "object" && value !== null && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : null;
}

export function boundedVolume(value: unknown, fallback: number): number {
  if (typeof value !== "number" || !Number.isFinite(value)) {
    return fallback;
  }
  return Math.min(Math.max(Math.round(value), 0), VOLUME_MAX);
}

function offList(value: unknown): SoundId[] {
  if (!Array.isArray(value)) {
    return [];
  }
  const kept = value.filter((entry): entry is SoundId => typeof entry === "string" && ID_PATTERN.test(entry));
  return Array.from(new Set(kept)).slice(0, OFF_MAX);
}

function categoryFrom(value: unknown, fallback: CategoryPrefs): CategoryPrefs {
  const raw = record(value) ?? {};
  return {
    volume: boundedVolume(raw.volume, fallback.volume),
    enabled: typeof raw.enabled === "boolean" ? raw.enabled : fallback.enabled,
  };
}

export function normalizeSoundPrefs(value: unknown): SoundPrefs {
  const raw = record(value);
  if (raw === null || raw.version !== 2) {
    return DEFAULT_SOUND_PREFS;
  }
  const categories = record(raw.categories) ?? {};
  return {
    version: 2,
    master: boundedVolume(raw.master, DEFAULT_SOUND_PREFS.master),
    categories: {
      calls: categoryFrom(categories.calls, DEFAULT_SOUND_PREFS.categories.calls),
      chat: categoryFrom(categories.chat, DEFAULT_SOUND_PREFS.categories.chat),
      games: categoryFrom(categories.games, DEFAULT_SOUND_PREFS.categories.games),
    },
    off: offList(raw.off),
    duckWhileSpeaking:
      typeof raw.duckWhileSpeaking === "boolean" ? raw.duckWhileSpeaking : DEFAULT_SOUND_PREFS.duckWhileSpeaking,
    nightSoftening: typeof raw.nightSoftening === "boolean" ? raw.nightSoftening : DEFAULT_SOUND_PREFS.nightSoftening,
  };
}

function legacyGroupsOff(legacyAudio: string | null): SoundId[] {
  if (legacyAudio === null) {
    return [];
  }
  try {
    const groups = record(record(JSON.parse(legacyAudio))?.sounds);
    return Object.entries(LEGACY_GROUPS).flatMap(([group, ids]) => (groups?.[group] === false ? ids : []));
  } catch {
    return [];
  }
}

export function migrateSoundPrefs(legacy: unknown, legacyAudio: string | null, gamesMuted: boolean): SoundPrefs {
  const raw = record(legacy);
  const flags = record(raw?.enabled) ?? {};
  const off = Object.entries(LEGACY_EVENTS)
    .filter(([event]) => flags[event] === false)
    .map(([, id]) => id);
  if (typeof flags.mention !== "boolean" && flags.message_in === false) {
    off.push("chat.mention");
  }
  const master = raw === null ? VOLUME_MAX : boundedVolume(raw.volume, VOLUME_MAX);
  return normalizeSoundPrefs({
    ...DEFAULT_SOUND_PREFS,
    master,
    categories: {
      ...DEFAULT_SOUND_PREFS.categories,
      games: { ...DEFAULT_SOUND_PREFS.categories.games, enabled: !gamesMuted },
    },
    off: [...off, ...(raw === null ? legacyGroupsOff(legacyAudio) : [])],
  });
}

export function readSoundPrefs(stored: string | null, legacyAudio: string | null, gamesMuted: string | null): SoundPrefs {
  let parsed: unknown = null;
  if (stored !== null) {
    try {
      parsed = JSON.parse(stored);
    } catch {
      parsed = null;
    }
  }
  if (record(parsed)?.version === 2) {
    return normalizeSoundPrefs(parsed);
  }
  return migrateSoundPrefs(parsed, legacyAudio, gamesMuted === "1");
}

export function patchSoundPrefs(prefs: SoundPrefs, patch: SoundPrefsPatch): SoundPrefs {
  const off = new Set<SoundId>(prefs.off);
  for (const [id, enabled] of Object.entries(patch.sounds ?? {}) as [SoundId, boolean | undefined][]) {
    if (enabled === true) {
      off.delete(id);
    } else if (enabled === false) {
      off.add(id);
    }
  }
  const categories = { ...prefs.categories };
  for (const category of SOUND_CATEGORIES) {
    const change = patch.categories?.[category];
    if (change !== undefined) {
      categories[category] = { ...categories[category], ...change };
    }
  }
  return normalizeSoundPrefs({
    ...prefs,
    master: patch.master ?? prefs.master,
    categories,
    off: Array.from(off),
    duckWhileSpeaking: patch.duckWhileSpeaking ?? prefs.duckWhileSpeaking,
    nightSoftening: patch.nightSoftening ?? prefs.nightSoftening,
  });
}

export function soundEnabled(prefs: SoundPrefs, id: SoundId): boolean {
  const category = prefs.categories[soundCategory(id)];
  return prefs.master > 0 && category.enabled && category.volume > 0 && !prefs.off.includes(id);
}

export function isNight(hour: number): boolean {
  return hour >= NIGHT_START_HOUR || hour < NIGHT_END_HOUR;
}

export type GainContext = { othersSpeaking: boolean; hour: number };

export function soundGain(prefs: SoundPrefs, id: SoundId, context: GainContext): number {
  if (!soundEnabled(prefs, id)) {
    return 0;
  }
  const ratio = (prefs.master / VOLUME_MAX) * (prefs.categories[soundCategory(id)].volume / VOLUME_MAX);
  const ducked = prefs.duckWhileSpeaking && context.othersSpeaking && soundCategory(id) !== "calls" ? DUCK_GAIN : 1;
  const night = prefs.nightSoftening && isNight(context.hour) ? NIGHT_GAIN : 1;
  return ratio * ratio * OUTPUT_TRIM * ducked * night;
}

export function previewGain(prefs: SoundPrefs, id: SoundId): number {
  const ratio = (prefs.master / VOLUME_MAX) * (prefs.categories[soundCategory(id)].volume / VOLUME_MAX);
  return ratio * ratio * OUTPUT_TRIM;
}

export const ROOM_SOUNDS: readonly SoundId[] = [
  "chat.super_reaction",
  "voice.join_other",
  "voice.leave_other",
  "stream.start",
  "stream.stop",
  "voice.whisper",
];

export type SoundSituation = GainContext & {
  dnd: boolean;
  deafened: boolean;
  streamerQuiet: boolean;
  settled: boolean;
};

export function soundQuiet(situation: SoundSituation, id: SoundId): boolean {
  if (situation.dnd && id !== "chat.vip") {
    return true;
  }
  return situation.deafened && ROOM_SOUNDS.includes(id);
}

export function situationGain(prefs: SoundPrefs, id: SoundId, situation: SoundSituation): number {
  if (situation.streamerQuiet) {
    return 0;
  }
  if (soundCategory(id) !== "games" && (!situation.settled || soundQuiet(situation, id))) {
    return 0;
  }
  return soundGain(prefs, id, situation);
}
