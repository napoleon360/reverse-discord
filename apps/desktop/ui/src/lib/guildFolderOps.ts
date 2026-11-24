import type { GuildFolder, Id } from "./api";

export type DropZone = "before" | "after" | "merge";

export const FOLDER_COLORS: readonly number[] = [
  0x5865f2, 0x3ba55c, 0xfaa61a, 0xed4245, 0xeb459e, 0x9b59b6, 0x1abc9c, 0x747f8d,
];

export const FOLDER_NAME_MAX = 32;

type Slot = { folder: GuildFolder | null; ids: Id[] };

function slotsOf(guildIds: readonly Id[], folders: readonly GuildFolder[]): Slot[] {
  const known = new Set(guildIds);
  const placed = new Set<Id>();
  const slots: Slot[] = [];
  for (const folder of folders) {
    const ids = folder.guild_ids.filter((id) => known.has(id) && !placed.has(id));
    ids.forEach((id) => placed.add(id));
    if (ids.length > 0) {
      slots.push(folder.id === null ? { folder: null, ids: [ids[0]] } : { folder, ids });
    }
  }
  for (const id of guildIds) {
    if (!placed.has(id)) {
      slots.push({ folder: null, ids: [id] });
    }
  }
  return slots;
}

function foldersOf(slots: Slot[]): GuildFolder[] {
  return slots
    .filter((slot) => slot.ids.length > 0)
    .map((slot) =>
      slot.folder === null || slot.folder.id === null
        ? { id: null, guild_ids: slot.ids }
        : { ...slot.folder, guild_ids: slot.ids },
    );
}

export function nextFolderId(folders: readonly GuildFolder[]): number {
  return folders.reduce((highest, folder) => Math.max(highest, folder.id ?? 0), 0) + 1;
}

function take(slots: Slot[], guildId: Id): void {
  for (const slot of slots) {
    const at = slot.ids.indexOf(guildId);
    if (at >= 0) {
      slot.ids.splice(at, 1);
    }
  }
}

function locate(slots: Slot[], guildId: Id): [number, number] {
  for (let index = 0; index < slots.length; index += 1) {
    const at = slots[index].ids.indexOf(guildId);
    if (at >= 0) {
      return [index, at];
    }
  }
  return [-1, -1];
}

export function moveGuild(
  guildIds: readonly Id[],
  folders: readonly GuildFolder[],
  dragged: Id,
  target: Id,
  zone: DropZone,
): GuildFolder[] {
  const slots = slotsOf(guildIds, folders);
  if (dragged === target || !guildIds.includes(dragged)) {
    return foldersOf(slots);
  }
  take(slots, dragged);
  const [index, at] = locate(slots, target);
  if (index < 0) {
    return foldersOf(slots);
  }
  const slot = slots[index];
  if (zone === "merge" && slot.folder === null) {
    slots[index] = {
      folder: { id: nextFolderId(folders), guild_ids: [] },
      ids: [target, dragged],
    };
  } else if (slot.folder !== null) {
    slot.ids.splice(zone === "before" ? at : at + 1, 0, dragged);
  } else {
    slots.splice(zone === "before" ? index : index + 1, 0, { folder: null, ids: [dragged] });
  }
  return foldersOf(slots);
}

export function moveIntoFolder(
  guildIds: readonly Id[],
  folders: readonly GuildFolder[],
  dragged: Id,
  folderId: number,
): GuildFolder[] {
  const slots = slotsOf(guildIds, folders);
  const slot = slots.find((entry) => entry.folder?.id === folderId);
  if (slot === undefined || !guildIds.includes(dragged)) {
    return foldersOf(slots);
  }
  take(slots, dragged);
  slot.ids.push(dragged);
  return foldersOf(slots);
}

export function moveFolder(
  guildIds: readonly Id[],
  folders: readonly GuildFolder[],
  folderId: number,
  target: Id,
  zone: DropZone,
): GuildFolder[] {
  const slots = slotsOf(guildIds, folders);
  const from = slots.findIndex((entry) => entry.folder?.id === folderId);
  if (from < 0 || slots[from].ids.includes(target)) {
    return foldersOf(slots);
  }
  const [moving] = slots.splice(from, 1);
  const [index] = locate(slots, target);
  if (index < 0) {
    slots.push(moving);
  } else {
    slots.splice(zone === "after" ? index + 1 : index, 0, moving);
  }
  return foldersOf(slots);
}

export function placeAround(
  guildIds: readonly Id[],
  folders: readonly GuildFolder[],
  dragged: { kind: "guild"; id: Id } | { kind: "folder"; id: number },
  folderId: number,
  zone: DropZone,
): GuildFolder[] {
  const slots = slotsOf(guildIds, folders);
  if (dragged.kind === "folder" && dragged.id === folderId) {
    return foldersOf(slots);
  }
  let moving: Slot;
  if (dragged.kind === "guild") {
    if (!guildIds.includes(dragged.id)) {
      return foldersOf(slots);
    }
    take(slots, dragged.id);
    moving = { folder: null, ids: [dragged.id] };
  } else {
    const from = slots.findIndex((entry) => entry.folder?.id === dragged.id);
    if (from < 0) {
      return foldersOf(slots);
    }
    [moving] = slots.splice(from, 1);
  }
  const index = slots.findIndex((entry) => entry.folder?.id === folderId);
  if (index < 0) {
    slots.push(moving);
  } else {
    slots.splice(zone === "after" ? index + 1 : index, 0, moving);
  }
  return foldersOf(slots);
}

export type RailItem = { kind: "guild"; id: Id } | { kind: "folder"; id: number };

export function dropped(
  guildIds: readonly Id[],
  folders: readonly GuildFolder[],
  item: RailItem,
  target: RailItem,
  zone: DropZone,
): GuildFolder[] {
  if (target.kind === "folder") {
    return zone === "merge" && item.kind === "guild"
      ? moveIntoFolder(guildIds, folders, item.id, target.id)
      : placeAround(guildIds, folders, item, target.id, zone === "after" ? "after" : "before");
  }
  return item.kind === "guild"
    ? moveGuild(guildIds, folders, item.id, target.id, zone)
    : moveFolder(guildIds, folders, item.id, target.id, zone);
}

export function editFolder(
  folders: readonly GuildFolder[],
  folderId: number,
  name: string,
  color: number | null,
): GuildFolder[] {
  const trimmed = name.trim().slice(0, FOLDER_NAME_MAX);
  return folders.map((folder) => {
    if (folder.id !== folderId) {
      return folder;
    }
    const next: GuildFolder = { id: folder.id, guild_ids: folder.guild_ids };
    if (trimmed !== "") {
      next.name = trimmed;
    }
    if (color !== null) {
      next.color = color;
    }
    return next;
  });
}

export function dissolveFolder(folders: readonly GuildFolder[], folderId: number): GuildFolder[] {
  return folders.flatMap((folder) =>
    folder.id === folderId
      ? folder.guild_ids.map((id): GuildFolder => ({ id: null, guild_ids: [id] }))
      : [folder],
  );
}

export function folderColor(folder: GuildFolder): string {
  const color = folder.color ?? 0x5865f2;
  return `#${color.toString(16).padStart(6, "0")}`;
}

export function folderLabel(folder: GuildFolder, names: (id: Id) => string): string {
  if (folder.name !== undefined && folder.name !== "") {
    return folder.name;
  }
  return folder.guild_ids.map(names).slice(0, 3).join(", ");
}
