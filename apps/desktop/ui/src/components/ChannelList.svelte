<script lang="ts">
  import { tick } from "svelte";
  import type { Channel, ChannelKind, ChannelPatch, Id } from "../lib/api";
  import { formatElapsed, occupancyStart } from "../lib/audioPrefs";
  import { channelFull, occupancyLabel } from "../lib/channelAccess";
  import { openContextMenu, uiIntent } from "../lib/contextMenu";
  import { HIDE_MUTED_KEY, channelShown, readHideMuted, withHideMuted } from "../lib/channelFilter";
  import type { GuildMenuAction } from "../lib/channelFilter";
  import { dismissable } from "../lib/dismiss";
  import {
    applyPlacements,
    categoriesOf,
    groups,
    nudge,
    planMove,
    spotOf,
  } from "../lib/channelLayout";
  import type { DropSpot } from "../lib/channelLayout";
  import { avatarSource, initials } from "../lib/format";
  import { eventCounts, eventsModal } from "../lib/panels";
  import { MANAGE_CHANNELS, MANAGE_GUILD, grants } from "../lib/permissions";
  import {
    app,
    arrangeChannels,
    channelMentions,
    channelSiblings,
    channelUnread,
    editChannel,
    guildPermissions,
    isGuildOwner,
    leaveGuild,
    moderateVoice,
    moveChannel,
    removeChannel,
    scopeMuted,
    selectChannel,
    sortChannels,
  } from "../lib/store";
  import { joinVoiceChannel, voiceJoining } from "../lib/voiceDock";
  import Icon from "./Icon.svelte";

  type Props = {
    onsettings?: (section: "overview" | "profile") => void;
    onpermissions?: (channelId: Id) => void;
    onnavigate?: () => void;
    onnotifications?: () => void;
    onprivacy?: () => void;
    oncreate?: (parentId: Id | null, kind: ChannelKind) => void;
    oninvite?: () => void;
  };

  type Section = { category: Channel | null; channels: Channel[] };

  const NO_CATEGORY = "";
  const SILENCED_NOTICE = "Exclu temporairement : impossible de rejoindre un salon vocal.";
  const COPIED_MS = 1600;
  const TICK_MS = 1000;

  const loadMenu = () => import("./GuildMenu.svelte");

  let { onsettings, onpermissions, onnavigate, onnotifications, onprivacy, oncreate, oninvite }: Props =
    $props();

  let busy = $state(false);
  let editingId = $state<Id | null>(null);
  let draft = $state<{ name: string; parentId: string }>({ name: "", parentId: NO_CATEGORY });
  let confirmingDelete = $state(false);
  let refusedVoiceId = $state<Id | null>(null);
  let dragId = $state<Id | null>(null);
  let mark = $state<{ id: string; after: boolean } | null>(null);
  let grabbed = $state<Id | null>(null);
  let preview = $state<Channel[] | null>(null);
  let announcement = $state("");
  let menuOpen = $state(false);
  let menuToggle = $state<HTMLButtonElement | null>(null);
  let idCopied = $state(false);
  let hiddenGuilds = $state<string[]>(readStoredHidden());
  let now = $state(Date.now());
  let moving = false;

  const layout = $derived(preview ?? $app.channels);
  const guild = $derived($app.guilds.find((entry) => entry.id === $app.activeGuildId) ?? null);
  const guildIcon = $derived(avatarSource(guild?.icon_url));
  const guildBanner = $derived(avatarSource(guild?.banner_url));
  const categories = $derived(
    sortChannels(layout.filter((channel) => channel.kind === "category")),
  );
  const sections = $derived.by((): Section[] => {
    const known = new Set(categories.map((category) => category.id));
    const placed = layout.filter((channel) => channel.kind !== "category");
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
  const canManage = $derived(grants(guildPermissions($app), MANAGE_CHANNELS));
  const canEvents = $derived(grants(guildPermissions($app), MANAGE_GUILD));
  const eventCount = $derived(guild === null ? 0 : ($eventCounts[guild.id] ?? 0));

  $effect(() => {
    const guildId = guild?.id;
    if (guildId !== undefined) {
      void import("../lib/guildEvents")
        .then((loaded) => loaded.watchGuildEvents(guildId))
        .catch(() => undefined);
    }
  });
  const guildMuted = $derived(guild !== null && scopeMuted($app, "guild", guild.id));
  const hideMuted = $derived(guild !== null && hiddenGuilds.includes(guild.id));
  const presences = $derived(Object.values($app.voiceStates));
  const ticking = $derived(
    $app.channels.some((channel) => channel.kind === "voice" && occupancyStart(presences, channel.id) !== null),
  );

  function readStoredHidden(): string[] {
    try {
      return readHideMuted(localStorage.getItem(HIDE_MUTED_KEY));
    } catch {
      return [];
    }
  }

  function toggleHideMuted(): void {
    if (guild === null) {
      return;
    }
    hiddenGuilds = withHideMuted(hiddenGuilds, guild.id, !hideMuted);
    try {
      localStorage.setItem(HIDE_MUTED_KEY, JSON.stringify(hiddenGuilds));
    } catch {
      return;
    }
  }

  function elapsed(channelId: Id): string | null {
    const start = occupancyStart(presences, channelId);
    return start === null ? null : formatElapsed((now - start) / 1000);
  }

  function closeMenu(): void {
    const inside = document.activeElement?.closest('[data-testid="guild-menu"]') !== null;
    menuOpen = false;
    if (inside) {
      menuToggle?.focus();
    }
  }

  async function copyGuildId(): Promise<void> {
    if (guild === null) {
      return;
    }
    try {
      await navigator.clipboard.writeText(guild.id);
      idCopied = true;
      setTimeout(() => (idCopied = false), COPIED_MS);
    } catch {
      idCopied = false;
    }
  }

  function onMenuAction(action: GuildMenuAction): void {
    if (action === "hide-muted") {
      toggleHideMuted();
      return;
    }
    if (action === "copy-id") {
      void copyGuildId();
      return;
    }
    closeMenu();
    if (action === "invite") {
      oninvite?.();
    } else if (action === "settings") {
      onsettings?.("overview");
    } else if (action === "create-channel") {
      oncreate?.(null, "text");
    } else if (action === "create-category") {
      oncreate?.(null, "category");
    } else if (action === "create-event") {
      if (guild !== null) {
        eventsModal.set({ guildId: guild.id, create: true });
      }
    } else if (action === "notifications") {
      onnotifications?.();
    } else if (action === "privacy") {
      onprivacy?.();
    } else if (action === "profile") {
      onsettings?.("profile");
    } else {
      void leaveGuild();
    }
  }

  $effect(() => {
    if (guild === null) {
      menuOpen = false;
    }
  });

  $effect(() => {
    if (!ticking) {
      return;
    }
    now = Date.now();
    const timer = setInterval(() => (now = Date.now()), TICK_MS);
    return () => clearInterval(timer);
  });

  function kindLabel(channel: Channel): string {
    if (channel.kind === "category") {
      return "la catégorie";
    }
    return channel.stage ? "la conférence" : channel.kind === "voice" ? "le salon vocal" : "le salon";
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

  function place(channels: Channel[], channelId: Id): string {
    const spot = spotOf(channels, channelId);
    const moved = channels.find((entry) => entry.id === channelId);
    if (spot === null || moved === undefined) {
      return "";
    }
    if (moved.kind === "category") {
      return `position ${spot.index + 1} sur ${categoriesOf(channels).length} parmi les catégories`;
    }
    const group = groups(channels).find((entry) => entry.parentId === spot.parentId);
    const name =
      spot.parentId === null
        ? "Salons"
        : (channels.find((entry) => entry.id === spot.parentId)?.name ?? "catégorie");
    return `position ${spot.index + 1} sur ${group?.channels.length ?? 1} dans ${name}`;
  }

  async function commit(channelId: Id, spot: DropSpot): Promise<boolean> {
    const placements = planMove($app.channels, channelId, spot);
    if (placements.length === 0) {
      return true;
    }
    busy = true;
    const done = await arrangeChannels(placements);
    busy = false;
    return done;
  }

  function dropSpot(target: Channel | null, parentId: Id | null, after: boolean): DropSpot | null {
    const moved = $app.channels.find((entry) => entry.id === dragId);
    if (moved === undefined) {
      return null;
    }
    if (moved.kind === "category") {
      if (target === null || target.kind !== "category") {
        return null;
      }
      const others = categoriesOf($app.channels).filter((entry) => entry.id !== moved.id);
      const index = others.findIndex((entry) => entry.id === target.id);
      return index < 0 ? null : { parentId: null, index: index + Number(after) };
    }
    if (target === null || target.kind === "category") {
      return { parentId: target?.id ?? null, index: 0 };
    }
    const group = groups($app.channels).find((entry) => entry.parentId === parentId);
    const others = (group?.channels ?? []).filter((entry) => entry.id !== moved.id);
    const index = others.findIndex((entry) => entry.id === target.id);
    return index < 0 ? null : { parentId, index: index + Number(after) };
  }

  function below(event: DragEvent): boolean {
    const element = event.currentTarget as HTMLElement;
    const box = (element.querySelector(":scope > .row") ?? element).getBoundingClientRect();
    return event.clientY > box.top + box.height / 2;
  }

  const MEMBER_DRAG = "application/x-rcord-voice-member";
  let memberMark = $state<Id | null>(null);

  function memberOver(event: DragEvent, channel: Channel): boolean {
    if (!event.dataTransfer?.types.includes(MEMBER_DRAG)) {
      return false;
    }
    if (channel.kind === "voice") {
      event.preventDefault();
      event.dataTransfer.dropEffect = "move";
      memberMark = channel.id;
    }
    return true;
  }

  function memberDrop(event: DragEvent, channel: Channel): boolean {
    const userId = event.dataTransfer?.getData(MEMBER_DRAG) ?? "";
    memberMark = null;
    if (userId === "") {
      return false;
    }
    event.preventDefault();
    if (channel.kind === "voice" && $app.voiceStates[userId]?.channelId !== channel.id) {
      void moderateVoice(userId, { channel_id: channel.id });
    }
    return true;
  }

  function dragStart(event: DragEvent, channel: Channel): void {
    const origin = event.target instanceof Element ? event.target : null;
    if (!canManage || busy || grabbed !== null || origin?.closest(".row, .category") === null) {
      event.preventDefault();
      return;
    }
    dragId = channel.id;
    event.dataTransfer?.setData("text/plain", channel.id);
    if (event.dataTransfer !== null) {
      event.dataTransfer.effectAllowed = "move";
    }
  }

  function dragOver(event: DragEvent, target: Channel | null, parentId: Id | null): void {
    if (dragId === null) {
      return;
    }
    const after = below(event);
    if (dropSpot(target, parentId, after) === null) {
      return;
    }
    event.preventDefault();
    if (event.dataTransfer !== null) {
      event.dataTransfer.dropEffect = "move";
    }
    const id = target?.id ?? NO_CATEGORY;
    if (mark?.id !== id || mark.after !== after) {
      mark = { id, after };
    }
  }

  function endDrag(): void {
    dragId = null;
    mark = null;
  }

  async function dropOn(event: DragEvent, target: Channel | null, parentId: Id | null): Promise<void> {
    const moved = dragId;
    const spot = dropSpot(target, parentId, below(event));
    endDrag();
    if (moved === null || spot === null) {
      return;
    }
    event.preventDefault();
    if (await commit(moved, spot)) {
      announcement = `Déplacé : ${place($app.channels, moved)}.`;
    }
  }

  async function refocus(channelId: Id): Promise<void> {
    await tick();
    document.querySelector<HTMLButtonElement>(`[data-grip="${channelId}"]`)?.focus();
    moving = false;
  }

  function grab(channel: Channel): void {
    grabbed = channel.id;
    preview = $app.channels;
    announcement = `${channel.name} saisi, ${place($app.channels, channel.id)}. Flèches haut et bas pour déplacer, Espace pour déposer, Échap pour annuler.`;
  }

  async function release(channel: Channel, keep: boolean): Promise<void> {
    const arranged = preview;
    grabbed = null;
    preview = null;
    if (!keep || arranged === null) {
      announcement = `Déplacement de ${channel.name} annulé.`;
      return;
    }
    const spot = spotOf(arranged, channel.id);
    const done = spot === null || (await commit(channel.id, spot));
    announcement = done
      ? `${channel.name} déposé, ${place($app.channels, channel.id)}.`
      : `Déplacement de ${channel.name} refusé.`;
    moving = true;
    void refocus(channel.id);
  }

  function toggleGrab(channel: Channel): void {
    if (grabbed === channel.id) {
      void release(channel, true);
    } else if (grabbed === null && !busy) {
      grab(channel);
    }
  }

  function gripKey(event: KeyboardEvent, channel: Channel): void {
    if (grabbed !== channel.id) {
      return;
    }
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      void release(channel, false);
    } else if (event.key === "ArrowUp" || event.key === "ArrowDown") {
      event.preventDefault();
      const current = preview ?? $app.channels;
      const spot = nudge(current, channel.id, event.key === "ArrowUp" ? -1 : 1);
      if (spot === null) {
        announcement = `${channel.name} ne peut pas aller plus loin.`;
        return;
      }
      moving = true;
      preview = applyPlacements(current, planMove(current, channel.id, spot));
      announcement = `${channel.name}, ${place(preview, channel.id)}.`;
      void refocus(channel.id);
    }
  }

  function gripBlur(channel: Channel): void {
    if (grabbed === channel.id && !moving) {
      void release(channel, false);
    }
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
        {#await import("./RcordSelect.svelte") then picker}
          <picker.default
            testid="channel-draft-parent"
            bind:value={draft.parentId}
            options={[
              { value: NO_CATEGORY, label: "Aucune" },
              ...categories.map((category) => ({ value: category.id as string, label: category.name })),
            ]}
          />
        {/await}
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
          title={channel.kind === "voice" ? "Limite d'utilisateurs" : "Sujet et mode lent"}
          aria-label={`Réglages avancés de ${channel.name}`}
          data-testid="channel-advanced"
          onclick={() => uiIntent.set({ kind: "channel-edit", channelId: channel.id })}
        >
          <Icon name="sliders" size={16} />
        </button>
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

{#snippet grip(channel: Channel)}
  {#if canManage}
    <button
      type="button"
      class="icon-button grip"
      title="Glisser pour déplacer"
      aria-label={`Déplacer ${kindLabel(channel)} ${channel.name}`}
      aria-describedby="channel-drag-help"
      aria-pressed={grabbed === channel.id}
      data-grip={channel.id}
      disabled={busy && grabbed !== channel.id}
      onkeydown={(event) => gripKey(event, channel)}
      onclick={() => toggleGrab(channel)}
      onblur={() => gripBlur(channel)}
    >
      <Icon name="grip" size={14} />
    </button>
  {/if}
{/snippet}

{#snippet gear(channel: Channel)}
  {#if canManage}
    <button
      type="button"
      class="icon-button gear"
      title={channel.kind === "category" ? "Modifier la catégorie" : "Modifier le salon"}
      aria-label={`Modifier ${kindLabel(channel)} ${channel.name}`}
      aria-expanded={editingId === channel.id}
      data-testid="channel-edit"
      onclick={() => toggleEditor(channel)}
    >
      <Icon name="settings" size={16} />
    </button>
  {/if}
{/snippet}

{#snippet inviter(channel: Channel)}
  <button
    type="button"
    class="icon-button gear"
    title="Inviter"
    aria-label={`Inviter dans ${kindLabel(channel)} ${channel.name}`}
    data-testid="channel-invite"
    onclick={() => oninvite?.()}
  >
    <Icon name="user-plus" size={16} />
  </button>
{/snippet}

{#snippet adder(category: Channel | null)}
  {#if canManage}
    <button
      type="button"
      class="icon-button add"
      title="Créer un salon"
      aria-label={category === null ? "Créer un salon ou une catégorie" : `Créer un salon dans ${category.name}`}
      onclick={() => oncreate?.(category?.id ?? null, "text")}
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
        <button
          type="button"
          class="guild-toggle"
          aria-haspopup="menu"
          aria-expanded={menuOpen}
          title={guild.name}
          data-testid="guild-menu-toggle"
          bind:this={menuToggle}
          onclick={() => (menuOpen = !menuOpen)}
        >
          <span class="guild-badge" class:pictured={guildIcon !== null} aria-hidden="true">
            {#if guildIcon}
              <img src={guildIcon} alt="" loading="lazy" referrerpolicy="no-referrer" />
            {:else}
              <span class="initials" data-initials={initials(guild.name)}></span>
            {/if}
          </span>
          <span class="guild-name">{guild.name}</span>
          {#if guildMuted}
            <span class="silenced" title="Serveur en sourdine" data-testid="guild-muted">
              <Icon name="bell-off" size={14} />
              <span class="sr-only">, en sourdine</span>
            </span>
          {/if}
          <span class="caret" class:open={menuOpen} aria-hidden="true">
            <Icon name="chevron-down" size={16} />
          </span>
          <span class="sr-only">, menu du serveur</span>
        </button>
        <button
          type="button"
          class="icon-button quick-invite"
          title="Inviter sur le serveur"
          aria-label="Inviter sur le serveur"
          data-testid="guild-invite"
          onclick={() => oninvite?.()}
        >
          <Icon name="user-plus" size={18} />
        </button>
      </div>
      <div
        class="menu-anchor"
        use:dismissable={{ active: menuOpen, onclose: closeMenu, outside: true, anchors: () => [menuToggle] }}
      >
        {#if menuOpen}
          {#await loadMenu() then loaded}
            {@const GuildMenu = loaded.default}
            <GuildMenu
              {canManage}
              {canEvents}
              owner={isGuildOwner($app)}
              {hideMuted}
              copied={idCopied}
              onaction={onMenuAction}
            />
          {/await}
        {/if}
      </div>
    </header>

    {#if eventCount > 0}
      <button
        type="button"
        class="events"
        data-testid="guild-events-banner"
        onclick={() => eventsModal.set({ guildId: guild.id, create: false })}
      >
        <Icon name="clock" size={16} />
        <span>{eventCount} événement{eventCount > 1 ? "s" : ""}</span>
        <Icon name="chevron-right" size={14} />
      </button>
    {/if}

    <div class="scroller">
      {#if canManage}
        <p id="channel-drag-help" class="sr-only">
          Espace saisit l'élément, les flèches le déplacent, Espace le dépose et Échap annule. Un
          salon glissé sur une catégorie s'y range en tête.
        </p>
      {/if}
      <p class="sr-only" aria-live="assertive" data-testid="channel-drag-status">{announcement}</p>
      {#each sections as section (section.category?.id ?? NO_CATEGORY)}
        {#if section.category}
          {@const category = section.category}
          <div
            class="row category"
            class:grabbed={grabbed === category.id}
            class:drop-before={mark?.id === category.id && !mark.after && dragId !== category.id}
            class:drop-after={mark?.id === category.id && mark.after && dragId !== category.id}
            class:drop-into={mark?.id === category.id &&
              $app.channels.find((entry) => entry.id === dragId)?.kind !== "category"}
            draggable={canManage && grabbed === null ? "true" : undefined}
            role="group"
            aria-label={`Catégorie ${category.name}`}
            data-testid="category-row"
            data-channel-id={category.id}
            ondragstart={(event) => dragStart(event, category)}
            ondragover={(event) => dragOver(event, category, null)}
            ondrop={(event) => void dropOn(event, category, null)}
            ondragend={endDrag}
            oncontextmenu={(event) => openContextMenu(event, { kind: "channel", channelId: category.id })}
          >
            {@render grip(category)}
            <h3 class="ui-label">{section.category.name}</h3>
            {@render adder(section.category)}
            {@render gear(section.category)}
          </div>
          {#if editingId === section.category.id}
            {@render editor(section.category)}
          {/if}
        {:else if section.channels.length > 0 || canManage}
          <div
            class="row category"
            class:drop-into={mark?.id === NO_CATEGORY}
            role="group"
            aria-label="Salons sans catégorie"
            ondragover={(event) => dragOver(event, null, null)}
            ondrop={(event) => void dropOn(event, null, null)}
          >
            <h3 class="ui-label">Salons</h3>
            {@render adder(null)}
          </div>
        {/if}
        <ul>
          {#each section.channels as channel (channel.id)}
            {@const unread = channel.kind !== "voice" && channelUnread($app, channel.id)}
            {@const mentions = channel.kind !== "voice" ? channelMentions($app, channel.id) : 0}
            {@const muted = channel.kind !== "voice" && scopeMuted($app, "channel", channel.id)}
            {@const joining = channel.kind === "voice" && $voiceJoining === channel.id}
            {@const parentId = section.category?.id ?? null}
            {@const locked = $app.lockedChannels.includes(channel.id)}
            {@const timer = channel.kind === "voice" ? elapsed(channel.id) : null}
            {@const seated =
              channel.kind === "voice"
                ? presences.filter((entry) => entry.channelId === channel.id).length
                : 0}
            {@const occupancy = channel.kind === "voice" ? occupancyLabel(seated, channel.user_limit) : null}
            {@const full = channel.kind === "voice" && channelFull(seated, channel.user_limit)}
            {#if channelShown({ kind: channel.kind, muted, mentions, active: isActive(channel), hideMuted })}
            <li
              ondragstart={(event) => dragStart(event, channel)}
              ondragover={(event) => memberOver(event, channel) || dragOver(event, channel, parentId)}
              ondragleave={() => (memberMark = memberMark === channel.id ? null : memberMark)}
              ondrop={(event) => memberDrop(event, channel) || void dropOn(event, channel, parentId)}
              ondragend={endDrag}
              oncontextmenu={(event) => openContextMenu(event, { kind: "channel", channelId: channel.id })}
            >
              <div
                class="row"
                class:member-target={memberMark === channel.id}
                class:grabbed={grabbed === channel.id}
                class:dragging={dragId === channel.id}
                class:drop-before={mark?.id === channel.id && !mark.after && dragId !== channel.id}
                class:drop-after={mark?.id === channel.id && mark.after && dragId !== channel.id}
                draggable={canManage && grabbed === null ? "true" : undefined}
                data-testid="channel-row"
                data-channel-id={channel.id}
              >
                {@render grip(channel)}
                <button
                  type="button"
                  class="channel"
                  class:active={isActive(channel)}
                  class:unread
                  class:vocal={channel.kind === "voice"}
                  class:joining
                  aria-current={channel.kind !== "voice" && isActive(channel) ? "page" : undefined}
                  aria-pressed={channel.kind === "voice" ? isActive(channel) : undefined}
                  aria-label={channel.kind === "voice"
                    ? `${channel.stage ? "Conférence" : "Salon vocal"} ${locked ? "privé " : ""}${channel.name}${timer === null ? "" : ", occupé"}${occupancy === null ? "" : `, ${occupancy} places${full ? ", complet" : ""}`}`
                    : `Salon ${locked ? "privé " : ""}${channel.name}${mentions > 0 ? `, ${mentions} mention${mentions > 1 ? "s" : ""}` : ""}${unread ? ", messages non lus" : ""}${muted ? ", en sourdine" : ""}`}
                  onclick={() => void open(channel)}
                >
                  {#if unread}
                    <span class="unread-dot" aria-hidden="true"></span>
                  {/if}
                  <span class="glyph" aria-hidden="true">
                    <Icon name={channel.stage ? "radio" : channel.kind === "voice" ? "volume" : channel.kind === "forum" ? "forum" : "hash"} size={16} />
                    {#if locked}
                      <span class="lock" data-testid="channel-lock" title="Salon privé">
                        <Icon name="lock" size={9} />
                      </span>
                    {/if}
                  </span>
                  <span class="channel-name">{channel.name}</span>
                  {#if joining}
                    <span class="joining-hint" aria-hidden="true">Connexion…</span>
                  {/if}
                  {#if timer !== null}
                    <span class="timer" aria-hidden="true" data-testid="voice-timer">{timer}</span>
                  {/if}
                  {#if occupancy !== null}
                    <span class="timer" class:full aria-hidden="true" data-testid="voice-occupancy">{occupancy}</span>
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
                {@render inviter(channel)}
                {@render gear(channel)}
              </div>
              {#if editingId === channel.id}
                {@render editor(channel)}
              {/if}
              {#if channel.kind === "voice"}
                {#if refusedVoiceId === channel.id}
                  <p class="notice" role="status">{SILENCED_NOTICE}</p>
                {/if}
                {#if Object.values($app.voiceStates).some((entry) => entry.channelId === channel.id)}
                  {#await import("./VoiceParticipants.svelte") then loaded}
                    <loaded.default channelId={channel.id} />
                  {/await}
                {/if}
              {/if}
            </li>
            {/if}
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
    position: relative;
    z-index: 5;
    display: flex;
    flex: none;
    flex-direction: column;
    gap: 6px;
    padding: 8px;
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
    gap: 4px;
    min-width: 0;
    min-height: 2rem;
  }
  .guild-toggle {
    display: flex;
    flex: 1;
    align-items: center;
    gap: 10px;
    min-width: 0;
    min-height: 2.25rem;
    padding: 2px 6px 2px 4px;
    border: 0;
    border-radius: var(--radius-md);
    background-color: transparent;
    color: var(--text-strong);
    text-align: left;
    cursor: pointer;
    transition: background-color var(--transition);
  }
  .guild-toggle:hover,
  .guild-toggle[aria-expanded="true"] {
    background-color: var(--bg-hover);
  }
  .caret {
    display: flex;
    flex: none;
    color: var(--text-muted);
    transition: transform var(--transition);
  }
  .caret.open {
    transform: rotate(180deg);
  }
  .silenced {
    display: flex;
    flex: none;
    color: var(--text-warning);
  }
  .quick-invite {
    flex: none;
    width: 2rem;
    height: 2.25rem;
  }
  .menu-anchor {
    position: absolute;
    right: 0;
    bottom: 0;
    left: 0;
    height: 0;
  }
  .menu-anchor :global(.menu) {
    top: 2px;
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
  .guild-name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    color: var(--text-strong);
    font-size: 0.9375rem;
    font-weight: 700;
    letter-spacing: -0.01em;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .events {
    display: flex;
    flex: none;
    align-items: center;
    gap: 8px;
    margin: 8px 8px 0;
    padding: 7px 10px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    background-color: var(--bg-accent-soft);
    color: var(--text-strong);
    font-size: 0.8125rem;
    font-weight: 600;
    text-align: left;
    cursor: pointer;
  }
  .events span {
    flex: 1;
    min-width: 0;
  }
  .events:hover {
    border-color: var(--brand);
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
  .grip {
    flex: none;
    width: 1.25rem;
    height: 1.625rem;
    color: var(--text-faint);
    cursor: grab;
    opacity: 0;
  }
  .row:hover .grip,
  .grip:focus-visible,
  .grip[aria-pressed="true"] {
    opacity: 1;
  }
  .row.grabbed {
    border-radius: var(--radius-sm);
    outline: 2px dashed var(--accent);
    outline-offset: -2px;
  }
  .row.dragging {
    opacity: 0.5;
  }
  .row.drop-before {
    box-shadow: inset 0 2px 0 var(--accent);
  }
  .row.drop-after {
    box-shadow: inset 0 -2px 0 var(--accent);
  }
  .row.member-target {
    border-radius: var(--radius-sm);
    box-shadow: inset 0 0 0 2px var(--accent);
  }
  .row.drop-into {
    border-radius: var(--radius-sm);
    background-color: var(--bg-accent-soft);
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
    position: relative;
    display: flex;
    flex: none;
  }
  .lock {
    position: absolute;
    top: -4px;
    right: -5px;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 0.75rem;
    height: 0.75rem;
    border-radius: 50%;
    background-color: var(--surface-sidebar);
    color: var(--text-muted);
  }
  .timer {
    flex: none;
    color: var(--text-success);
    font-size: 0.6875rem;
    font-variant-numeric: tabular-nums;
    font-weight: 600;
  }
  .timer.full {
    color: var(--text-danger);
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
  @media (min-width: 768px) {
    .row:not(.category):not(:hover):not(:focus-within) .gear:not([aria-expanded="true"]) {
      position: absolute;
      right: 0;
      pointer-events: none;
    }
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
