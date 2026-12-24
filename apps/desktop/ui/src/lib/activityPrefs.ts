export type RegisteredGame = { id: string; name: string; executable: string | null; addedAt: number };

export type ClipDuration = 30 | 45 | 60;
export type ClipQuality = "720p30" | "1080p30" | "1080p60";
export type MomentSensitivity = "low" | "medium" | "high";
export type MomentPause = 30 | 60 | 120 | 300;

export type ClipPrefs = {
  enabled: boolean;
  duration: ClipDuration;
  quality: ClipQuality;
  includeVoice: boolean;
  allowMine: boolean;
  auto: { enabled: boolean; sensitivity: MomentSensitivity; pause: MomentPause };
};

export type MediaFilter = "spotify" | "all";

export type SessionPrefs = {
  enabled: boolean;
  dnd: boolean;
  overlay: boolean;
  lowerSounds: boolean;
  soundVolume: number;
  pushToTalk: boolean;
};

export type WatchedGame = { name: string; executable: string };

export type ActivityPrefs = {
  shareActivity: boolean;
  shareInGuilds: boolean;
  detectGames: boolean;
  detectMedia: boolean;
  mediaFilter: MediaFilter;
  session: SessionPrefs;
  games: RegisteredGame[];
  clips: ClipPrefs;
};

export const ACTIVITY_KEY = "rcord.activity";
export const GAMES_MAX = 50;
export const GAME_NAME_MAX = 64;
export const CLIP_DURATIONS: readonly ClipDuration[] = [30, 45, 60];
export const CLIP_QUALITIES: readonly ClipQuality[] = ["720p30", "1080p30", "1080p60"];
export const MOMENT_SENSITIVITIES: readonly MomentSensitivity[] = ["low", "medium", "high"];
export const MOMENT_PAUSES: readonly MomentPause[] = [30, 60, 120, 300];
export const MEDIA_FILTERS: readonly MediaFilter[] = ["spotify", "all"];
export const SESSION_VOLUME_DEFAULT = 40;

export const GAME_PRESETS: readonly WatchedGame[] = [
  { name: "Apex Legends", executable: "r5apex.exe" },
  { name: "Baldur's Gate 3", executable: "bg3.exe" },
  { name: "Counter-Strike 2", executable: "cs2.exe" },
  { name: "Cyberpunk 2077", executable: "cyberpunk2077.exe" },
  { name: "Dota 2", executable: "dota2.exe" },
  { name: "Elden Ring", executable: "eldenring.exe" },
  { name: "Fortnite", executable: "fortniteclient-win64-shipping.exe" },
  { name: "Genshin Impact", executable: "genshinimpact.exe" },
  { name: "Grand Theft Auto V", executable: "gta5.exe" },
  { name: "Helldivers 2", executable: "helldivers2.exe" },
  { name: "League of Legends", executable: "league of legends.exe" },
  { name: "Minecraft", executable: "minecraft.windows.exe" },
  { name: "Overwatch 2", executable: "overwatch.exe" },
  { name: "Rocket League", executable: "rocketleague.exe" },
  { name: "Stardew Valley", executable: "stardew valley.exe" },
  { name: "The Witcher 3", executable: "witcher3.exe" },
  { name: "VALORANT", executable: "valorant-win64-shipping.exe" },
];

export const DEFAULT_SESSION: SessionPrefs = {
  enabled: false,
  dnd: true,
  overlay: true,
  lowerSounds: true,
  soundVolume: SESSION_VOLUME_DEFAULT,
  pushToTalk: false,
};

export const DEFAULT_ACTIVITY: ActivityPrefs = {
  shareActivity: false,
  shareInGuilds: false,
  detectGames: false,
  detectMedia: false,
  mediaFilter: "spotify",
  session: DEFAULT_SESSION,
  games: [],
  clips: {
    enabled: false,
    duration: 30,
    quality: "720p30",
    includeVoice: true,
    allowMine: false,
    auto: { enabled: false, sensitivity: "medium", pause: 60 },
  },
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

function normalizeSession(value: unknown): SessionPrefs {
  const raw = record(value);
  const volume =
    typeof raw.soundVolume === "number" && Number.isFinite(raw.soundVolume)
      ? Math.min(100, Math.max(0, Math.round(raw.soundVolume)))
      : SESSION_VOLUME_DEFAULT;
  return {
    enabled: raw.enabled === true,
    dnd: raw.dnd !== false,
    overlay: raw.overlay !== false,
    lowerSounds: raw.lowerSounds !== false,
    soundVolume: volume,
    pushToTalk: raw.pushToTalk === true,
  };
}

export function normalizeActivity(value: unknown): ActivityPrefs {
  const raw = record(value);
  const clips = record(raw.clips);
  const auto = record(clips.auto);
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
    detectGames: raw.detectGames === true,
    detectMedia: raw.detectMedia === true,
    mediaFilter: pick(raw.mediaFilter, MEDIA_FILTERS, DEFAULT_ACTIVITY.mediaFilter),
    session: normalizeSession(raw.session),
    games,
    clips: {
      enabled: clips.enabled === true,
      duration: clips.duration === 120 ? 60 : pick(clips.duration, CLIP_DURATIONS, DEFAULT_ACTIVITY.clips.duration),
      quality: pick(clips.quality, CLIP_QUALITIES, DEFAULT_ACTIVITY.clips.quality),
      includeVoice: clips.includeVoice !== false,
      allowMine: clips.allowMine === true,
      auto: {
        enabled: auto.enabled === true,
        sensitivity: pick(auto.sensitivity, MOMENT_SENSITIVITIES, DEFAULT_ACTIVITY.clips.auto.sensitivity),
        pause: pick(auto.pause, MOMENT_PAUSES, DEFAULT_ACTIVITY.clips.auto.pause),
      },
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

export function watchedGames(prefs: ActivityPrefs): WatchedGame[] {
  return prefs.games.flatMap((game) => (game.executable === null ? [] : [{ name: game.name, executable: game.executable }]));
}

export function presetChoices(prefs: ActivityPrefs): WatchedGame[] {
  return GAME_PRESETS.filter((preset) => !prefs.games.some((game) => game.executable === preset.executable));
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

const listeners = new Set<(prefs: ActivityPrefs) => void>();

export function onActivityPrefs(listener: (prefs: ActivityPrefs) => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

export function storeActivity(prefs: ActivityPrefs): ActivityPrefs {
  const normalized = normalizeActivity(prefs);
  try {
    localStorage.setItem(ACTIVITY_KEY, JSON.stringify(normalized));
  } catch {
    listeners.forEach((listener) => listener(normalized));
    return normalized;
  }
  listeners.forEach((listener) => listener(normalized));
  return normalized;
}
