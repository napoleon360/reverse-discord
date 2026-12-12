import { get } from "svelte/store";
import * as api from "./apiAll";
import type { DmChannel, Id, Role } from "./api";
import { guildApplications } from "./botsApi";
import { topRolePosition } from "./deferredActions";
import { ADMINISTRATOR, MANAGE_GUILD, grants } from "./permissions";
import type { GatedRole, RoleAuthority, RoleTarget } from "./roleGate";
import { app, describe, guildPermissions, isEveryoneRole } from "./store";
import type { AppState, Attempt } from "./store";

const MANAGED_ROLE_CODE = 40097;
const MANAGED_TTL_MS = 60_000;

const managedCache = new Map<Id, { at: number; roles: Promise<ReadonlySet<Id>> }>();

export function roleAuthority(state: AppState): RoleAuthority {
  const self = state.user?.id ?? null;
  const guild = state.guilds.find((entry) => entry.id === state.activeGuildId);
  const permissions = guildPermissions(state);
  return {
    owner: self !== null && guild?.owner_id === self,
    manages: grants(permissions, MANAGE_GUILD),
    admin: (permissions & ADMINISTRATOR) !== 0,
    permissions,
    top: self === null ? Number.NEGATIVE_INFINITY : topRolePosition(state, self),
  };
}

export function roleTarget(state: AppState, userId: Id): RoleTarget {
  const guild = state.guilds.find((entry) => entry.id === state.activeGuildId);
  return {
    self: state.user?.id === userId,
    owner: guild?.owner_id === userId,
    top: topRolePosition(state, userId),
  };
}

export function gatedRole(role: Role, managed: ReadonlySet<Id>): GatedRole {
  return {
    position: role.position,
    everyone: isEveryoneRole(role),
    managed: managed.has(role.id),
    permissions: role.permissions,
  };
}

export function managedRoles(guildId: Id): Promise<ReadonlySet<Id>> {
  const cached = managedCache.get(guildId);
  if (cached !== undefined && Date.now() - cached.at < MANAGED_TTL_MS) {
    return cached.roles;
  }
  const roles = guildApplications(guildId)
    .then((installs): ReadonlySet<Id> => {
      const ids = new Set<Id>();
      for (const install of installs) {
        if (install.role_id !== undefined && install.role_id !== null) {
          ids.add(install.role_id);
        }
      }
      return ids;
    })
    .catch((): ReadonlySet<Id> => {
      managedCache.delete(guildId);
      return new Set<Id>();
    });
  managedCache.set(guildId, { at: Date.now(), roles });
  return roles;
}

function placeRole(state: AppState, guildId: Id, userId: Id, roleId: Id, held: boolean): AppState {
  if (state.activeGuildId !== guildId) {
    return state;
  }
  const current = (state.memberRoles[userId] ?? []).filter((id) => id !== roleId);
  return { ...state, memberRoles: { ...state.memberRoles, [userId]: held ? [...current, roleId] : current } };
}

function roleRefusal(failure: unknown): string {
  if (failure instanceof api.ApiError) {
    if (failure.code === MANAGED_ROLE_CODE) {
      return "Ce rôle est géré par une application : il ne peut pas être attribué à la main.";
    }
    if (failure.status === 403) {
      return "Modification refusée : ce rôle ou ce membre est au même rang que vous ou au-dessus, le rôle donne une permission que vous n'avez pas, ou vous ne pouvez plus gérer les rôles.";
    }
    if (failure.status === 404) {
      return "Ce membre ou ce rôle n'existe plus.";
    }
    if (failure.status === 429) {
      return "Trop de changements de rôles d'un coup : patientez quelques secondes.";
    }
  }
  if (failure instanceof api.UnreachableError) {
    return "Serveur injoignable : le rôle n'a pas été modifié.";
  }
  return describe(failure);
}

export async function toggleRole(userId: Id, roleId: Id, assigned: boolean): Promise<Attempt<void>> {
  const state = get(app);
  const guildId = state.activeGuildId;
  if (guildId === null) {
    return { ok: false, error: "Ouvrez un serveur pour gérer les rôles." };
  }
  const before = (state.memberRoles[userId] ?? []).includes(roleId);
  app.update((current) => placeRole(current, guildId, userId, roleId, assigned));
  try {
    await api.setMemberRole(guildId, userId, roleId, assigned);
    return { ok: true, value: undefined };
  } catch (failure) {
    app.update((current) => placeRole(current, guildId, userId, roleId, before));
    return { ok: false, error: roleRefusal(failure) };
  }
}

function dmRefusal(failure: unknown): string {
  if (failure instanceof api.ApiError) {
    if (failure.status === 403) {
      return "Cette personne n'accepte pas vos messages privés.";
    }
    if (failure.status === 429) {
      return failure.retryAfter === null
        ? "Trop de messages d'un coup : patientez un instant."
        : `Trop de messages d'un coup : réessayez dans ${failure.retryAfter} s.`;
    }
  }
  if (failure instanceof api.UnreachableError) {
    return "Serveur injoignable : le message n'est pas parti, réessayez.";
  }
  return describe(failure);
}

function adoptChannel(channel: DmChannel): void {
  app.update((state) =>
    state.dms.some((entry) => entry.id === channel.id) ? state : { ...state, dms: [channel, ...state.dms] },
  );
}

export async function sendQuickDm(userId: Id, content: string): Promise<Attempt<Id>> {
  let channel: DmChannel;
  try {
    channel = await api.openDm([userId]);
  } catch (failure) {
    return { ok: false, error: dmRefusal(failure) };
  }
  if (channel.is_encrypted === true) {
    return { ok: false, error: "Cette conversation est chiffrée de bout en bout : ouvrez-la pour écrire." };
  }
  adoptChannel(channel);
  try {
    await api.sendDmMessage(channel.id, content.trim());
  } catch (failure) {
    return { ok: false, error: dmRefusal(failure) };
  }
  return { ok: true, value: channel.id };
}
