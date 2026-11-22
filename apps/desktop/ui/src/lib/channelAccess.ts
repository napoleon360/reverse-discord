export type OverwriteLike = { channel_id: string; target_id: string; allow: number; deny: number };

export type PlacedChannel = { id: string; parent_id: string | null };

const VIEW = 1;

export function occupancyLabel(present: number, limit: number | undefined): string | null {
  return limit === undefined || limit <= 0 ? null : `${present}/${limit}`;
}

export function channelFull(present: number, limit: number | undefined): boolean {
  return limit !== undefined && limit > 0 && present >= limit;
}

export function layeredOverwrites<T extends OverwriteLike>(
  channelId: string,
  inherited: readonly T[],
  own: readonly T[],
): T[] {
  const layered = inherited.map((base): T => {
    const specific = own.find((entry) => entry.target_id === base.target_id);
    if (specific === undefined) {
      return { ...base, channel_id: channelId };
    }
    return {
      ...specific,
      allow: (base.allow & ~specific.deny) | specific.allow,
      deny: (base.deny & ~specific.allow) | specific.deny,
    };
  });
  const added = own.filter((entry) => !inherited.some((base) => base.target_id === entry.target_id));
  return [...layered, ...added];
}

export function lockedChannelIds(
  guildId: string,
  channels: readonly PlacedChannel[],
  overwrites: readonly OverwriteLike[],
): string[] {
  const everyone = overwrites.filter((entry) => entry.target_id === guildId);
  const of = (channelId: string | null): OverwriteLike[] =>
    channelId === null ? [] : everyone.filter((entry) => entry.channel_id === channelId);
  return channels
    .filter((channel) =>
      layeredOverwrites(channel.id, of(channel.parent_id), of(channel.id)).some(
        (entry) => (entry.deny & VIEW) !== 0,
      ),
    )
    .map((channel) => channel.id);
}
