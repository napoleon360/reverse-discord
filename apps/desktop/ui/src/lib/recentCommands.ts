import type { Id } from "./api";

export const RECENT_KEPT = 8;
export const RECENT_SHOWN = 3;

function placeOf(userId: Id): string {
  return `rcord.recentCommands.v1:${userId}`;
}

export function recentCommands(userId: Id): Id[] {
  try {
    const kept: unknown = JSON.parse(localStorage.getItem(placeOf(userId)) ?? "[]");
    return Array.isArray(kept) ? kept.filter((entry): entry is Id => typeof entry === "string" && /^\d{1,20}$/.test(entry)).slice(0, RECENT_KEPT) : [];
  } catch {
    return [];
  }
}

export function rememberCommand(userId: Id, commandId: Id): Id[] {
  const next = [commandId, ...recentCommands(userId).filter((entry) => entry !== commandId)].slice(0, RECENT_KEPT);
  try {
    localStorage.setItem(placeOf(userId), JSON.stringify(next));
  } catch {
    return next;
  }
  return next;
}

export function recentAmong<T extends { id: Id }>(listed: readonly T[], recent: readonly Id[]): T[] {
  return recent.flatMap((id) => listed.filter((command) => command.id === id)).slice(0, RECENT_SHOWN);
}
