export type RoleAuthority = { owner: boolean; manages: boolean; admin: boolean; permissions: number; top: number };

export type RoleTarget = { self: boolean; owner: boolean; top: number };

export type GatedRole = { position: number; everyone: boolean; managed: boolean; permissions: number };

export function canToggleRole(actor: RoleAuthority, target: RoleTarget, role: GatedRole, granting: boolean): boolean {
  if (role.everyone || role.managed) {
    return false;
  }
  if (actor.owner) {
    return true;
  }
  if (!actor.manages || role.position >= actor.top) {
    return false;
  }
  if (granting && !actor.admin && (role.permissions & ~actor.permissions) !== 0) {
    return false;
  }
  if (target.self) {
    return true;
  }
  return !target.owner && target.top < actor.top;
}

export function editsAnyRole(actor: RoleAuthority, target: RoleTarget): boolean {
  if (actor.owner) {
    return true;
  }
  return actor.manages && (target.self || (!target.owner && target.top < actor.top));
}
