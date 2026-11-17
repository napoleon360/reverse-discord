import type { Channel, ChannelPlacement, Id } from "./api";

export type DropSpot = { parentId: Id | null; index: number };

export type Group = { parentId: Id | null; channels: Channel[] };

function byPosition(left: Channel, right: Channel): number {
  if (left.position !== right.position) {
    return left.position - right.position;
  }
  if (left.id.length !== right.id.length) {
    return left.id.length - right.id.length;
  }
  return left.id < right.id ? -1 : left.id > right.id ? 1 : 0;
}

function categoryIds(channels: Channel[]): Set<Id> {
  return new Set(channels.filter((channel) => channel.kind === "category").map((channel) => channel.id));
}

export function groupOf(channels: Channel[], channel: Channel): Id | null {
  return channel.parent_id !== null && categoryIds(channels).has(channel.parent_id)
    ? channel.parent_id
    : null;
}

export function categoriesOf(channels: Channel[]): Channel[] {
  return channels.filter((channel) => channel.kind === "category").sort(byPosition);
}

export function groups(channels: Channel[]): Group[] {
  const known = categoryIds(channels);
  const placed = channels.filter((channel) => channel.kind !== "category");
  const parentOf = (channel: Channel): Id | null =>
    channel.parent_id !== null && known.has(channel.parent_id) ? channel.parent_id : null;
  return [null, ...categoriesOf(channels).map((category) => category.id)].map((parentId) => ({
    parentId,
    channels: placed.filter((channel) => parentOf(channel) === parentId).sort(byPosition),
  }));
}

function siblings(channels: Channel[], moved: Channel, parentId: Id | null): Channel[] {
  if (moved.kind === "category") {
    return categoriesOf(channels).filter((channel) => channel.id !== moved.id);
  }
  const group = groups(channels).find((entry) => entry.parentId === parentId);
  return (group?.channels ?? []).filter((channel) => channel.id !== moved.id);
}

export function spotOf(channels: Channel[], movedId: Id): DropSpot | null {
  const moved = channels.find((channel) => channel.id === movedId);
  if (moved === undefined) {
    return null;
  }
  if (moved.kind === "category") {
    const index = categoriesOf(channels).findIndex((channel) => channel.id === movedId);
    return { parentId: null, index };
  }
  const parentId = groupOf(channels, moved);
  const group = groups(channels).find((entry) => entry.parentId === parentId);
  return { parentId, index: group?.channels.findIndex((channel) => channel.id === movedId) ?? 0 };
}

export function planMove(channels: Channel[], movedId: Id, spot: DropSpot): ChannelPlacement[] {
  const moved = channels.find((channel) => channel.id === movedId);
  if (moved === undefined) {
    return [];
  }
  const category = moved.kind === "category";
  const parentId = category ? null : spot.parentId;
  if (parentId !== null && !categoryIds(channels).has(parentId)) {
    return [];
  }
  const origin = category ? null : groupOf(channels, moved);
  const target = siblings(channels, moved, parentId);
  const index = Math.max(0, Math.min(spot.index, target.length));
  const ordered = [...target.slice(0, index), moved, ...target.slice(index)];
  const placements: ChannelPlacement[] = [];
  ordered.forEach((channel, position) => {
    const reparented = channel.id === movedId && !category && origin !== parentId;
    if (reparented) {
      placements.push({ id: channel.id, position, parent_id: parentId });
    } else if (channel.position !== position) {
      placements.push({ id: channel.id, position });
    }
  });
  if (!category && origin !== parentId) {
    siblings(channels, moved, origin).forEach((channel, position) => {
      if (channel.position !== position) {
        placements.push({ id: channel.id, position });
      }
    });
  }
  return placements;
}

export function applyPlacements(channels: Channel[], placements: ChannelPlacement[]): Channel[] {
  const planned = new Map(placements.map((placement) => [placement.id, placement]));
  return channels.map((channel) => {
    const placement = planned.get(channel.id);
    if (placement === undefined) {
      return channel;
    }
    return {
      ...channel,
      position: placement.position,
      parent_id: placement.parent_id === undefined ? channel.parent_id : placement.parent_id,
    };
  });
}

export function nudge(channels: Channel[], movedId: Id, direction: -1 | 1): DropSpot | null {
  const moved = channels.find((channel) => channel.id === movedId);
  const spot = spotOf(channels, movedId);
  if (moved === undefined || spot === null) {
    return null;
  }
  if (moved.kind === "category") {
    const index = spot.index + direction;
    return index < 0 || index >= categoriesOf(channels).length ? null : { parentId: null, index };
  }
  const layout = groups(channels);
  const at = layout.findIndex((entry) => entry.parentId === spot.parentId);
  const size = layout[at].channels.length;
  const index = spot.index + direction;
  if (index >= 0 && index < size) {
    return { parentId: spot.parentId, index };
  }
  const next = layout[at + direction];
  if (next === undefined) {
    return null;
  }
  return { parentId: next.parentId, index: direction > 0 ? 0 : next.channels.length };
}
