<script lang="ts">
  import type { Snippet } from "svelte";
  import type { Channel, ChannelKind, ChannelPatch, Id } from "../lib/api";
  import { MANAGE_CHANNELS, grants } from "../lib/permissions";
  import {
    addChannel,
    app,
    channelMentions,
    channelSiblings,
    channelUnread,
    editChannel,
    guildPermissions,
    makeInvite,
    moveChannel,
    removeChannel,
    selectChannel,
    selectVoiceChannel,
    sortChannels,
  } from "../lib/store";

  type Props = {
    participants?: Snippet<[Id]>;
    onroles?: () => void;
    onsettings?: () => void;
    onpermissions?: (channelId: Id) => void;
  };

  type Section = { category: Channel | null; channels: Channel[] };

  const NO_CATEGORY = "";

  let { participants, onroles, onsettings, onpermissions }: Props = $props();

  let name = $state("");
  let kind = $state<ChannelKind>("text");
  let parentId = $state<string>(NO_CATEGORY);
  let busy = $state(false);
  let invite = $state<{ guildId: string; code: string } | null>(null);
  let editingId = $state<Id | null>(null);
  let draft = $state<{ name: string; parentId: string }>({ name: "", parentId: NO_CATEGORY });
  let confirmingDelete = $state(false);

  const guild = $derived($app.guilds.find((entry) => entry.id === $app.activeGuildId) ?? null);
  const categories = $derived(
    sortChannels($app.channels.filter((channel) => channel.kind === "category")),
  );
  const sections = $derived.by((): Section[] => {
    const known = new Set(categories.map((category) => category.id));
    const placed = $app.channels.filter((channel) => channel.kind !== "category");
    const loose = placed.filter(
      (channel) => channel.parent_id === null || !known.has(channel.parent_id),
    );
    const listed: Section[] = [{ category: null, channels: sortChannels(loose) }];
    for (const category of categories) {
      const children = placed.filter((channel) => channel.parent_id === category.id);
      listed.push({ category, channels: sortChannels(children) });
    }
    return listed;
  });
  const inviteCode = $derived(
    invite !== null && invite.guildId === $app.activeGuildId ? invite.code : null,
  );
  const canManage = $derived(grants(guildPermissions($app), MANAGE_CHANNELS));

  function kindLabel(channel: Channel): string {
    if (channel.kind === "category") {
      return "la catégorie";
    }
    return channel.kind === "voice" ? "le salon vocal" : "le salon";
  }

  function isActive(channel: Channel): boolean {
    return channel.kind === "voice"
      ? channel.id === $app.voiceChannelId
      : channel.id === $app.activeChannelId;
  }

  function open(channel: Channel): void {
    if (channel.kind === "voice") {
      selectVoiceChannel(channel.id);
    } else {
      void selectChannel(channel.id);
    }
  }

  function canMove(channel: Channel, direction: -1 | 1): boolean {
    const siblings = channelSiblings($app.channels, channel);
    const index = siblings.findIndex((entry) => entry.id === channel.id);
    const target = index + direction;
    return index >= 0 && target >= 0 && target < siblings.length;
  }

  function toggleEditor(channel: Channel): void {
    confirmingDelete = false;
    if (editingId === channel.id) {
      editingId = null;
      return;
    }
    editingId = channel.id;
    draft = { name: channel.name, parentId: channel.parent_id ?? NO_CATEGORY };
  }

  async function saveEdit(event: SubmitEvent, channel: Channel): Promise<void> {
    event.preventDefault();
    const trimmed = draft.name.trim();
    if (busy || trimmed === "") {
      return;
    }
    const patch: ChannelPatch = {};
    if (trimmed !== channel.name) {
      patch.name = trimmed;
    }
    const wantedParent = draft.parentId === NO_CATEGORY ? null : draft.parentId;
    if (channel.kind !== "category" && wantedParent !== channel.parent_id) {
      patch.parent_id = wantedParent;
    }
    if (patch.name === undefined && patch.parent_id === undefined) {
      editingId = null;
      return;
    }
    busy = true;
    const saved = await editChannel(channel.id, patch);
    busy = false;
    if (saved) {
      editingId = null;
    }
  }

  async function move(channel: Channel, direction: -1 | 1): Promise<void> {
    if (busy) {
      return;
    }
    busy = true;
    await moveChannel(channel.id, direction);
    busy = false;
  }

  async function remove(channel: Channel): Promise<void> {
    if (busy) {
      return;
    }
    if (!confirmingDelete) {
      confirmingDelete = true;
      return;
    }
    busy = true;
    const removed = await removeChannel(channel.id);
    busy = false;
    confirmingDelete = false;
    if (removed) {
      editingId = null;
    }
  }

  async function create(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    const channelName = name.trim();
    if (channelName === "" || busy) {
      return;
    }
    const parent = kind === "category" || parentId === NO_CATEGORY ? null : parentId;
    busy = true;
    const created = await addChannel(channelName, kind, parent);
    busy = false;
    if (created) {
      name = "";
    }
  }

  async function createInvite(): Promise<void> {
    const guildId = $app.activeGuildId;
    if (guildId === null || busy) {
      return;
    }
    busy = true;
    const code = await makeInvite();
    busy = false;
    invite = code === null ? null : { guildId, code };
  }
</script>

{#snippet editor(channel: Channel)}
  <form class="editor" onsubmit={(event) => void saveEdit(event, channel)}>
    <label>
      Nom
      <input type="text" bind:value={draft.name} maxlength="64" required />
    </label>
    {#if channel.kind !== "category"}
      <label>
        Catégorie
        <select bind:value={draft.parentId}>
          <option value={NO_CATEGORY}>Aucune</option>
          {#each categories as category (category.id)}
            <option value={category.id}>{category.name}</option>
          {/each}
        </select>
      </label>
    {/if}
    <div class="editor-actions">
      <button
        type="button"
        class="icon"
        title="Monter"
        aria-label={`Monter ${kindLabel(channel)} ${channel.name}`}
        disabled={busy || !canMove(channel, -1)}
        onclick={() => void move(channel, -1)}
      >
        ↑
      </button>
      <button
        type="button"
        class="icon"
        title="Descendre"
        aria-label={`Descendre ${kindLabel(channel)} ${channel.name}`}
        disabled={busy || !canMove(channel, 1)}
        onclick={() => void move(channel, 1)}
      >
        ↓
      </button>
      <button type="submit" disabled={busy || draft.name.trim() === ""}>Enregistrer</button>
      {#if channel.kind !== "category"}
        <button
          type="button"
          class="secondary"
          aria-label={`Permissions de ${channel.name}`}
          onclick={() => onpermissions?.(channel.id)}
        >
          Permissions
        </button>
      {/if}
      <button type="button" class="danger" disabled={busy} onclick={() => void remove(channel)}>
        {confirmingDelete ? "Confirmer" : "Supprimer"}
      </button>
    </div>
    {#if confirmingDelete}
      <p class="warning" role="alert">
        {channel.kind === "category"
          ? "Les salons de cette catégorie seront conservés, sans catégorie."
          : "Les messages de ce salon seront supprimés définitivement."}
      </p>
    {/if}
  </form>
{/snippet}

{#snippet gear(channel: Channel)}
  {#if canManage}
    <button
      type="button"
      class="gear"
      title="Modifier"
      aria-label={`Modifier ${kindLabel(channel)} ${channel.name}`}
      aria-expanded={editingId === channel.id}
      onclick={() => toggleEditor(channel)}
    >
      ⚙
    </button>
  {/if}
{/snippet}

<nav class="channels">
  {#if guild}
    <header>
      <h2>{guild.name}</h2>
      <span class="header-actions">
        <button
          type="button"
          class="small secondary"
          data-testid="open-guild-settings"
          onclick={() => onsettings?.()}
        >
          Serveur
        </button>
        <button type="button" class="small secondary" onclick={() => onroles?.()}>Rôles</button>
        <button type="button" class="small" disabled={busy} onclick={() => void createInvite()}>
          Inviter
        </button>
      </span>
    </header>
    {#if inviteCode}
      <p class="invite">Code : <code>{inviteCode}</code></p>
    {/if}

    {#each sections as section (section.category?.id ?? NO_CATEGORY)}
      {#if section.category}
        <div class="row category">
          <h3>{section.category.name}</h3>
          {@render gear(section.category)}
        </div>
        {#if editingId === section.category.id}
          {@render editor(section.category)}
        {/if}
      {/if}
      <ul class:nested={section.category !== null}>
        {#each section.channels as channel (channel.id)}
          {@const unread = channel.kind === "text" && channelUnread($app, channel.id)}
          {@const mentions = channel.kind === "text" ? channelMentions($app, channel.id) : 0}
          <li>
            <div class="row">
              <button
                type="button"
                class="channel"
                class:active={isActive(channel)}
                class:unread
                aria-current={channel.kind === "text" && isActive(channel) ? "page" : undefined}
                aria-pressed={channel.kind === "voice" ? isActive(channel) : undefined}
                aria-label={channel.kind === "voice"
                  ? `Salon vocal ${channel.name}`
                  : `Salon ${channel.name}${unread ? ", messages non lus" : ""}${mentions > 0 ? `, ${mentions} mention${mentions > 1 ? "s" : ""}` : ""}`}
                onclick={() => open(channel)}
              >
                {#if unread}
                  <span class="unread-dot" aria-hidden="true"></span>
                {/if}
                <span class="channel-name">
                  {channel.kind === "voice" ? "🔊" : "#"}
                  {channel.name}
                </span>
                {#if mentions > 0}
                  <span class="mention-badge" aria-hidden="true">
                    {mentions > 99 ? "99+" : mentions}
                  </span>
                {/if}
              </button>
              {@render gear(channel)}
            </div>
            {#if editingId === channel.id}
              {@render editor(channel)}
            {/if}
            {#if channel.kind === "voice"}
              {@render participants?.(channel.id)}
            {/if}
          </li>
        {:else}
          {#if section.category}
            <li class="empty">Catégorie vide</li>
          {:else if categories.length === 0}
            <li class="empty">Aucun salon</li>
          {/if}
        {/each}
      </ul>
    {/each}

    {#if canManage}
      <form class="create" onsubmit={create}>
        <label>
          Nouveau salon
          <input type="text" bind:value={name} placeholder="nom-du-salon" maxlength="64" />
        </label>
        <label>
          Type
          <select bind:value={kind}>
            <option value="text">Textuel</option>
            <option value="voice">Vocal</option>
            <option value="category">Catégorie</option>
          </select>
        </label>
        {#if kind !== "category" && categories.length > 0}
          <label>
            Catégorie
            <select bind:value={parentId}>
              <option value={NO_CATEGORY}>Aucune</option>
              {#each categories as category (category.id)}
                <option value={category.id}>{category.name}</option>
              {/each}
            </select>
          </label>
        {/if}
        <button type="submit" disabled={busy || name.trim() === ""}>
          {kind === "category" ? "Créer la catégorie" : "Créer le salon"}
        </button>
      </form>
    {/if}
  {:else if $app.user}
    <p class="empty">Créez ou rejoignez un serveur pour commencer.</p>
  {:else}
    <p class="empty">Connectez-vous pour voir vos salons.</p>
  {/if}
</nav>

<style>
  .channels {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-height: 0;
    padding: 12px;
    background: #2b2d31;
    overflow-y: auto;
  }
  .header-actions {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 4px;
  }
  .small.secondary {
    background: #4e5058;
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  h2 {
    margin: 0;
    font-size: 15px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  h3 {
    flex: 1;
    margin: 0;
    overflow: hidden;
    color: #949ba4;
    font-size: 11px;
    text-overflow: ellipsis;
    text-transform: uppercase;
    white-space: nowrap;
  }
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  ul.nested {
    padding-left: 8px;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 2px;
  }
  .row.category {
    margin-top: 8px;
  }
  .channel {
    position: relative;
    display: flex;
    flex: 1;
    align-items: center;
    gap: 6px;
    min-width: 0;
    padding: 6px 8px;
    border: 0;
    border-radius: 4px;
    background: transparent;
    color: #b5bac1;
    text-align: left;
    cursor: pointer;
  }
  .channel-name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .channel.active {
    background: #404249;
    color: #fff;
  }
  .channel.unread {
    color: #f2f3f5;
    font-weight: 600;
  }
  .unread-dot {
    position: absolute;
    top: 50%;
    left: -4px;
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: #f2f3f5;
    transform: translateY(-50%);
  }
  .mention-badge {
    flex: none;
    min-width: 18px;
    padding: 1px 5px;
    border-radius: 9px;
    background: #f23f43;
    color: #fff;
    font-size: 11px;
    font-weight: 700;
    text-align: center;
  }
  form button.secondary {
    background: #4e5058;
  }
  .gear {
    flex: none;
    width: 24px;
    height: 24px;
    padding: 0;
    border: 0;
    border-radius: 4px;
    background: transparent;
    color: #949ba4;
    cursor: pointer;
  }
  .gear:hover,
  .gear[aria-expanded="true"] {
    background: #404249;
    color: #fff;
  }
  .empty {
    color: #949ba4;
    font-size: 13px;
  }
  .invite {
    margin: 0;
    font-size: 12px;
    word-break: break-all;
  }
  form {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  form.create {
    margin-top: 12px;
  }
  form.editor {
    margin: 4px 0 8px;
    padding: 8px;
    border-radius: 6px;
    background: #232428;
  }
  .editor-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .warning {
    margin: 0;
    color: #fbe2a4;
    font-size: 12px;
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 4px;
    color: #b5bac1;
    font-size: 12px;
  }
  input,
  select {
    padding: 6px;
    border: 0;
    border-radius: 6px;
    background: #383a40;
    color: #f2f3f5;
  }
  form button,
  .small {
    padding: 6px 8px;
    border: 0;
    border-radius: 6px;
    background: #5865f2;
    color: #fff;
    cursor: pointer;
  }
  form button.icon {
    width: 30px;
    background: #4e5058;
  }
  form button.danger {
    background: #da373c;
  }
  form button:disabled,
  .small:disabled {
    opacity: 0.5;
    cursor: default;
  }
</style>
