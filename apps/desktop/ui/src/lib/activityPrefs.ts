export type RegisteredGame = { id: string; name: string; executable: string | null; addedAt: number };

export type ClipDuration = 15 | 30 | 60 | 120;
export type ClipQuality = "720p30" | "1080p30" | "1080p60";
export type ReplaySeconds = 30 | 60 | 120;

export type ActivityPrefs = {
  shareActivity: boolean;
  shareInGuilds: boolean;
  games: RegisteredGame[];
  clips: { enabled: boolean; duration: ClipDuration; quality: ClipQuality; includeVoice: boolean };
  replay: { enabled: boolean; seconds: ReplaySeconds; includeOthers: boolean };
};

export const ACTIVITY_KEY = "rcord.activity";
export const GAMES_MAX = 50;
export const GAME_NAME_MAX = 64;
export const CLIP_DURATIONS: readonly ClipDuration[] = [15, 30, 60, 120];
export const CLIP_QUALITIES: readonly ClipQuality[] = ["720p30", "1080p30", "1080p60"];
export const REPLAY_SECONDS: readonly ReplaySeconds[] = [30, 60, 120];

export const DEFAULT_ACTIVITY: ActivityPrefs = {
  shareActivity: false,
  shareInGuilds: false,
  games: [],
  clips: { enabled: false, duration: 30, quality: "1080p30", includeVoice: true },
  replay: { enabled: false, seconds: 60, includeOthers: false },
};

function record(value: unknown): Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : {};
}

function cleanName(value: unknown): string | null {
  if (typeof value !== "string") {
    return null;
  }
  const trimmed = value.replace(/[\u0000-\u001f\u007f]/g, "").trim();
  return trimmed === "" ? null : [...trimmed].slice(0, GAME_NAME_MAX).join("");
}

function cleanExecutable(value: unknown): string | null {
  if (typeof value !== "string") {
    return null;
  }
  const trimmed = value.trim().toLowerCase();
  return /^[\p{L}\p{N} ._()-]{1,80}\.exe$/u.test(trimmed) ? trimmed : null;
}

function readGame(value: unknown): RegisteredGame | null {
  const raw = record(value);
  const name = cleanName(raw.name);
  if (name === null || typeof raw.id !== "string" || !/^[a-z0-9-]{1,40}$/.test(raw.id)) {
    return null;
  }
  return {
    id: raw.id,
    name,
    executable: cleanExecutable(raw.executable),
    addedAt: typeof raw.addedAt === "number" && Number.isFinite(raw.addedAt) ? raw.addedAt : 0,
  };
}

function pick<T>(value: unknown, allowed: readonly T[], fallback: T): T {
  return allowed.includes(value as T) ? (value as T) : fallback;
}

export function normalizeActivity(value: unknown): ActivityPrefs {
  const raw = record(value);
  const clips = record(raw.clips);
  const replay = record(raw.replay);
  const games: RegisteredGame[] = [];
  for (const entry of Array.isArray(raw.games) ? raw.games : []) {
    const game = readGame(entry);
    if (game !== null && !games.some((known) => sameGame(known, game)) && games.length < GAMES_MAX) {
      games.push(game);
    }
  }
  return {
    shareActivity: raw.shareActivity === true,
    shareInGuilds: raw.shareInGuilds === true,
    games,
    clips: {
      enabled: clips.enabled === true,
      duration: pick(clips.duration, CLIP_DURATIONS, DEFAULT_ACTIVITY.clips.duration),
      quality: pick(clips.quality, CLIP_QUALITIES, DEFAULT_ACTIVITY.clips.quality),
      includeVoice: clips.includeVoice !== false,
    },
    replay: {
      enabled: replay.enabled === true,
      seconds: pick(replay.seconds, REPLAY_SECONDS, DEFAULT_ACTIVITY.replay.seconds),
      includeOthers: replay.includeOthers === true,
    },
  };
}

export function readActivity(stored: string | null): ActivityPrefs {
  if (stored === null) {
    return DEFAULT_ACTIVITY;
  }
  try {
    return normalizeActivity(JSON.parse(stored));
  } catch {
    return DEFAULT_ACTIVITY;
  }
}

export function sameGame(left: RegisteredGame, right: RegisteredGame): boolean {
  if (left.executable !== null && right.executable !== null) {
    return left.executable === right.executable;
  }
  return left.name.toLowerCase() === right.name.toLowerCase();
}

export type GameOutcome = { ok: true; prefs: ActivityPrefs } | { ok: false; error: string };

export function addGame(
  prefs: ActivityPrefs,
  name: string,
  executable: string | null,
  id: string,
  now: number,
): GameOutcome {
  const cleaned = cleanName(name);
  if (cleaned === null) {
    return { ok: false, error: "Donnez un nom au jeu." };
  }
  const game: RegisteredGame = { id, name: cleaned, executable: cleanExecutable(executable), addedAt: now };
  if (prefs.games.some((known) => sameGame(known, game))) {
    return { ok: false, error: "Ce jeu est déjà enregistré." };
  }
  if (prefs.games.length >= GAMES_MAX) {
    return { ok: false, error: `${GAMES_MAX} jeux au plus.` };
  }
  return { ok: true, prefs: { ...prefs, games: [...prefs.games, game] } };
}

export function removeGame(prefs: ActivityPrefs, id: string): ActivityPrefs {
  return { ...prefs, games: prefs.games.filter((game) => game.id !== id) };
}

export function loadActivity(): ActivityPrefs {
  try {
    return readActivity(localStorage.getItem(ACTIVITY_KEY));
  } catch {
    return DEFAULT_ACTIVITY;
  }
}

export function storeActivity(prefs: ActivityPrefs): ActivityPrefs {
  const normalized = normalizeActivity(prefs);
  try {
    localStorage.setItem(ACTIVITY_KEY, JSON.stringify(normalized));
  } catch {
    return normalized;
  }
  return normalized;
}
