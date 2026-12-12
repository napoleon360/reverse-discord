import type { Id, User } from "./api";
import { displayName } from "./format";
import type { MarkdownContext, MentionLabel } from "./markdown";
import { roleColor } from "./permissions";
import { isEveryoneRole, memberColor } from "./store";
import type { AppState } from "./store";

export function draftContext(state: AppState): MarkdownContext {
  const direct = state.activeGuildId === null;
  const known: User[] = [
    ...(state.user === null ? [] : [state.user]),
    ...state.members,
    ...state.relationships.map((entry) => entry.user),
    ...state.dms.flatMap((channel) => channel.recipients),
  ];
  const users = new Map<Id, MentionLabel>();
  for (const user of known) {
    if (!users.has(user.id)) {
      users.set(user.id, { label: displayName(user), color: direct ? null : memberColor(state, user.id) });
    }
  }
  const roles = new Map<Id, MentionLabel>();
  for (const role of direct ? [] : state.roles) {
    roles.set(role.id, { label: isEveryoneRole(role) ? "everyone" : role.name, color: roleColor(role.color) });
  }
  const channels = new Map<Id, string>(
    state.channels.filter((channel) => channel.kind !== "category").map((channel) => [channel.id, channel.name]),
  );
  const self = state.user?.id ?? null;
  return {
    users,
    roles,
    channels,
    everyone: false,
    selfId: self,
    selfRoleIds: new Set(direct || self === null ? [] : (state.memberRoles[self] ?? [])),
  };
}
