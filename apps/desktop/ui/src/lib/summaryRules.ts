import type { Channel, Guild, Id } from "./api";

export function summarizedChannel(channel: Channel | null, guilds: ReadonlyArray<Guild>): boolean {
  return (
    channel !== null &&
    channel.kind === "text" &&
    channel.summaries_disabled !== true &&
    channel.default_spoiler !== true &&
    guilds.some((guild) => guild.id === channel.guild_id && guild.summaries_enabled === true)
  );
}

export function missedAnchor(summarized: boolean, digest: boolean, marker: Id | null): Id | null {
  return summarized && digest && marker !== null && marker !== "0" ? marker : null;
}
