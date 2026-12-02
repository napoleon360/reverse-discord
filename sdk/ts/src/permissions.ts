import { ALL_PERMISSIONS, CHANNEL_SCOPED_PERMISSIONS, Permissions } from "./constants.ts";
import type { ChannelPermissionOverwrite, PermissionOverwrite, Snowflake } from "./types.ts";

export interface MemberAccess {
  guildId: Snowflake;
  userId: Snowflake;
  roleIds: readonly Snowflake[];
  base: number;
}

type AnyOverwrite = PermissionOverwrite | ChannelPermissionOverwrite;

function isRole(overwrite: AnyOverwrite): boolean {
  return overwrite.type === 0 || overwrite.type === "role";
}

function apply(granted: number, allow: number, deny: number): number {
  return ((granted & ~(deny & CHANNEL_SCOPED_PERMISSIONS)) | (allow & CHANNEL_SCOPED_PERMISSIONS)) >>> 0;
}

export function layeredOverwrites(inherited: readonly AnyOverwrite[], own: readonly AnyOverwrite[]): ChannelPermissionOverwrite[] {
  const typed = (overwrite: AnyOverwrite): ChannelPermissionOverwrite => ({
    id: overwrite.id,
    type: isRole(overwrite) ? "role" : "member",
    allow: overwrite.allow,
    deny: overwrite.deny,
  });
  const layered = inherited.map((base) => {
    const specific = own.find((entry) => entry.id === base.id);
    if (specific === undefined) {
      return typed(base);
    }
    return {
      ...typed(specific),
      allow: ((base.allow & ~specific.deny) | specific.allow) >>> 0,
      deny: ((base.deny & ~specific.allow) | specific.deny) >>> 0,
    };
  });
  for (const entry of own) {
    if (!inherited.some((base) => base.id === entry.id)) {
      layered.push(typed(entry));
    }
  }
  return layered;
}

export function channelPermissions(access: MemberAccess, overwrites: readonly AnyOverwrite[]): number {
  if (access.base === 0) {
    return 0;
  }
  if ((access.base & Permissions.ADMINISTRATOR) !== 0) {
    return ALL_PERMISSIONS;
  }
  let granted = access.base;
  const everyone = overwrites.find((overwrite) => isRole(overwrite) && overwrite.id === access.guildId);
  if (everyone !== undefined) {
    granted = apply(granted, everyone.allow, everyone.deny);
  }
  let allow = 0;
  let deny = 0;
  for (const overwrite of overwrites) {
    if (isRole(overwrite) && overwrite.id !== access.guildId && access.roleIds.includes(overwrite.id)) {
      allow |= overwrite.allow;
      deny |= overwrite.deny;
    }
  }
  granted = apply(granted, allow, deny);
  const member = overwrites.find((overwrite) => !isRole(overwrite) && overwrite.id === access.userId);
  if (member !== undefined) {
    granted = apply(granted, member.allow, member.deny);
  }
  return (granted & Permissions.VIEW_CHANNEL) !== 0 ? granted : 0;
}

export function permissionNames(bits: number): string[] {
  return (Object.entries(Permissions) as Array<[string, number]>).filter(([, bit]) => (bits & bit) !== 0).map(([name]) => name);
}
