import { idSegment, request } from "./api";
import type { Guild, Id } from "./api";
import { discoverQuery, readDiscoverable } from "./discover";
import type { DiscoverTab, DiscoverableGuild, GuildDiscovery } from "./discover";

export type DiscoverJoin = { guild_id: Id; guild: Guild; joined: boolean };

export async function listDiscoverable(tab: DiscoverTab, search: string): Promise<DiscoverableGuild[]> {
  return readDiscoverable(await request<unknown>("GET", `/guilds/discover${discoverQuery(tab, search)}`));
}

export function joinDiscoverable(guildId: Id): Promise<DiscoverJoin> {
  return request<DiscoverJoin>("POST", `/guilds/${idSegment(guildId)}/discover-join`, {});
}

export function guildDiscovery(guildId: Id): Promise<GuildDiscovery> {
  return request<GuildDiscovery>("GET", `/guilds/${idSegment(guildId)}/discovery`);
}

export function saveGuildDiscovery(guildId: Id, patch: Partial<GuildDiscovery>): Promise<GuildDiscovery> {
  return request<GuildDiscovery>("PATCH", `/guilds/${idSegment(guildId)}/discovery`, patch);
}
