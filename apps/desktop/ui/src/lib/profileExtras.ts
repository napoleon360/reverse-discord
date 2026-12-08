import { idSegment, isId, request } from "./api";
import type { Id, User } from "./api";

export type MutualGuild = { id: Id; name: string; icon_url: string | null };

export type Mutuals = { guilds: MutualGuild[]; friends: User[] };

export type ProfileExtras = {
  note: string;
  mutuals: Mutuals;
  pronouns: string | null;
  connections: unknown[];
  details: unknown;
};

export type OwnProfile = { connections: unknown[]; details: unknown };

type ProfileAnswer = { note?: string | null; details?: { pronouns?: string | null; connections?: unknown } };

function profilePath(userId: Id, guildId: Id | null): string {
  const query = guildId !== null && isId(guildId) ? `?guild_id=${guildId}` : "";
  return `/users/${idSegment(userId)}${query}`;
}

function connectionsOf(profile: ProfileAnswer | null): unknown[] {
  const raw = profile?.details?.connections;
  return Array.isArray(raw) ? raw : [];
}

const NOTHING: Mutuals = { guilds: [], friends: [] };

export async function loadProfileExtras(userId: Id, guildId: Id | null = null): Promise<ProfileExtras> {
  const user = idSegment(userId);
  const [profile, mutuals] = await Promise.all([
    request<ProfileAnswer>("GET", profilePath(userId, guildId)).catch(() => null),
    request<Mutuals>("GET", `/users/${user}/mutuals`).catch(() => NOTHING),
  ]);
  return {
    note: profile?.note ?? "",
    mutuals,
    pronouns: profile?.details?.pronouns ?? null,
    connections: connectionsOf(profile),
    details: profile?.details ?? null,
  };
}

export async function loadOwnProfile(userId: Id, guildId: Id | null = null): Promise<OwnProfile> {
  try {
    const profile = await request<ProfileAnswer>("GET", profilePath(userId, guildId));
    return { connections: connectionsOf(profile), details: profile.details ?? null };
  } catch {
    return { connections: [], details: null };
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
