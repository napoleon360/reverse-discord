import { idSegment, request } from "./api";
import type { Id, User } from "./api";

export type MutualGuild = { id: Id; name: string; icon_url: string | null };

export type Mutuals = { guilds: MutualGuild[]; friends: User[] };

export type ProfileExtras = { note: string; mutuals: Mutuals; pronouns: string | null; connections: unknown[] };

type ProfileAnswer = { note?: string | null; details?: { pronouns?: string | null; connections?: unknown } };

function connectionsOf(profile: ProfileAnswer | null): unknown[] {
  const raw = profile?.details?.connections;
  return Array.isArray(raw) ? raw : [];
}

const NOTHING: Mutuals = { guilds: [], friends: [] };

export async function loadProfileExtras(userId: Id): Promise<ProfileExtras> {
  const user = idSegment(userId);
  const [profile, mutuals] = await Promise.all([
    request<ProfileAnswer>("GET", `/users/${user}`).catch(() => null),
    request<Mutuals>("GET", `/users/${user}/mutuals`).catch(() => NOTHING),
  ]);
  return {
    note: profile?.note ?? "",
    mutuals,
    pronouns: profile?.details?.pronouns ?? null,
    connections: connectionsOf(profile),
  };
}

export async function loadProfileConnections(userId: Id): Promise<unknown[]> {
  try {
    return connectionsOf(await request<ProfileAnswer>("GET", `/users/${idSegment(userId)}`));
  } catch {
    return [];
  }
}

export async function saveNote(userId: Id, note: string): Promise<string | null> {
  try {
    const saved = await request<{ note: string | null }>(
      "PUT",
      `/users/${idSegment(userId)}/note`,
      { note },
    );
    return saved.note ?? "";
  } catch {
    return null;
  }
}
