<script lang="ts">
  import type { Id } from "../lib/api";
  import { railEntries } from "../lib/guildFolders";
  import { acceptInvite, addGuild, app, showHome, totalDmUnread, updateSettings } from "../lib/store";
  import Icon from "./Icon.svelte";
  import RailGuild from "./RailGuild.svelte";

  type Item = { kind: "guild"; id: Id } | { kind: "folder"; id: number };
  type Zone = "before" | "after" | "merge";

  let dragged: Item | null = null;
  let hint = $state<{ key: string; zone: Zone } | null>(null);

  const folders = $derived($app.settings.ui.guild_folders ?? []);
  const entries = $derived(railEntries($app.guilds.map((guild) => guild.id), folders));
  const byId = $derived(new Map($app.guilds.map((guild) => [guild.id, guild])));
  const loadFolder = () => import("./RailFolder.svelte");

  function zoneOf(key: string): Zone | null {
    return hint?.key === key ? hint.zone : null;
  }

  function startDrag(event: DragEvent, item: Item): void {
    dragged = item;
    event.dataTransfer?.setData("text/plain", `rcord-${item.kind}`);
    if (event.dataTransfer) {
      event.dataTransfer.effectAllowed = "move";
    }
  }

  function over(event: DragEvent, key: string): void {
    if (dragged === null) {
      return;
    }
    event.preventDefault();
    const box = (event.currentTarget as HTMLElement).getBoundingClientRect();
    const ratio = box.height > 0 ? (event.clientY - box.top) / box.height : 0.5;
    hint = { key, zone: ratio < 0.3 ? "before" : ratio > 0.7 ? "after" : "merge" };
  }

  function leave(key: string): void {
    if (hint?.key === key) {
      hint = null;
    }
  }

  async function drop(event: DragEvent, target: Item): Promise<void> {
    event.preventDefault();
    const item = dragged;
    const zone = hint?.zone ?? "merge";
    endDrag();
    if (item === null) {
      return;
    }
    const { dropped } = await import("../lib/guildFolderOps");
    const next = dropped($app.guilds.map((guild) => guild.id), folders, item, target, zone);
    if (JSON.stringify(next) !== JSON.stringify(folders)) {
      updateSettings({ ui: { guild_folders: next } });
    }
  }

  function endDrag(): void {
    dragged = null;
    hint = null;
  }

  let panelOpen = $state(false);
  let guildName = $state("");
  let inviteCode = $state("");
  let busy = $state(false);
  let addButton = $state<HTMLButtonElement | null>(null);

  function onKey(event: KeyboardEvent): void {
    if (event.key !== "Escape" || !panelOpen) {
      return;
    }
    const inside = document.activeElement?.closest(".servers") !== null;
    panelOpen = false;
    if (inside) {
      addButton?.focus();
    }
  }

  const homeActive = $derived($app.mode === "home");
  const notifications = $derived(
    totalDmUnread($app) + $app.relationships.filter((entry) => entry.kind === "pending_in").length,
  );

  async function create(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    const name = guildName.trim();
    if (name === "" || busy) {
      return;
    }
    busy = true;
    const created = await addGuild(name);
    busy = false;
    if (created) {
      guildName = "";
      panelOpen = false;
    }
  }

  async function join(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    const code = inviteCode.trim();
    if (code === "" || busy) {
      return;
    }
    busy = true;
    const joined = await acceptInvite(code);
    busy = false;
    if (joined) {
      inviteCode = "";
      panelOpen = false;
    }
  }
</script>

<svelte:window onkeydown={onKey} />

<aside class="servers" aria-label="Serveurs">
  <span class="guild-slot" class:active={homeActive}>
    <span class="pill" aria-hidden="true"></span>
    <button
      type="button"
      class="guild home"
      class:active={homeActive}
      title="Accueil : amis et messages privés"
      aria-label={notifications > 0
        ? `Accueil, ${notifications} notification${notifications > 1 ? "s" : ""}`
        : "Accueil : amis et messages privés"}
      aria-pressed={homeActive}
      onclick={showHome}
    >
      <Icon name="message" size={22} />
    </button>
    {#if notifications > 0}
      <span class="count" aria-hidden="true">{notifications > 99 ? "99+" : notifications}</span>
    {/if}
  </span>
  <span class="separator" aria-hidden="true"></span>

  <div class="guilds" role="list">
    {#each entries as entry (entry.kind === "guild" ? entry.guildId : `folder-${entry.folder.id}`)}
      {#if entry.kind === "guild"}
        {@const guild = byId.get(entry.guildId)}
        {#if guild}
          <RailGuild
            {guild}
            zone={zoneOf(`guild-${guild.id}`)}
            onover={(event) => over(event, `guild-${guild.id}`)}
            onleave={() => leave(`guild-${guild.id}`)}
            ondrop={(event) => void drop(event, { kind: "guild", id: guild.id })}
            ondragstart={(event) => startDrag(event, { kind: "guild", id: guild.id })}
            ondragend={endDrag}
          />
        {/if}
      {:else}
        {#await loadFolder() then loaded}
          <loaded.default
            folder={entry.folder}
            guildIds={entry.guildIds}
            guilds={byId}
            {zoneOf}
            onover={over}
            onleave={leave}
            ondrop={(event: DragEvent, target: Item) => void drop(event, target)}
            ondragstart={startDrag}
            ondragend={endDrag}
          />
        {/await}
      {/if}
    {/each}

    <span class="guild-slot">
      <button
        type="button"
        class="guild add"
        title="Créer ou rejoindre un serveur"
        aria-label="Créer ou rejoindre un serveur"
        aria-expanded={panelOpen}
        aria-controls={panelOpen ? "server-panel" : undefined}
        bind:this={addButton}
        onclick={() => (panelOpen = !panelOpen)}
      >
        <Icon name="plus" size={22} />
      </button>
    </span>
  </div>

  {#if panelOpen}
    <div class="panel ui-glass" id="server-panel">
      <form onsubmit={create}>
        <label>
          Nouveau serveur
          <input class="ui-field" type="text" bind:value={guildName} placeholder="Nom du serveur" maxlength="64" />
        </label>
        <button type="submit" class="button-primary" disabled={busy || guildName.trim() === ""}>Créer</button>
      </form>
      <span class="or" aria-hidden="true"></span>
      <form onsubmit={join}>
        <label>
          Rejoindre un serveur
          <input
            class="ui-field"
            type="text"
            bind:value={inviteCode}
            placeholder="Lien d'invitation ou code"
            autocomplete="off"
            data-testid="join-invite-input"
          />
        </label>
        <button
          type="submit"
          class="button-quiet"
          disabled={busy || inviteCode.trim() === ""}
          data-testid="join-invite-submit"
        >
          Rejoindre
        </button>
      </form>
    </div>
  {/if}
</aside>

<style>
  .servers {
    position: relative;
    z-index: 5;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    box-sizing: border-box;
    width: var(--rail-width);
    min-height: 0;
    padding: 12px 0 0;
    background-color: var(--surface-rail);
  }
  .guilds {
    display: flex;
    flex: 1;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    box-sizing: border-box;
    width: 100%;
    min-height: 0;
    padding: 4px 0 12px;
    overflow-y: auto;
    scrollbar-width: none;
  }
  .servers :global(.guild-slot) {
    position: relative;
    display: flex;
    flex: none;
    justify-content: center;
    width: 100%;
  }
  .servers :global(.pill) {
    position: absolute;
    top: 50%;
    left: 0;
    width: 4px;
    height: 0;
    border-radius: 0 4px 4px 0;
    background-color: var(--interactive-strong);
    opacity: 0;
    transform: translateY(-50%);
    transition:
      height var(--transition),
      opacity var(--transition);
  }
  .servers :global(.guild-slot.unread .pill) {
    height: 8px;
    opacity: 1;
  }
  .servers :global(.guild-slot:hover .pill) {
    height: 20px;
    opacity: 1;
  }
  .servers :global(.guild-slot.active .pill) {
    height: 34px;
    background-image: var(--brand-gradient);
    opacity: 1;
  }
  .servers :global(.guild) {
    position: relative;
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 46px;
    height: 46px;
    padding: 0;
    border: 0;
    border-radius: 23px;
    background-color: var(--surface-raised);
    color: var(--text-normal);
    font-size: 0.875rem;
    font-weight: 700;
    cursor: pointer;
    transition:
      border-radius var(--transition),
      background-color var(--transition),
      color var(--transition),
      box-shadow var(--transition),
      transform var(--transition);
  }
  .servers :global(.guild:hover) {
    border-radius: 15px;
    background-color: var(--accent);
    color: var(--text-on-accent);
  }
  .servers :global(.guild:active) {
    transform: translateY(1px);
  }
  .servers :global(.guild.active) {
    border-radius: 15px;
    background-color: var(--accent);
    background-image: var(--brand-gradient);
    color: var(--text-on-accent);
    box-shadow:
      0 0 0 2px var(--surface-rail),
      0 0 0 4px var(--brand),
      0 6px 16px var(--glow-brand);
  }
  .servers :global(.guild.pictured) {
    overflow: hidden;
    background-image: none;
  }
  .servers :global(.guild img) {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .servers :global(.initials::before) {
    content: attr(data-initials);
  }
  .servers :global(.guild.add) {
    border: 1px dashed var(--border-strong);
    background-color: transparent;
    color: var(--text-success);
  }
  .servers :global(.guild.add:hover),
  .servers :global(.guild.add[aria-expanded="true"]) {
    border-color: transparent;
    border-radius: 15px;
    background-color: var(--success);
    color: var(--text-on-accent);
  }
  .servers :global(.count) {
    position: absolute;
    right: 8px;
    bottom: -3px;
    min-width: 1.125rem;
    padding: 1px 4px;
    border: 2px solid var(--surface-rail);
    border-radius: var(--radius-pill);
    background-color: var(--danger);
    color: var(--text-on-accent);
    font-size: 0.6875rem;
    font-weight: 700;
    line-height: 1.25;
    text-align: center;
    box-sizing: border-box;
    pointer-events: none;
  }
  .servers :global(.muted-flag) {
    position: absolute;
    top: -3px;
    right: 8px;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 18px;
    height: 18px;
    border: 2px solid var(--surface-rail);
    border-radius: 50%;
    background-color: var(--surface-raised);
    color: var(--text-muted);
    box-sizing: border-box;
    pointer-events: none;
  }
  .servers :global(.guild-slot[data-zone="before"]::before),
  .servers :global(.guild-slot[data-zone="after"]::after) {
    position: absolute;
    left: 12px;
    right: 12px;
    height: 3px;
    border-radius: 2px;
    background-color: var(--brand);
    content: "";
  }
  .servers :global(.guild-slot[data-zone="before"]::before) {
    top: -6px;
  }
  .servers :global(.guild-slot[data-zone="after"]::after) {
    bottom: -6px;
  }
  .servers :global(.guild-slot[data-zone="merge"] .guild) {
    border-radius: 15px;
    box-shadow: 0 0 0 3px var(--brand);
  }
  .servers :global(.folder) {
    display: flex;
    flex: none;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    width: 100%;
  }
  .servers :global(.folder.open) {
    width: 54px;
    padding-bottom: 6px;
    border-radius: 16px;
    background-color: color-mix(in srgb, var(--folder-color) 22%, transparent);
  }
  .servers :global(.folder.open .guild-slot .pill) {
    left: -4px;
  }
  .servers :global(.guild.folder-button) {
    background-color: color-mix(in srgb, var(--folder-color) 30%, var(--surface-raised));
    color: var(--folder-color);
  }
  .servers :global(.folder.open .guild.folder-button) {
    background-color: transparent;
  }
  .servers :global(.mosaic) {
    display: grid;
    grid-template-columns: repeat(2, 16px);
    grid-auto-rows: 16px;
    gap: 3px;
  }
  .servers :global(.mosaic img),
  .servers :global(.mosaic .tile) {
    width: 16px;
    height: 16px;
    border-radius: 50%;
    object-fit: cover;
    background-color: var(--surface-rail);
  }
  .servers :global(.mosaic .tile::before) {
    display: block;
    color: var(--text-normal);
    font-size: 0.4375rem;
    line-height: 16px;
    text-align: center;
    content: attr(data-initials);
  }
  .separator {
    flex: none;
    width: 32px;
    height: 2px;
    border-radius: 1px;
    background-image: linear-gradient(90deg, transparent, var(--border-strong), transparent);
  }
  .panel {
    position: absolute;
    top: 8px;
    left: calc(var(--rail-width) + 4px);
    z-index: 10;
    display: flex;
    flex-direction: column;
    gap: 12px;
    box-sizing: border-box;
    width: 236px;
    padding: 14px;
    border-radius: var(--radius-lg);
    box-shadow: var(--shadow-lg);
  }
  form {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 6px;
    color: var(--text-muted);
    font-size: 0.75rem;
    font-weight: 600;
  }
  .or {
    height: 1px;
    background-color: var(--border-muted);
  }
  @media (max-width: 767px) {
    .panel {
      width: min(236px, calc(100vw - var(--rail-width) - 60px));
    }
  }
</style>
