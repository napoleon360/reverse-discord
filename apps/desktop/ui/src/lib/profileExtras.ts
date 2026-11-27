import { idSegment, request } from "./api";
import type { Id, User } from "./api";

export type MutualGuild = { id: Id; name: string; icon_url: string | null };

export type Mutuals = { guilds: MutualGuild[]; friends: User[] };

export type ProfileExtras = { note: string; mutuals: Mutuals; pronouns: string | null };

const NOTHING: Mutuals = { guilds: [], friends: [] };

export async function loadProfileExtras(userId: Id): Promise<ProfileExtras> {
  const user = idSegment(userId);
  const [profile, mutuals] = await Promise.all([
    request<{ note?: string | null; details?: { pronouns?: string | null } }>("GET", `/users/${user}`).catch(
      () => null,
    ),
    request<Mutuals>("GET", `/users/${user}/mutuals`).catch(() => NOTHING),
  ]);
  return { note: profile?.note ?? "", mutuals, pronouns: profile?.details?.pronouns ?? null };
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
