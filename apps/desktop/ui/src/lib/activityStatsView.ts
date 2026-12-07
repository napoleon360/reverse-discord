import type { Id } from "./api";

export const STATS_UPDATE_EVENT = "GUILD_ACTIVITY_STATS_UPDATE";
export const STATS_TOP = 10;

export const RANKED_GAMES: ReadonlyArray<{ id: string; name: string; scored: boolean }> = [
  { id: "rcord:connect4", name: "Puissance 4", scored: false },
  { id: "rcord:chess", name: "Échecs", scored: false },
  { id: "rcord:sketch", name: "Sketch & Guess", scored: true },
  { id: "rcord:trivia", name: "Quiz", scored: true },
  { id: "rcord:poker", name: "Poker", scored: true },
  { id: "rcord:codenames", name: "Mots Codés", scored: false },
  { id: "rcord:gartic", name: "Téléphone Arabe Dessiné", scored: false },
  { id: "rcord:petitbac", name: "Petit Bac", scored: true },
];

export type StatsEntry = { userId: Id; gamesPlayed: number; wins: number; bestScore: number | null; rank: number };
export type StatsBoard = { enabled: boolean; gameId: string; entries: StatsEntry[]; you: StatsEntry | null };

function asObject(value: unknown): Record<string, unknown> | null {
  return typeof value === "object" && value !== null && !Array.isArray(value) ? (value as Record<string, unknown>) : null;
}

function parseEntry(value: unknown): StatsEntry | null {
  const raw = asObject(value);
  if (raw === null || typeof raw.user_id !== "string") {
    return null;
  }
  return {
    userId: raw.user_id,
    gamesPlayed: typeof raw.games_played === "number" ? raw.games_played : 0,
    wins: typeof raw.wins === "number" ? raw.wins : 0,
    bestScore: typeof raw.best_score === "number" ? raw.best_score : null,
    rank: typeof raw.rank === "number" ? raw.rank : 0,
  };
}

export function parseBoard(value: unknown): StatsBoard {
  const raw = asObject(value) ?? {};
  return {
    enabled: raw.enabled === true,
    gameId: typeof raw.game_id === "string" ? raw.game_id : "",
    entries: (Array.isArray(raw.entries) ? raw.entries : []).map(parseEntry).filter((entry): entry is StatsEntry => entry !== null),
    you: parseEntry(raw.you),
  };
}

export function rankedGame(activityId: string): boolean {
  return RANKED_GAMES.some((game) => game.id === activityId);
}

export function gameName(activityId: string): string {
  return RANKED_GAMES.find((game) => game.id === activityId)?.name ?? "Jeu";
}

export function scoredGame(activityId: string): boolean {
  return RANKED_GAMES.find((game) => game.id === activityId)?.scored === true;
}

export function winRate(entry: StatsEntry): string {
  if (entry.gamesPlayed === 0) {
    return "0 %";
  }
  return `${Math.round((entry.wins / entry.gamesPlayed) * 100)} %`;
}
