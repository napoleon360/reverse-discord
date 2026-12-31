import type { Channel, Guild, Id } from "./api";

export function summarizedChannel(channel: Channel | null, guilds: ReadonlyArray<Guild>): boolean {
  if (channel === null || channel.kind !== "text" || channel.summaries_disabled === true || channel.default_spoiler === true) {
    return false;
  }
  const guild = guilds.find((entry) => entry.id === channel.guild_id);
  return guild?.summaries_enabled === true && (channel.nsfw !== true || guild.summaries_adult_rooms === true);
}

export function missedAnchor(summarized: boolean, digest: boolean, marker: Id | null): Id | null {
  return summarized && digest && marker !== null && marker !== "0" ? marker : null;
}
