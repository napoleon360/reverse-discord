import { idSegment, request } from "./api";
import type { Id } from "./api";
import { parseBoard } from "./activityStatsView";
import type { StatsBoard } from "./activityStatsView";

function asObject(value: unknown): Record<string, unknown> | null {
  return typeof value === "object" && value !== null && !Array.isArray(value) ? (value as Record<string, unknown>) : null;
}

export async function fetchBoard(guildId: Id, gameId: string): Promise<StatsBoard> {
  const query = new URLSearchParams({ game_id: gameId });
  return parseBoard(await request<unknown>("GET", `/guilds/${idSegment(guildId)}/activity-stats/board?${query.toString()}`));
}

export async function fetchStatsEnabled(guildId: Id): Promise<boolean> {
  const body = asObject(await request<unknown>("GET", `/guilds/${idSegment(guildId)}/activity-stats`));
  return body?.enabled === true;
}

export async function setStatsEnabled(guildId: Id, enabled: boolean): Promise<boolean> {
  const body = asObject(await request<unknown>("PATCH", `/guilds/${idSegment(guildId)}/activity-stats`, { enabled }));
  return body?.enabled === true;
}

export async function resetStats(guildId: Id, gameId: string | null): Promise<number> {
  const query = gameId === null ? "" : `?${new URLSearchParams({ game_id: gameId }).toString()}`;
  const body = asObject(await request<unknown>("DELETE", `/guilds/${idSegment(guildId)}/activity-stats${query}`));
  return typeof body?.removed === "number" ? body.removed : 0;
}
