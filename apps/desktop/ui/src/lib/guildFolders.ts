import type { GuildFolder, Id } from "./api";

export type RailEntry =
  | { kind: "guild"; guildId: Id }
  | { kind: "folder"; folder: GuildFolder; guildIds: Id[] };

function folderOf(value: unknown): GuildFolder | null {
  if (typeof value !== "object" || value === null) {
    return null;
  }
  const entry = value as Record<string, unknown>;
  const guilds = Array.isArray(entry.guild_ids)
    ? entry.guild_ids.filter((id): id is Id => typeof id === "string")
    : [];
  if (guilds.length === 0) {
    return null;
  }
  const id = typeof entry.id === "number" && Number.isInteger(entry.id) ? entry.id : null;
  const folder: GuildFolder = { id, guild_ids: guilds };
  if (id !== null && typeof entry.name === "string" && entry.name !== "") {
    folder.name = entry.name;
  }
  if (id !== null && typeof entry.color === "number") {
    folder.color = entry.color;
  }
  return folder;
}

export function readFolders(value: unknown): GuildFolder[] {
  return Array.isArray(value)
    ? value.map(folderOf).filter((folder): folder is GuildFolder => folder !== null)
    : [];
}

export function railEntries(guildIds: readonly Id[], folders: readonly GuildFolder[]): RailEntry[] {
  const known = new Set(guildIds);
  const placed = new Set<Id>();
  const entries: RailEntry[] = [];
  for (const folder of folders) {
    const present = folder.guild_ids.filter((id) => known.has(id) && !placed.has(id));
    present.forEach((id) => placed.add(id));
    if (present.length === 0) {
      continue;
    }
    if (folder.id === null) {
      entries.push({ kind: "guild", guildId: present[0] });
    } else {
      entries.push({ kind: "folder", folder, guildIds: present });
    }
  }
  for (const id of guildIds) {
    if (!placed.has(id)) {
      entries.push({ kind: "guild", guildId: id });
    }
  }
  return entries;
}
