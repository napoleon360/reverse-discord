import { idSegment, request } from "./api";
import type { Guild, Id } from "./api";
import { discoverQuery, readDiscoverable, readDiscoverableApps } from "./discover";
import type {
  AppDiscoverTab,
  ApplicationDiscovery,
  DiscoverTab,
  DiscoverableApp,
  DiscoverableGuild,
  GuildDiscovery,
} from "./discover";

export type DiscoverJoin = { guild_id: Id; guild: Guild; joined: boolean };

export async function listDiscoverable(tab: DiscoverTab, search: string): Promise<DiscoverableGuild[]> {
  return readDiscoverable(await request<unknown>("GET", `/guilds/discover${discoverQuery(tab, search)}`));
}

export async function listDiscoverableApps(tab: AppDiscoverTab, search: string): Promise<DiscoverableApp[]> {
  return readDiscoverableApps(await request<unknown>("GET", `/applications/discover${discoverQuery(tab, search)}`));
}

export function joinDiscoverable(guildId: Id): Promise<DiscoverJoin> {
  return request<DiscoverJoin>("POST", `/guilds/${idSegment(guildId)}/discover-join`, {});
}

export function guildDiscovery(guildId: Id): Promise<GuildDiscovery> {
  return request<GuildDiscovery>("GET", `/guilds/${idSegment(guildId)}/discovery`);
}

export function saveGuildDiscovery(
  guildId: Id,
  patch: Partial<Omit<GuildDiscovery, "verified">>,
): Promise<GuildDiscovery> {
  return request<GuildDiscovery>("PATCH", `/guilds/${idSegment(guildId)}/discovery`, patch);
}

export function applicationDiscovery(applicationId: Id): Promise<ApplicationDiscovery> {
  return request<ApplicationDiscovery>("GET", `/applications/${idSegment(applicationId)}/discovery`);
}

export function saveApplicationDiscovery(
  applicationId: Id,
  patch: Partial<Omit<ApplicationDiscovery, "verified">>,
): Promise<ApplicationDiscovery> {
  return request<ApplicationDiscovery>("PATCH", `/applications/${idSegment(applicationId)}/discovery`, patch);
}

export function verifyGuild(guildId: Id, verified: boolean): Promise<GuildDiscovery> {
  return request<GuildDiscovery>("PATCH", `/admin/discovery/guilds/${idSegment(guildId)}`, { verified });
}

export function verifyApplication(applicationId: Id, verified: boolean): Promise<ApplicationDiscovery> {
  return request<ApplicationDiscovery>("PATCH", `/admin/discovery/applications/${idSegment(applicationId)}`, {
    verified,
  });
}
