<script lang="ts">
  import { channelActivities } from "../lib/activityState";
  import type { Channel, ChannelKind, Id } from "../lib/api";
  import { formatElapsed, occupancyStart } from "../lib/audioPrefs";
  import { channelFull, occupancyLabel } from "../lib/channelAccess";
  import { openContextMenu } from "../lib/contextMenu";
  import { HIDE_MUTED_KEY, channelShown } from "../lib/channelFilter";
  import type { GuildMenuAction } from "../lib/channelFilter";
  import { channelGlyph, kindLabel, mayEditVoiceStatus, ofArticle, previewHides } from "../lib/channelView";
  import { dismissable } from "../lib/dismiss";
  import type { DragController } from "../lib/channelDrag";
  import { avatarPicture, initials } from "../lib/format";
  import { motion } from "../lib/avatarMotion";
  import { eventCounts, eventsModal, onboardingPanel } from "../lib/panels";
  import { officialBot } from "../lib/officialBot";
  import { pushToast } from "../lib/toasts";
  import { MANAGE_CHANNELS, MANAGE_GUILD, grants } from "../lib/permissions";
  import {
    app,
    arrangeChannels,
    channelMentions,
    channelUnread,
    guildPermissions,
    isGuildOwner,
    leaveGuild,
    moderateVoice,
    previewing,
    scopeMuted,
    selectChannel,
    sortChannels,
  } from "../lib/store";
  import { callSealed } from "../lib/callSeal";
  import { joinVoiceChannel, voiceJoining } from "../lib/voiceDock";
  import Icon from "./StartIcon.svelte";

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
  const loadTools = () => import("../lib/channelTools");

  let { onsettings, onpermissions, onnavigate, onnotifications, onprivacy, oncreate, oninvite }: Props =
    $props();

  let busy = $state(false);
  let editingId = $state<Id | null>(null);
  let refusedVoiceId = $state<Id | null>(null);
  let dragId = $state<Id | null>(null);
  let mark = $state<{ id: string; after: boolean } | null>(null);
  let grabbed = $state<Id | null>(null);
  let preview = $state<Channel[] | null>(null);
  let announcement = $state("");
  let menuOpen = $state(false);
  let menuToggle = $state<HTMLButtonElement | null>(null);
  let idCopied = $state(false);
  let now = $state(Date.now());
  let migrated = false;
  let drag = $state<DragController | null>(null);

  const layout = $derived(preview ?? $app.channels);
  const guild = $derived($app.guilds.find((entry) => entry.id === $app.activeGuildId) ?? null);
  const guildIcon = $derived(avatarPicture(guild?.icon_url, { motion: $motion, always: true }));
  const guildBanner = $derived(avatarPicture(guild?.banner_url, { motion: $motion, always: true }));
  const rolePreview = $derived(previewing($app));
  const hidden = $derived(rolePreview?.channels ?? null);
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
    if (hidden === null) {
      return listed;
    }
    return listed
      .map((section) => ({
        ...section,
        channels: section.channels.filter((channel) => !previewHides(hidden, channel.id)),
      }))
      .filter(
        (section) =>
          section.category === null ||
          section.channels.length > 0 ||
          !previewHides(hidden, section.category.id),
      );
  });
  const canManage = $derived(grants(guildPermissions($app), MANAGE_CHANNELS));
  const canEvents = $derived(grants(guildPermissions($app), MANAGE_GUILD));
  const officialName = $derived.by(() => {
    const official = $officialBot.user;
    if (official === null || !$app.members.some((member) => member.id === official.id)) {
      return null;
    }
    return official.display_name ?? official.username;
  });

  function configureOfficial(): void {
    const name = officialName ?? "le bot officiel";
    const channelId = $app.activeChannelId;
    const textChannel = $app.channels.some((entry) => entry.id === channelId && entry.kind === "text");
    if (guild === null || channelId === null || !textChannel) {
      pushToast({ title: `Configurer ${name}`, body: `Ouvrez d'abord un salon textuel : ${name} y affichera ses réglages, visibles par vous seul.`, tone: "info", action: null });
      return;
    }
    const guildId = guild.id;
    void loadTools()
      .then((tools) => tools.configureOfficial(guildId, channelId, name))
      .catch(() => pushToast({ title: "Commandes indisponibles hors ligne", body: "Reconnectez-vous puis réessayez.", tone: "info", action: null }));
  }

  $effect(() => {
    if (!canManage || drag !== null) {
      return;
    }
    void import("../lib/channelDrag").then((loaded) => {
      drag ??= loaded.createDrag({
        channels: () => $app.channels,
        canManage: () => canManage,
        busy: () => busy,
        setBusy: (value) => (busy = value),
        dragId: () => dragId,
        setDragId: (value) => (dragId = value),
        mark: () => mark,
        setMark: (value) => (mark = value),
        grabbed: () => grabbed,
        setGrabbed: (value) => (grabbed = value),
        preview: () => preview,
        setPreview: (value) => (preview = value),
        announce: (text) => (announcement = text),
        arrange: arrangeChannels,
      });
    });
  });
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
  const hideMuted = $derived(guild !== null && $app.hiddenMutedGuilds.includes(guild.id));
  const presences = $derived(Object.values($app.voiceStates));
  const ticking = $derived(
    $app.channels.some((channel) => channel.kind === "voice" && occupancyStart(presences, channel.id) !== null),
  );

  $effect(() => {
    if (migrated || $app.guilds.length === 0) {
      return;
    }
    migrated = true;
    let legacy = false;
    try {
      legacy = localStorage.getItem(HIDE_MUTED_KEY) !== null;
    } catch {
      legacy = false;
    }
    if (legacy) {
      void loadTools().then((tools) => tools.migrateHiddenMuted());
    }
  });

  function toggleHideMuted(): void {
    if (guild !== null) {
      const guildId = guild.id;
      const next = !hideMuted;
      void loadTools().then((tools) => tools.setHideMuted(guildId, next));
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
    } else if (action === "channels-roles") {
      if (guild !== null) {
        onboardingPanel.set({ guildId: guild.id, mode: "browse" });
      }
    } else if (action === "profile") {
      onsettings?.("profile");
    } else if (action === "official-config") {
      configureOfficial();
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

  function openChat(channel: Channel): void {
    void selectChannel(channel.id);
    onnavigate?.();
  }

  function statusEditable(channel: Channel): boolean {
    return mayEditVoiceStatus({
      stage: channel.stage === true,
      seated: $app.voice.connected && $app.voice.channelId === channel.id,
      speaks: true,
      manages: canManage,
      owner: channel.temp_voice_owner_id !== undefined && channel.temp_voice_owner_id === $app.user?.id,
    });
  }

  function toggleEditor(channel: Channel): void {
    editingId = editingId === channel.id ? null : channel.id;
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

</script>

{#snippet editor(channel: Channel)}
  {#await import("./ChannelInlineEditor.svelte") then loaded}
    <loaded.default {channel} {categories} {onpermissions} onclose={() => (editingId = null)} />
  {:catch}
    <span class="sr-only">Module indisponible hors ligne.</span>
  {/await}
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
      onkeydown={(event) => drag?.key(event, channel)}
      onclick={() => drag?.toggle(channel)}
      onblur={() => drag?.blur(channel)}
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
      title={channel.kind === "category" ? "Modifier la catégorie" : "Paramètres du salon"}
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

{#snippet chatter(channel: Channel)}
  <button
    type="button"
    class="icon-button gear"
    class:open={channel.id === $app.activeChannelId}
    title="Ouvrir le chat"
    aria-label={`Ouvrir le chat ${ofArticle(kindLabel(channel))} ${channel.name}`}
    aria-pressed={channel.id === $app.activeChannelId}
    data-testid="voice-chat-open"
    onclick={() => openChat(channel)}
  >
    <Icon name="message" size={16} />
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
              {officialName}
              owner={isGuildOwner($app)}
              {hideMuted}
              copied={idCopied}
              onaction={onMenuAction}
            />
          {:catch}
            <span class="sr-only">Module indisponible hors ligne.</span>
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
            ondragstart={(event) => (drag === null ? event.preventDefault() : drag.start(event, category))}
            ondragover={(event) => drag?.over(event, category, null)}
            ondrop={(event) => void drag?.drop(event, category, null)}
            ondragend={() => drag?.end()}
            oncontextmenu={(event) => openContextMenu(event, { kind: "channel", channelId: category.id })}
          >
            {@render grip(category)}
            <h2 class="ui-label">{section.category.name}</h2>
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
            ondragover={(event) => drag?.over(event, null, null)}
            ondrop={(event) => void drag?.drop(event, null, null)}
          >
            <h2 class="ui-label">Salons</h2>
            {@render adder(null)}
          </div>
        {/if}
        <ul>
          {#each section.channels as channel (channel.id)}
            {@const voice = channel.kind === "voice"}
            {@const unread = channelUnread($app, channel.id)}
            {@const mentions = channelMentions($app, channel.id)}
            {@const muted = scopeMuted($app, "channel", channel.id)}
            {@const activity = $channelActivities[channel.id]?.[0] ?? null}
            {@const joining = voice && $voiceJoining === channel.id}
            {@const parentId = section.category?.id ?? null}
            {@const locked = $app.lockedChannels.includes(channel.id)}
            {@const timer = voice ? elapsed(channel.id) : null}
            {@const seated = voice ? presences.filter((entry) => entry.channelId === channel.id).length : 0}
            {@const occupancy = voice ? occupancyLabel(seated, channel.user_limit) : null}
            {@const full = voice && channelFull(seated, channel.user_limit)}
            {@const chatting = voice && channel.id === $app.activeChannelId}
            {@const generator = voice && channel.is_temp_voice_generator === true}
            {@const sealed = voice && !channel.stage && callSealed($app, channel.id)}
            {#if channelShown({ kind: channel.kind, muted, mentions, active: isActive(channel) || chatting, hideMuted })}
            <li
              class:has-unread={unread && !isActive(channel) && !chatting}
              ondragstart={(event) => (drag === null ? event.preventDefault() : drag.start(event, channel))}
              ondragover={(event) => memberOver(event, channel) || drag?.over(event, channel, parentId)}
              ondragleave={() => (memberMark = memberMark === channel.id ? null : memberMark)}
              ondrop={(event) => memberDrop(event, channel) || void drag?.drop(event, channel, parentId)}
              ondragend={() => drag?.end()}
              oncontextmenu={(event) => openContextMenu(event, { kind: "channel", channelId: channel.id })}
            >
              {#if unread && !isActive(channel) && !chatting}
                <span class="unread-dot" aria-hidden="true" data-testid="channel-unread"></span>
              {/if}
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
                  class:chatting
                  class:unread
                  class:muted
                  class:vocal={voice}
                  class:joining
                  title={voice && !channel.stage ? (sealed ? "Appel chiffré (expérimental)" : "Appel non chiffré") : undefined}
                  aria-current={!voice && isActive(channel) ? "page" : undefined}
                  aria-pressed={voice ? isActive(channel) : undefined}
                  aria-label={voice
                    ? undefined
                    : `${channel.is_announcement ? "Salon d'annonces" : "Salon"} ${locked ? "privé " : ""}${channel.name}${mentions > 0 ? `, ${mentions} mention${mentions > 1 ? "s" : ""}` : ""}${activity === null ? "" : ", activité en cours"}${unread ? ", messages non lus" : ""}${muted ? ", en sourdine" : ""}${channel.nsfw ? ", réservé aux adultes" : ""}`}
                  onclick={() => void open(channel)}
                >
                  <span class="glyph" aria-hidden="true">
                    <Icon name={channelGlyph(channel)} size={18} />
                    {#if locked}
                      <span class="badge lock" data-testid="channel-lock" title="Salon privé">
                        <Icon name="lock" size={9} />
                      </span>
                    {:else if generator}
                      <span class="badge spawn" data-testid="channel-generator" title="Rejoindre pour créer">
                        <Icon name="plus" size={9} />
                      </span>
                    {/if}
                  </span>
                  {#if voice}
                    <span class="sr-only">{`${channel.stage ? "Conférence" : generator ? "Rejoindre pour créer" : "Salon vocal"} ${locked ? "privé " : ""}`}</span>
                  {/if}
                  <span class="channel-name">{channel.name}</span>
                  {#if voice && (timer !== null || occupancy !== null || activity !== null || mentions > 0 || unread)}
                    <span class="sr-only" data-testid="voice-row-state"
                      >{`${timer === null ? "" : ", occupé"}${occupancy === null ? "" : `, ${occupancy} places${full ? ", complet" : ""}`}${activity === null ? "" : ", activité en cours"}${mentions > 0 ? `, ${mentions} mention${mentions > 1 ? "s" : ""}` : ""}${unread ? ", messages non lus" : ""}`}</span
                    >
                  {/if}
                  {#if voice && !channel.stage}
                    <span class="sr-only" data-testid="voice-row-seal">{sealed ? ", chiffré, expérimental" : ", non chiffré"}</span>
                  {/if}
                  {#if sealed}
                    <span class="seal-icon" aria-hidden="true" title="Salon chiffré (expérimental)" data-testid="channel-sealed">
                      <Icon name="shield" size={13} />
                    </span>
                  {/if}
                  {#if channel.nsfw}
                    <span class="seal-icon" title="Salon réservé aux adultes (18+)" data-testid="channel-nsfw">
                      <Icon name="adult" size={14} /><span class="sr-only">, réservé aux adultes</span>
                    </span>
                  {/if}
                  {#if joining}
                    <span class="joining-hint" aria-hidden="true">Connexion…</span>
                  {/if}
                  {#if activity !== null}
                    <span class="activity-badge" aria-hidden="true" title={`Activité en cours : ${activity.name}`} data-testid="channel-activity">
                      <Icon name="gamepad" size={13} />
                    </span>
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
                    <span class="mention-badge" aria-hidden="true" data-testid="channel-mentions">
                      {mentions > 99 ? "99+" : mentions}
                    </span>
                  {/if}
                </button>
                <span class="actions">
                  {#if voice}
                    {@render chatter(channel)}
                  {/if}
                  {@render inviter(channel)}
                  {@render gear(channel)}
                </span>
              </div>
              {#if editingId === channel.id}
                {@render editor(channel)}
              {/if}
              {#if voice}
                {@const hosting = $app.voice.connected && $app.voice.channelId === channel.id}
                {#if !channel.stage && (channel.voice_status || (hosting && statusEditable(channel)))}
                  {#await import("./VoiceStatusLine.svelte") then loaded}
                    <loaded.default {channel} editable={statusEditable(channel)} seated={hosting} />
                  {:catch}
                    <span class="sr-only">Module indisponible hors ligne.</span>
                  {/await}
                {/if}
                {#if refusedVoiceId === channel.id}
                  <p class="notice" role="status">{SILENCED_NOTICE}</p>
                {/if}
                {#if Object.values($app.voiceStates).some((entry) => entry.channelId === channel.id)}
                  {#await import("./VoiceParticipants.svelte") then loaded}
                    <loaded.default channelId={channel.id} />
                  {:catch}
                    <span class="sr-only">Module indisponible hors ligne.</span>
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
  <div data-plugin-slot="sidebar"></div>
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
    overflow-x: hidden;
    overflow-y: auto;
  }
  ul {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li {
    position: relative;
  }
  .row {
    position: relative;
    display: flex;
    align-items: center;
    gap: 0;
    min-width: 0;
    border-radius: var(--radius-sm);
  }
  .row.category {
    min-height: 1.75rem;
    margin-top: 14px;
    padding-left: 4px;
    color: var(--text-faint);
  }
  .row.category:hover {
    color: var(--text-normal);
  }
  .grip {
    flex: none;
    width: 1.125rem;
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
    box-shadow: inset 0 0 0 2px var(--accent);
  }
  .row.drop-into {
    background-color: var(--bg-accent-soft);
  }
  .row.category h2 {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .row:not(.category):hover,
  .row:not(.category):focus-within {
    background-color: var(--bg-hover);
  }
  .row:not(.category):has(.channel.active),
  .row:not(.category):has(.channel.chatting) {
    background-color: var(--bg-selected);
  }
  .row:has(.channel.vocal.active) {
    background-color: var(--bg-success-tint);
  }
  .channel {
    position: relative;
    display: flex;
    flex: 1;
    align-items: center;
    gap: 6px;
    min-width: 0;
    min-height: 2rem;
    padding: 6px 8px;
    border: 0;
    border-radius: var(--radius-sm);
    background-color: transparent;
    color: var(--text-faint);
    font-size: 0.9375rem;
    font-weight: 500;
    line-height: 1.25;
    text-align: left;
    cursor: pointer;
    transition: color var(--transition);
  }
  .row:hover .channel,
  .channel:focus-visible {
    color: var(--text-normal);
  }
  .channel.active,
  .channel.chatting {
    color: var(--text-selected);
  }
  .channel.unread {
    color: var(--text-strong);
    font-weight: 600;
  }
  .channel.muted:not(.unread):not(.active) {
    opacity: 0.6;
  }
  .channel.vocal.active {
    color: var(--text-strong);
  }
  .glyph {
    position: relative;
    display: flex;
    flex: none;
    color: var(--text-faint);
  }
  .channel.active .glyph,
  .channel.chatting .glyph,
  .channel.unread .glyph {
    color: var(--text-normal);
  }
  .badge {
    position: absolute;
    right: -4px;
    bottom: -3px;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 0.75rem;
    height: 0.75rem;
    border-radius: 50%;
    background-color: var(--surface-sidebar);
    color: var(--text-muted);
  }
  .badge.spawn {
    color: var(--text-success);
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
    top: 1rem;
    left: -8px;
    width: 4px;
    height: 8px;
    border-radius: 0 4px 4px 0;
    background-color: var(--interactive-strong);
    transform: translateY(-50%);
    pointer-events: none;
  }
  li.has-unread:hover > .unread-dot {
    height: 20px;
  }
  .seal-icon {
    display: flex;
    flex: none;
    color: var(--rcord-text-muted);
  }
  .muted-icon {
    display: flex;
    flex: none;
    color: var(--text-faint);
  }
  .activity-badge {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 1.25rem;
    height: 1.25rem;
    border-radius: var(--radius-pill);
    background-color: var(--rcord-bg-success-tint);
    color: var(--rcord-text-success);
  }
  .mention-badge {
    flex: none;
    min-width: 1rem;
    height: 1rem;
    padding: 0 5px;
    border-radius: var(--radius-pill);
    background-color: var(--danger);
    color: var(--text-on-accent);
    font-size: 0.6875rem;
    font-weight: 700;
    line-height: 1rem;
    text-align: center;
    box-sizing: border-box;
  }
  .actions {
    display: flex;
    flex: none;
    align-items: center;
    gap: 0;
    padding-right: 2px;
  }
  .gear,
  .add {
    width: 1.5rem;
    height: 1.5rem;
    color: var(--text-faint);
  }
  .gear:hover,
  .add:hover {
    color: var(--text-strong);
  }
  .gear {
    opacity: 0;
  }
  .row:hover .gear,
  .row:focus-within .gear,
  .gear[aria-expanded="true"],
  .gear.open {
    opacity: 1;
  }
  @media (min-width: 768px) {
    .row:not(.category):not(:hover):not(:focus-within) .gear:not([aria-expanded="true"]):not(.open) {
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
  @media (max-width: 767px) {
    .scroller {
      padding-bottom: 12px;
    }
    .gear {
      opacity: 1;
    }
    .row .grip:not(:focus-visible):not([aria-pressed="true"]) {
      position: absolute;
      left: 0;
      opacity: 0;
      pointer-events: none;
    }
    .row:has(.gear[data-testid="channel-edit"]) .timer[data-testid="voice-timer"] {
      display: none;
    }
    .channel {
      min-height: 44px;
    }
  }
</style>
