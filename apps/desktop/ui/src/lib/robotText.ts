import { embedMentionIds } from "./botKit";
import { displayName } from "./format";
import type { MarkdownContext, MentionLabel } from "./markdown";
import { rolePaint } from "./permissions";
import { findUser, isEveryoneRole, memberColor } from "./store";
import type { AppState } from "./store";

export function textContext(state: AppState, texts: readonly string[]): MarkdownContext {
  const ids = embedMentionIds(texts);
  const users = new Map<string, MentionLabel>();
  for (const id of ids.users) {
    const user = findUser(state, id);
    users.set(id, {
      label: user === null ? "utilisateur inconnu" : displayName(user, id),
      color: memberColor(state, id),
    });
  }
  const roles = new Map<string, MentionLabel>();
  for (const id of ids.roles) {
    const role = state.roles.find((entry) => entry.id === id);
    roles.set(id, {
      label: role === undefined ? "rôle supprimé" : isEveryoneRole(role) ? "everyone" : role.name,
      color: role === undefined ? null : rolePaint(role),
    });
  }
  const channels = new Map(
    state.channels.filter((channel) => channel.kind !== "category").map((channel) => [channel.id, channel.name]),
  );
  return { users, roles, channels, everyone: false, selfId: null, selfRoleIds: new Set() };
}
