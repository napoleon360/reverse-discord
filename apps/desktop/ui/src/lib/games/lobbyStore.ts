import { lobbyPresetsKey, readShelves, withLast, writeShelves } from "./lobbyKit";
import type { LobbyGame, PresetShelves } from "./lobbyKit";

export function loadShelves(userId: string | null): PresetShelves | null {
  if (userId === null) {
    return {};
  }
  try {
    return readShelves(localStorage.getItem(lobbyPresetsKey(userId)));
  } catch {
    return null;
  }
}

export function storeShelves(userId: string | null, shelves: PresetShelves): boolean {
  if (userId === null) {
    return false;
  }
  try {
    localStorage.setItem(lobbyPresetsKey(userId), writeShelves(shelves));
    return true;
  } catch {
    return false;
  }
}

export function rememberLast(userId: string | null, game: LobbyGame, options: Record<string, unknown>): void {
  const shelves = loadShelves(userId);
  if (shelves !== null) {
    storeShelves(userId, withLast(shelves, game, options, Date.now()));
  }
}
