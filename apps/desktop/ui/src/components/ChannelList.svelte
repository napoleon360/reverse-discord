<script lang="ts">
  import type { Channel, ChannelPatch, Id } from "../lib/api";
  import { avatarSource, initials } from "../lib/format";
  import { MANAGE_CHANNELS, grants } from "../lib/permissions";
  import {
    app,
    channelMentions,
    channelSiblings,
    channelUnread,
    editChannel,
    guildPermissions,
    makeInvite,
    moveChannel,
    removeChannel,
    scopeMuted,
    selectChannel,
    sortChannels,
  } from "../lib/store";
  import { joinVoiceChannel, voiceJoining } from "../lib/voiceDock";
  import Icon from "./Icon.svelte";
  import VoiceParticipants from "./VoiceParticipants.svelte";

  type Props = {
    onroles?: () => void;
    onsettings?: () => void;
    onpermissions?: (channelId: Id) => void;
    onnavigate?: () => void;
    onnotifications?: () => void;
    oncreate?: (parentId: Id | null) => void;
  };

  type Section = { category: Channel | null; channels: Channel[] };

  const NO_CATEGORY = "";
  const SILENCED_NOTICE = "Exclu temporairement : impossible de rejoindre un salon vocal.";
  const COPIED_MS = 1600;

  let { onroles, onsettings, onpermissions, onnavigate, onnotifications, oncreate }: Props = $props();

  let busy = $state(false);
  let invite = $state<{ guildId: string; code: string } | null>(null);
  let copied = $state(false);
  let editingId = $state<Id | null>(null);
  let draft = $state<{ name: string; parentId: string }>({ name: "", parentId: NO_CATEGORY });
  let confirmingDelete = $state(false);
  let refusedVoiceId = $state<Id | null>(null);

  const guild = $derived($app.guilds.find((entry) => entry.id === $app.activeGuildId) ?? null);
  const guildIcon = $derived(avatarSource(guild?.icon_url));
  const guildBanner = $derived(avatarSource(guild?.banner_url));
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
  const guildMuted = $derived(guild !== null && scopeMuted($app, "guild", guild.id));

  function kindLabel(channel: Channel): string {
    if (channel.kind === "category") {
      return "la catégorie";
    }
    return channel.kind === "voice" ? "le salon vocal" : "le salon";
  }

  function isActive(channel: Channel): boolean {
    return channel.kind === "voice"
      ? $app.voice.connected && channel.id === $app.voice.channelId
      : channel.id === $app.activeChannelId;
  }

  async function open(channel: Channel): Promise<void> {
    if (channel.kind !== "voice") {
      void selectChannel(channel.id);
      onnavigate?.();
      return;
    }
    refusedVoiceId = null;
    const outcome = await joinVoiceChannel(channel.id);
    if (outcome === "silenced") {
      refusedVoiceId = channel.id;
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

  async function createInvite(): Promise<void> {
    const guildId = $app.activeGuildId;
    if (guildId === null || busy) {
      return;
    }
    busy = true;
    const code = await makeInvite();
    busy = false;
    copied = false;
    invite = code === null ? null : { guildId, code };
  }

  async function copyInvite(): Promise<void> {
    if (inviteCode === null) {
      return;
    }
    try {
      await navigator.clipboard.writeText(inviteCode);
      copied = true;
      setTimeout(() => (copied = false), COPIED_MS);
    } catch {
      copied = false;
    }
  }
</script>

{#snippet editor(channel: Channel)}
  <form class="editor" onsubmit={(event) => void saveEdit(event, channel)}>
    <label>
      Nom
      <input class="ui-field" type="text" bind:value={draft.name} maxlength="64" required />
    </label>
    {#if channel.kind !== "category"}
      <label>
        Catégorie
        <select class="ui-field" bind:value={draft.parentId}>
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
        class="icon-button tonal"
        title="Monter"
        aria-label={`Monter ${kindLabel(channel)} ${channel.name}`}
        disabled={busy || !canMove(channel, -1)}
        onclick={() => void move(channel, -1)}
      >
        <Icon name="arrow-up" size={16} />
      </button>
      <button
        type="button"
        class="icon-button tonal"
        title="Descendre"
        aria-label={`Descendre ${kindLabel(channel)} ${channel.name}`}
        disabled={busy || !canMove(channel, 1)}
        onclick={() => void move(channel, 1)}
      >
        <Icon name="arrow-down" size={16} />
      </button>
      {#if channel.kind !== "category"}
        <button
          type="button"
          class="icon-button tonal"
          title="Permissions"
          aria-label={`Permissions de ${channel.name}`}
          onclick={() => onpermissions?.(channel.id)}
        >
          <Icon name="lock" size={16} />
        </button>
      {/if}
      <button
        type="button"
        class="icon-button warn"
        title={confirmingDelete ? "Confirmer la suppression" : "Supprimer"}
        aria-label={confirmingDelete
          ? `Confirmer la suppression de ${channel.name}`
          : `Supprimer ${kindLabel(channel)} ${channel.name}`}
        disabled={busy}
        onclick={() => void remove(channel)}
      >
        <Icon name={confirmingDelete ? "check" : "trash"} size={16} />
      </button>
      <button type="submit" class="button-primary save" disabled={busy || draft.name.trim() === ""}>
        Enregistrer
      </button>
    </div>
    {#if confirmingDelete}
      <p class="warning" role="alert">
        {channel.kind === "category"
          ? "Les salons de cette catégorie seront conservés, sans catégorie."
          : "Les messages de ce salon seront supprimés définitivement."}
        Cliquez de nouveau pour confirmer.
      </p>
    {/if}
  </form>
{/snippet}

{#snippet gear(channel: Channel)}
  {#if canManage}
    <button
      type="button"
      class="icon-button gear"
      title="Modifier"
      aria-label={`Modifier ${kindLabel(channel)} ${channel.name}`}
      aria-expanded={editingId === channel.id}
      onclick={() => toggleEditor(channel)}
    >
      <Icon name="settings" size={16} />
    </button>
  {/if}
{/snippet}

{#snippet adder(category: Channel | null)}
  {#if canManage}
    <button
      type="button"
      class="icon-button add"
      title="Créer un salon"
      aria-label={category === null ? "Créer un salon ou une catégorie" : `Créer un salon dans ${category.name}`}
      onclick={() => oncreate?.(category?.id ?? null)}
    >
      <Icon name="plus" size={16} />
    </button>
  {/if}
{/snippet}

<nav class="channels" aria-label="Salons du serveur">
  {#if guild}
    <header
      class="guild"
      class:bannered={guildBanner !== null}
      style:background-image={guildBanner === null
        ? undefined
        : `linear-gradient(to bottom, transparent 30%, var(--surface-sidebar)), url("${guildBanner}")`}
      data-testid="guild-banner"
    >
      <div class="identity">
        <span class="guild-badge" class:pictured={guildIcon !== null} aria-hidden="true">
          {#if guildIcon}
            <img src={guildIcon} alt="" loading="lazy" referrerpolicy="no-referrer" />
          {:else}
            <span class="initials" data-initials={initials(guild.name)}></span>
          {/if}
        </span>
        <h2 title={guild.name}>{guild.name}</h2>
      </div>
      <div class="guild-actions">
        <button
          type="button"
          class="icon-button"
          title="Paramètres du serveur"
          aria-label="Paramètres du serveur"
          data-testid="open-guild-settings"
          onclick={() => onsettings?.()}
        >
          <Icon name="settings" size={18} />
        </button>
        <button type="button" class="icon-button" title="Rôles" onclick={() => onroles?.()}>
          <Icon name="shield" size={18} />
          <span class="sr-only">Rôles</span>
        </button>
        <button
          type="button"
          class="icon-button"
          title="Inviter"
          aria-label="Créer une invitation"
          disabled={busy}
          onclick={() => void createInvite()}
        >
          <Icon name="user-plus" size={18} />
        </button>
        <button
          type="button"
          class="icon-button"
          class:silenced={guildMuted}
          title="Notifications du serveur"
          aria-label={guildMuted ? "Notifications du serveur, en sourdine" : "Notifications du serveur"}
          data-testid="open-guild-notifications"
          onclick={() => onnotifications?.()}
        >
          <Icon name={guildMuted ? "bell-off" : "bell"} size={18} />
        </button>
      </div>
    </header>

    <div class="scroller">
      {#if inviteCode}
        <div class="invite" role="status">
          <span class="invite-text">
            <span class="ui-label">Invitation</span>
            <code>{inviteCode}</code>
          </span>
          <button
            type="button"
            class="icon-button"
            title={copied ? "Copié" : "Copier"}
            aria-label="Copier le code d'invitation"
            onclick={() => void copyInvite()}
          >
            <Icon name={copied ? "check" : "copy"} size={16} />
          </button>
          <button
            type="button"
            class="icon-button"
            title="Masquer"
            aria-label="Masquer le code d'invitation"
            onclick={() => (invite = null)}
          >
            <Icon name="close" size={16} />
          </button>
        </div>
      {/if}

      {#each sections as section (section.category?.id ?? NO_CATEGORY)}
        {#if section.category}
          <div class="row category">
            <h3 class="ui-label">{section.category.name}</h3>
            {@render adder(section.category)}
            {@render gear(section.category)}
          </div>
          {#if editingId === section.category.id}
            {@render editor(section.category)}
          {/if}
        {:else if section.channels.length > 0 || canManage}
          <div class="row category">
            <h3 class="ui-label">Salons</h3>
            {@render adder(null)}
          </div>
        {/if}
        <ul>
          {#each section.channels as channel (channel.id)}
            {@const unread = channel.kind === "text" && channelUnread($app, channel.id)}
            {@const mentions = channel.kind === "text" ? channelMentions($app, channel.id) : 0}
            {@const muted = channel.kind === "text" && scopeMuted($app, "channel", channel.id)}
            {@const joining = channel.kind === "voice" && $voiceJoining === channel.id}
            <li>
              <div class="row">
                <button
                  type="button"
                  class="channel"
                  class:active={isActive(channel)}
                  class:unread
                  class:vocal={channel.kind === "voice"}
                  class:joining
                  aria-current={channel.kind === "text" && isActive(channel) ? "page" : undefined}
                  aria-pressed={channel.kind === "voice" ? isActive(channel) : undefined}
                  aria-label={channel.kind === "voice"
                    ? `Salon vocal ${channel.name}`
                    : `Salon ${channel.name}${mentions > 0 ? `, ${mentions} mention${mentions > 1 ? "s" : ""}` : ""}${unread ? ", messages non lus" : ""}${muted ? ", en sourdine" : ""}`}
                  onclick={() => void open(channel)}
                >
                  {#if unread}
                    <span class="unread-dot" aria-hidden="true"></span>
                  {/if}
                  <span class="glyph" aria-hidden="true">
                    <Icon name={channel.kind === "voice" ? "volume" : "hash"} size={16} />
                  </span>
                  <span class="channel-name">{channel.name}</span>
                  {#if joining}
                    <span class="joining-hint" aria-hidden="true">Connexion…</span>
                  {/if}
                  {#if muted}
                    <span class="muted-icon" aria-hidden="true" title="En sourdine" data-testid="channel-muted">
                      <Icon name="bell-off" size={14} />
                    </span>
                  {/if}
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
                {#if refusedVoiceId === channel.id}
                  <p class="notice" role="status">{SILENCED_NOTICE}</p>
                {/if}
                <VoiceParticipants channelId={channel.id} />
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
    </div>
  {:else}
    <p class="empty lone">Créez ou rejoignez un serveur pour commencer.</p>
  {/if}
</nav>

<style>
  .channels {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    background-color: var(--surface-sidebar);
  }
  .guild {
    display: flex;
    flex: none;
    flex-direction: column;
    gap: 6px;
    padding: 10px 12px 8px;
    border-bottom: 1px solid var(--border-subtle);
  }
  .guild.bannered {
    min-height: 96px;
    justify-content: flex-end;
    background-position: center;
    background-size: cover;
  }
  .identity {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
    min-height: 2rem;
  }
  .guild-badge {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 2rem;
    height: 2rem;
    overflow: hidden;
    border-radius: 10px;
    background-color: var(--accent);
    background-image: var(--brand-gradient);
    color: var(--text-on-accent);
    font-size: 0.75rem;
    font-weight: 700;
    box-shadow: 0 4px 12px var(--glow-brand);
  }
  .guild-badge.pictured {
    background-image: none;
  }
  .guild-badge img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .initials::before {
    content: attr(data-initials);
  }
  h2 {
    flex: 1;
    min-width: 0;
    margin: 0;
    overflow: hidden;
    color: var(--text-strong);
    font-size: 0.9375rem;
    font-weight: 700;
    letter-spacing: -0.01em;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .guild-actions {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 2px;
    padding: 2px;
    border: 1px solid var(--border-subtle);
    border-radius: 10px;
    background-color: var(--surface-inset);
  }
  .guild-actions .icon-button {
    flex: 1;
    height: 1.875rem;
  }
  .guild-actions .silenced {
    color: var(--text-warning);
  }
  .scroller {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 2px;
    min-height: 0;
    padding: 8px 8px calc(var(--dock-space, 0px) + 12px);
    overflow-y: auto;
  }
  ul {
    display: flex;
    flex-direction: column;
    gap: 1px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .row {
    position: relative;
    display: flex;
    align-items: center;
    gap: 2px;
    min-width: 0;
  }
  .row.category {
    min-height: 1.75rem;
    margin-top: 10px;
    padding-left: 8px;
  }
  .row.category h3 {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .channel {
    position: relative;
    display: flex;
    flex: 1;
    align-items: center;
    gap: 8px;
    min-width: 0;
    min-height: 2rem;
    padding: 5px 8px;
    border: 0;
    border-radius: var(--radius-md);
    background-color: transparent;
    color: var(--text-faint);
    font-size: 0.875rem;
    font-weight: 500;
    text-align: left;
    cursor: pointer;
    transition:
      background-color var(--transition),
      color var(--transition);
  }
  .channel:hover {
    background-color: var(--bg-hover);
    color: var(--text-normal);
  }
  .channel.active {
    background-color: var(--bg-selected);
    color: var(--text-selected);
  }
  .channel.active::before {
    position: absolute;
    top: 6px;
    bottom: 6px;
    left: 0;
    width: 3px;
    border-radius: 0 3px 3px 0;
    background-image: var(--brand-gradient);
    content: "";
  }
  .channel.vocal.active {
    background-color: var(--bg-success-tint);
    color: var(--text-strong);
  }
  .channel.vocal.active::before {
    background-image: none;
    background-color: var(--emerald);
  }
  .channel.unread {
    color: var(--text-strong);
    font-weight: 600;
  }
  .glyph {
    display: flex;
    flex: none;
  }
  .channel.vocal.active .glyph {
    color: var(--text-success);
  }
  .channel.joining .glyph {
    color: var(--text-warning);
  }
  .channel-name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .joining-hint {
    flex: none;
    color: var(--text-warning);
    font-size: 0.6875rem;
  }
  .unread-dot {
    position: absolute;
    top: 50%;
    left: -5px;
    width: 4px;
    height: 10px;
    border-radius: 0 4px 4px 0;
    background-color: var(--interactive-strong);
    transform: translateY(-50%);
  }
  .muted-icon {
    display: flex;
    flex: none;
    color: var(--text-faint);
  }
  .mention-badge {
    flex: none;
    min-width: 1.125rem;
    padding: 1px 5px;
    border-radius: var(--radius-pill);
    background-color: var(--danger);
    color: var(--text-on-accent);
    font-size: 0.6875rem;
    font-weight: 700;
    line-height: 1.35;
    text-align: center;
    box-sizing: border-box;
  }
  .gear,
  .add {
    width: 1.625rem;
    height: 1.625rem;
    color: var(--text-faint);
  }
  .gear {
    opacity: 0;
  }
  .row:hover .gear,
  .row:focus-within .gear,
  .gear[aria-expanded="true"] {
    opacity: 1;
  }
  .notice {
    margin: 2px 0 4px 30px;
    color: var(--text-warning);
    font-size: 0.75rem;
  }
  .empty {
    padding: 4px 8px;
    color: var(--text-faint);
    font-size: 0.8125rem;
  }
  .empty.lone {
    margin: 0;
    padding: 16px;
  }
  .invite {
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 6px 6px 6px 10px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    background-color: var(--surface-raised);
  }
  .invite-text {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  code {
    overflow: hidden;
    color: var(--text-strong);
    font-family: var(--font-mono);
    font-size: 0.8125rem;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .editor {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin: 4px 0 8px;
    padding: 10px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    background-color: var(--surface-raised);
  }
  .editor label {
    display: flex;
    flex-direction: column;
    gap: 4px;
    color: var(--text-muted);
    font-size: 0.75rem;
    font-weight: 600;
  }
  .editor-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px;
  }
  .save {
    flex: 1;
    min-height: 2rem;
    padding: 0.375rem 0.75rem;
  }
  .warning {
    margin: 0;
    color: var(--text-warning);
    font-size: 0.75rem;
  }
  @media (max-width: 767px) {
    .scroller {
      padding-bottom: 12px;
    }
    .gear {
      opacity: 1;
    }
    .channel,
    .save {
      min-height: 44px;
    }
  }
</style>
