<script lang="ts" module>
  const OPEN_KEY = "rcord.openFolders";

  function readOpened(): number[] {
    try {
      const parsed: unknown = JSON.parse(localStorage.getItem(OPEN_KEY) ?? "[]");
      return Array.isArray(parsed) ? parsed.filter((id): id is number => typeof id === "number") : [];
    } catch {
      return [];
    }
  }

  let opened = $state<number[]>(readOpened());
</script>

<script lang="ts">
  import type { Guild, GuildFolder, Id } from "../lib/api";
  import { openContextMenu } from "../lib/contextMenu";
  import { avatarPicture, initials } from "../lib/format";
  import { motion } from "../lib/avatarMotion";
  import { folderColor } from "../lib/guildFolderOps";
  import { app, guildBadge } from "../lib/store";
  import Icon from "./Icon.svelte";
  import RailGuild from "./RailGuild.svelte";

  type Target = { kind: "guild"; id: Id } | { kind: "folder"; id: number };

  type Props = {
    folder: GuildFolder;
    guildIds: Id[];
    guilds: Map<Id, Guild>;
    zoneOf: (key: string) => string | null;
    onover: (event: DragEvent, key: string) => void;
    onleave: (key: string) => void;
    ondrop: (event: DragEvent, target: Target) => void;
    ondragstart: (event: DragEvent, item: Target) => void;
    ondragend: () => void;
  };

  let { folder, guildIds, guilds, zoneOf, onover, onleave, ondrop, ondragstart, ondragend }: Props = $props();

  let hovering = $state(false);
  const folderId = $derived(folder.id ?? 0);
  const open = $derived(opened.includes(folderId));
  const key = $derived(`folder-${folderId}`);
  const label = $derived(folder.name ?? guildIds.map((id) => guilds.get(id)?.name ?? "").join(", "));
  const badge = $derived.by(() => {
    let mentions = 0;
    let unread = false;
    for (const id of guildIds) {
      const state = guildBadge($app, id);
      mentions += state.mentions;
      unread ||= state.unread;
    }
    return { mentions, unread };
  });

  function toggle(): void {
    opened = open ? opened.filter((entry) => entry !== folderId) : [...opened, folderId];
    try {
      localStorage.setItem(OPEN_KEY, JSON.stringify(opened));
    } catch {
      return;
    }
  }
</script>

<div class="folder" class:open style:--folder-color={folderColor(folder)} data-testid={`folder-${folderId}`}>
  <span
    class="guild-slot"
    class:unread={badge.unread && !open}
    data-zone={zoneOf(key)}
    role="listitem"
    ondragover={(event) => onover(event, key)}
    ondragleave={() => onleave(key)}
    ondrop={(event) => ondrop(event, { kind: "folder", id: folderId })}
  >
    <span class="pill" aria-hidden="true"></span>
    <button
      type="button"
      class="guild folder-button"
      title={label}
      aria-label={`Dossier ${label}${open ? ", ouvert" : ", fermé"}`}
      aria-expanded={open}
      data-testid={`folder-toggle-${folderId}`}
      draggable="true"
      ondragstart={(event) => ondragstart(event, { kind: "folder", id: folderId })}
      {ondragend}
      onclick={toggle}
      onpointerenter={() => (hovering = true)}
      onpointerleave={() => (hovering = false)}
      oncontextmenu={(event) => openContextMenu(event, { kind: "folder", folderId })}
    >
      {#if open}
        <Icon name="folder" size={22} />
      {:else}
        <span class="mosaic" aria-hidden="true" data-testid="folder-mosaic">
          {#each guildIds.slice(0, 4) as id (id)}
            {@const guild = guilds.get(id)}
            {@const icon = avatarPicture(guild?.icon_url, { motion: $motion, hovering })}
            {#if icon}
              <img src={icon} alt="" loading="lazy" referrerpolicy="no-referrer" draggable="false" />
            {:else}
              <span class="tile" data-initials={initials(guild?.name ?? "")}></span>
            {/if}
          {/each}
        </span>
      {/if}
    </button>
    {#if badge.mentions > 0 && !open}
      <span class="count" aria-hidden="true">{badge.mentions > 99 ? "99+" : badge.mentions}</span>
    {/if}
  </span>
  {#if open}
    {#each guildIds as id (id)}
      {@const guild = guilds.get(id)}
      {#if guild}
        <RailGuild
          {guild}
          zone={zoneOf(`guild-${id}`)}
          onover={(event) => onover(event, `guild-${id}`)}
          onleave={() => onleave(`guild-${id}`)}
          ondrop={(event) => ondrop(event, { kind: "guild", id })}
          ondragstart={(event) => ondragstart(event, { kind: "guild", id })}
          {ondragend}
        />
      {/if}
    {/each}
  {/if}
</div>

