import { get } from "svelte/store";
import { changeIgnore, request } from "./api";
import type { Id, User } from "./api";
import { LOCAL_SETS_KEY, adoptIgnores, ignores, app, recall, remember } from "./store";

export type IgnoredUser = { user: User; created_at: number };

export function listIgnored(): Promise<IgnoredUser[]> {
  return request<IgnoredUser[]>("GET", "/users/@me/ignores");
}

export function readLocalIgnores(stored: string | null): { ids: Id[]; rest: Record<string, unknown> } {
  try {
    const parsed: unknown = JSON.parse(stored ?? "{}");
    if (typeof parsed !== "object" || parsed === null) {
      return { ids: [], rest: {} };
    }
    const { ignored, ...rest } = parsed as Record<string, unknown>;
    const ids = Array.isArray(ignored)
      ? [...new Set(ignored.filter((id): id is Id => typeof id === "string" && /^\d+$/.test(id)))]
      : [];
    return { ids, rest };
  } catch {
    return { ids: [], rest: {} };
  }
}

export async function adoptLocalIgnores(): Promise<void> {
  const { ids } = readLocalIgnores(recall(LOCAL_SETS_KEY));
  for (const [index, id] of ids.entries()) {
    try {
      if (!ignores(get(app), id)) {
        adoptIgnores(await changeIgnore(id, true));
      }
    } catch (failure) {
      const status = typeof failure === "object" && failure !== null && "status" in failure ? failure.status : 0;
      if (status !== 400 && status !== 403 && status !== 404) {
        return;
      }
    }
    const { rest } = readLocalIgnores(recall(LOCAL_SETS_KEY));
    remember(LOCAL_SETS_KEY, JSON.stringify({ ...rest, ignored: ids.slice(index + 1) }));
  }
}
