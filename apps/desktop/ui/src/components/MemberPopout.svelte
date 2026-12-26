<script lang="ts">
  import { tick, untrack } from "svelte";
  import { focusTrap } from "../lib/a11y";
  import { hexOf } from "../lib/accent";
  import type { Id } from "../lib/apiAll";
  import { animatedAvatarUrl } from "../lib/avatarPick";
  import { animates, motion } from "../lib/avatarMotion";
  import { uiIntent } from "../lib/contextMenu";
  import { hexOfColor, themedPalette } from "../lib/contrast";
  import { effectColors } from "../lib/cosmetics";
  import { decorationOf, effectUrl, memberCosmetics, nameLook, profileLook, shownCosmetics } from "../lib/cosmeticIds";
  import { appearance } from "../lib/appearance";
  import ProfileFrame from "./ProfileFrame.svelte";
  import TagPill from "./TagPill.svelte";
  import { display } from "../lib/displayPrefs";
  import { developerIdentifier } from "../lib/displayPrefsEdit";
  import { formatField } from "../lib/formatAction";
  import { OFFICIAL_AVATAR, accentColor, avatarSource, displayName, formatDate, initials } from "../lib/format";
  import { sendQuickDm } from "../lib/memberPopout";
  import { POPOUT_WIDTH, mutualSummary, placePopout, quickDmAllowed, quickDmReady, sheetMode, stackOf } from "../lib/popout";
  import type { ModAction } from "../lib/popout";
  import { loadOwnProfile, loadProfileExtras } from "../lib/profileExtras";
  import type { Mutuals } from "../lib/profileExtras";
  import { openFullProfile } from "../lib/profileModal";
  import type { FullProfileTab } from "../lib/profileModal";
  import { profileFrozen } from "../lib/profileMotion";
  import { clippedBio, readDetails, shownBadges } from "../lib/profileView";
  import BioText from "./BioText.svelte";
  import { activeStatus } from "../lib/richPresence";
  import {
    acceptFriendRequest,
    befriend,
    blockFriend,
    memberModerationRights,
    openDirectMessage,
    removeFriend,
    richOf,
    setIgnored,
    toggleCloseFriend,
  } from "../lib/sharedActions";
  import { app, findUser, ignores, isCloseFriend, openReport, timeoutEnd } from "../lib/store";
  import { joinDmCall } from "../lib/voiceSession";
  import { profileReturnFocus } from "../lib/lateActions";
  import type { PresenceStatus, ProfileCard } from "../lib/store";
  import { pushToast } from "../lib/toasts";
  import ActivityCard from "./ActivityCard.svelte";
  import Icon from "./Icon.svelte";
  import OfficialBadge from "./OfficialBadge.svelte";
  import PopoutModeration from "./PopoutModeration.svelte";
  import PopoutNote from "./PopoutNote.svelte";
  import PopoutRoles from "./PopoutRoles.svelte";
  import RcordBadge from "./RcordBadge.svelte";

  type Props = { card: ProfileCard; onclose: () => void };

  type Confirming = "block" | "unfriend" | null;

  type Catalog = typeof import("../lib/emojiCatalog");

  const PRESENCE_LABELS: Record<PresenceStatus, string> = {
    online: "En ligne",
    idle: "Absent",
    dnd: "Ne pas déranger",
    offline: "Hors ligne",
  };

  let { card, onclose }: Props = $props();

  const uid = $props.id();
  const userId = untrack(() => card.userId);

  let root = $state<HTMLDivElement | undefined>(undefined);
  let moreButton = $state<HTMLButtonElement | undefined>(undefined);
  let menu = $state<HTMLDivElement | undefined>(undefined);
  let dmField = $state<HTMLInputElement | undefined>(undefined);
  let viewportWidth = $state(window.innerWidth);
  let viewportHeight = $state(window.innerHeight);
  let cardHeight = $state(520);
  let menuOpen = $state(false);
  let confirming = $state<Confirming>(null);
  let moderation = $state<ModAction | null>(untrack(() => (card.intent === "timeout" ? "timeout" : null)));
  let modDone = $state<string | null>(null);
  let busy = $state(false);
  let mutuals = $state<Mutuals>({ guilds: [], friends: [] });
  let pronouns = $state<string | null>(null);
  let detailsRaw = $state<unknown>(null);
  let extrasLoaded = $state(false);
  let noteText = $state<string | null>(null);
  let dmText = $state("");
  let composing = $state(false);
  let sending = $state(false);
  let dmStatus = $state<{ tone: "ok" | "error"; text: string } | null>(null);
  let pickerOpen = $state(false);
  let catalog = $state<Catalog | null>(null);
  let hoveringAvatar = $state(false);

  const user = $derived(findUser($app, userId));
  const self = $derived($app.user?.id === userId);
  const system = $derived(user?.system === true);
  const inGuild = $derived($app.mode === "guild" && $app.activeGuildId !== null);
  const guildId = $derived(inGuild ? $app.activeGuildId : null);
  const profile = $derived(inGuild ? ($app.memberProfiles[userId] ?? null) : null);
  const globalName = $derived(displayName(user, userId));
  const name = $derived(profile?.nick ?? globalName);
  const username = $derived(user?.username ?? userId);
  const presence = $derived<PresenceStatus>($app.presences[userId] ?? "offline");
  const rich = $derived(richOf($app, userId));
  const customStatus = $derived(activeStatus(rich.customStatus, Date.now() / 1000));
  const relation = $derived($app.relationships.find((entry) => entry.user.id === userId)?.kind ?? null);
  const blocked = $derived(relation === "blocked");
  const closeFriend = $derived(relation === "friend" && isCloseFriend($app, userId));
  const ignored = $derived(ignores($app, userId));
  const rights = $derived(memberModerationRights($app, userId));
  const silencedUntil = $derived(inGuild ? timeoutEnd($app, userId) : null);
  const canReport = $derived(inGuild && !self && !system);
  const identifier = $derived(developerIdentifier($display.developer, { kind: "member", userId }));
  const cosmetics = $derived(
    shownCosmetics(memberCosmetics(user?.cosmetics, profile), $profileLook, self),
  );
  const theme = $derived(cosmetics?.theme ?? null);
  const palette = $derived(
    theme === null ? null : themedPalette(theme.primary, theme.accent, effectColors(cosmetics?.profile_effect)),
  );
  const decoration = $derived(decorationOf(cosmetics, $profileFrozen));
  const look = $derived(nameLook(cosmetics, $appearance.theme, palette !== null));
  const effectArt = $derived(
    cosmetics?.profile_effect === undefined ? null : effectUrl(cosmetics.profile_effect, $profileFrozen),
  );
  const accent = $derived(
    theme !== null
      ? hexOfColor(theme.primary)
      : ((profile?.accent_color == null ? null : hexOf(profile.accent_color)) ?? accentColor(userId)),
  );
  const background = $derived(
    theme === null ? undefined : `linear-gradient(180deg, ${hexOfColor(theme.primary)} 0%, ${hexOfColor(theme.accent)} 100%)`,
  );
  const stillAvatar = $derived(system ? OFFICIAL_AVATAR : avatarSource(profile?.avatar_url ?? user?.avatar_url));
  const avatar = $derived(
    animates($motion, hoveringAvatar) ? (animatedAvatarUrl(stillAvatar) ?? stillAvatar) : stillAvatar,
  );
  const stillBanner = $derived(avatarSource(user?.banner_url));
  const banner = $derived(animates($motion, false) ? (animatedAvatarUrl(stillBanner) ?? stillBanner) : stillBanner);
  const details = $derived(readDetails(detailsRaw));
  const medals = $derived(shownBadges(details?.badges ?? [], details?.ranked_badges ?? []));
  const rankedMedals = $derived(details?.ranked_badges ?? []);
  const bio = $derived(clippedBio(profile?.bio ?? user?.bio ?? ""));
  const friendStack = $derived(stackOf(mutuals.friends));
  const guildStack = $derived(stackOf(mutuals.guilds));
  const mutualLines = $derived(mutualSummary(mutuals.friends.length, mutuals.guilds.length));
  const dmAllowed = $derived(
    user !== null &&
      quickDmAllowed({
        self,
        system,
        bot: user.bot === true,
        official: user.official === true,
        blocked,
      }),
  );
  const callable = $derived(!self && !system && user?.bot !== true && !blocked);
  const sheet = $derived(sheetMode(viewportWidth));
  const placement = $derived(
    placePopout(
      card.anchor,
      { x: card.x, y: card.y },
      { width: POPOUT_WIDTH, height: cardHeight },
      { width: viewportWidth, height: viewportHeight },
    ),
  );
  const moderates = $derived(
    !self && !system && (rights.kick || rights.ban || rights.timeout || (rights.untimeout && silencedUntil !== null)),
  );

  $effect(() => {
    const viewer = $app.user?.id ?? null;
    if (viewer === null) {
      return;
    }
    let stale = false;
    const context = untrack(() => guildId);
    if (viewer === userId) {
      void loadOwnProfile(userId, context).then((own) => {
        if (!stale) {
          detailsRaw = own.details;
          extrasLoaded = true;
        }
      });
    } else {
      void loadProfileExtras(userId, context).then((extras) => {
        if (!stale) {
          mutuals = extras.mutuals;
          pronouns = extras.pronouns;
          noteText = extras.note;
          detailsRaw = extras.details;
          extrasLoaded = true;
        }
      });
    }
    return () => {
      stale = true;
    };
  });

  function close(): void {
    onclose();
  }

  function full(tab: FullProfileTab | null = null): void {
    openFullProfile(userId, guildId, null, tab);
    onclose();
  }

  function editOwn(): void {
    onclose();
    uiIntent.set({ kind: "account", section: "profiles" });
  }

  async function act(task: () => Promise<unknown>): Promise<void> {
    if (busy) {
      return;
    }
    busy = true;
    await task();
    busy = false;
  }

  async function call(): Promise<void> {
    await act(async () => {
      if (!(await openDirectMessage(userId))) {
        return;
      }
      const dmId = $app.activeDmId;
      onclose();
      if (dmId !== null) {
        await joinDmCall(dmId, false);
      }
    });
  }

  function menuItems(): HTMLElement[] {
    return menu === undefined ? [] : Array.from(menu.querySelectorAll<HTMLElement>("[role^='menuitem']:not([disabled])"));
  }

  async function openMenu(): Promise<void> {
    menuOpen = !menuOpen;
    confirming = null;
    if (menuOpen) {
      await tick();
      menuItems()[0]?.focus();
    }
  }

  async function closeMenu(): Promise<void> {
    menuOpen = false;
    confirming = null;
    await tick();
    moreButton?.focus();
  }

  function onMenuKey(event: KeyboardEvent): void {
    const items = menuItems();
    const index = items.indexOf(document.activeElement as HTMLElement);
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      void closeMenu();
    } else if (event.key === "ArrowDown") {
      event.preventDefault();
      items[(index + 1) % items.length]?.focus();
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      items[(index - 1 + items.length) % items.length]?.focus();
    } else if (event.key === "Home") {
      event.preventDefault();
      items[0]?.focus();
    } else if (event.key === "End") {
      event.preventDefault();
      items[items.length - 1]?.focus();
    } else if (event.key === "Tab") {
      menuOpen = false;
      confirming = null;
    }
  }

  function chooseModeration(next: ModAction): void {
    menuOpen = false;
    modDone = null;
    moderation = next;
  }

  function block(): void {
    if (confirming !== "block") {
      confirming = "block";
      return;
    }
    void act(() => blockFriend(userId)).then(() => {
      void closeMenu();
      pushToast({ title: "Utilisateur bloqué", body: name, tone: "info", action: null });
    });
  }

  function unfriend(): void {
    if (confirming !== "unfriend") {
      confirming = "unfriend";
      return;
    }
    void act(() => removeFriend(userId)).then(() => void closeMenu());
  }

  async function ignore(): Promise<void> {
    const on = !ignored;
    if (await setIgnored(userId, on)) {
      pushToast({ title: on ? "Membre ignoré" : "Membre de nouveau visible", body: name, tone: "info", action: null });
    }
  }

  function report(): void {
    const guild = $app.activeGuildId;
    if (guild !== null) {
      openReport({ kind: "user", guildId: guild, userId });
    }
  }

  function copyId(): void {
    if (identifier === null) {
      return;
    }
    void navigator.clipboard
      .writeText(identifier)
      .then(() => pushToast({ title: "Identifiant copié", body: "", tone: "info", action: null }))
      .catch(() => pushToast({ title: "Copie refusée par le navigateur", body: "", tone: "info", action: null }));
    void closeMenu();
  }

  function friendAction(): void {
    if (relation === null) {
      void act(() => befriend(userId));
    } else if (relation === "pending_in") {
      void act(() => acceptFriendRequest(userId));
    } else if (relation === "friend") {
      void openMenu();
    } else if (relation === "blocked") {
      void act(() => removeFriend(userId));
    }
  }

  async function sendDm(): Promise<void> {
    const content = dmText;
    if (sending || !quickDmReady(content, composing)) {
      return;
    }
    sending = true;
    dmStatus = null;
    const outcome = await sendQuickDm(userId, content);
    sending = false;
    if (outcome.ok) {
      dmText = "";
      dmStatus = { tone: "ok", text: "Message envoyé" };
    } else {
      dmStatus = { tone: "error", text: outcome.error };
    }
  }

  function onDmKey(event: KeyboardEvent): void {
    if (event.key !== "Enter" || event.shiftKey) {
      return;
    }
    event.preventDefault();
    if (event.isComposing || composing) {
      return;
    }
    void sendDm();
  }

  async function togglePicker(): Promise<void> {
    pickerOpen = !pickerOpen;
    if (pickerOpen && catalog === null) {
      catalog = await import("../lib/emojiCatalog").catch(() => null);
    }
  }

  function insertEmoji(text: string): void {
    const field = dmField;
    const start = field?.selectionStart ?? dmText.length;
    const end = field?.selectionEnd ?? dmText.length;
    dmText = `${dmText.slice(0, start)}${text}${dmText.slice(end)}`;
    pickerOpen = false;
    void tick().then(() => {
      dmField?.focus();
      const caret = start + text.length;
      dmField?.setSelectionRange(caret, caret);
    });
  }

  function onKey(event: KeyboardEvent): void {
    if (event.key !== "Escape" || event.defaultPrevented) {
      return;
    }
    if (pickerOpen) {
      pickerOpen = false;
      dmField?.focus();
      return;
    }
    if (menuOpen) {
      void closeMenu();
      return;
    }
    if (moderation !== null) {
      moderation = null;
      return;
    }
    close();
  }
</script>

<svelte:window onkeydown={onKey} bind:innerWidth={viewportWidth} bind:innerHeight={viewportHeight} />

<button type="button" class="backdrop" class:sheet aria-label="Fermer la carte de profil" tabindex="-1" onclick={close}></button>

<div
  class="card"
  class:sheet
  class:themed={palette !== null}
  class:veiled={palette === null && effectArt !== null}
  role="dialog"
  aria-modal="true"
  aria-labelledby={`${uid}-name`}
  tabindex="-1"
  data-testid="member-popout"
  data-themed={palette !== null}
  style:left={sheet ? undefined : `${placement.left}px`}
  style:top={sheet ? undefined : `${placement.top}px`}
  style:--pop-bg={background}
  style:--pop-text={palette?.text}
  style:--pop-strong={palette?.text}
  style:--pop-muted={palette?.muted}
  style:--pop-panel={palette?.panel}
  style:--pop-pill={palette?.pill}
  style:--pop-border={palette?.border}
  style:--pop-cutout={theme === null ? undefined : hexOfColor(theme.primary)}
  bind:this={root}
  bind:clientHeight={cardHeight}
  use:focusTrap={{ restore: profileReturnFocus, initial: () => root ?? null }}
>
  {#if effectArt !== null}
    <img class="effect" src={effectArt} alt="" aria-hidden="true" data-testid="popout-effect" />
  {/if}
  <ProfileFrame id={cosmetics?.profile_frame} />
  <div
    class="banner"
    style:background-color={banner !== null ? undefined : theme !== null ? "transparent" : accent}
    style:background-image={banner === null ? undefined : `url("${banner}")`}
  ></div>

  <div class="top-actions">
    {#if self}
      <button type="button" class="round" aria-label="Modifier mon profil" data-testid="popout-edit-self" onclick={editOwn}>
        <Icon name="pencil" size={16} />
      </button>
    {:else if !system}
      {#if relation === "pending_out"}
        <button type="button" class="round" aria-label="Demande d'ami envoyée" disabled data-testid="popout-friend">
          <Icon name="clock" size={16} />
        </button>
      {:else}
        <button
          type="button"
          class="round"
          aria-label={relation === null
            ? "Ajouter en ami"
            : relation === "pending_in"
              ? "Accepter la demande d'ami"
              : relation === "friend"
                ? "Vous êtes amis : options d'amitié"
                : "Débloquer"}
          title={relation === null
            ? "Ajouter en ami"
            : relation === "pending_in"
              ? "Accepter la demande d'ami"
              : relation === "friend"
                ? "Amis"
                : "Débloquer"}
          data-testid="popout-friend"
          data-relation={relation ?? "none"}
          disabled={busy}
          onclick={friendAction}
        >
          <Icon name={relation === null ? "user-plus" : relation === "pending_in" ? "check" : relation === "friend" ? "users" : "ban"} size={16} />
        </button>
      {/if}
      {#if callable}
        <button type="button" class="round" aria-label={`Appeler ${name}`} title="Appel vocal" data-testid="popout-call" disabled={busy} onclick={() => void call()}>
          <Icon name="phone" size={16} />
        </button>
      {/if}
    {/if}
    <button
      type="button"
      class="round"
      aria-label="Plus d'options"
      aria-haspopup="menu"
      aria-expanded={menuOpen}
      aria-controls={`${uid}-menu`}
      data-testid="popout-more"
      bind:this={moreButton}
      onclick={() => void openMenu()}
    >
      <Icon name="more" size={16} />
    </button>
  </div>

  {#if menuOpen}
    <div class="menu" id={`${uid}-menu`} role="menu" aria-label="Options du profil" tabindex="-1" bind:this={menu} onkeydown={onMenuKey} data-testid="popout-menu">
      <button type="button" role="menuitem" class="item" data-testid="popout-menu-full" onclick={() => full()}>
        <Icon name="user" size={14} />Voir le profil complet
      </button>
      {#if relation === "friend"}
        <button type="button" role="menuitemcheckbox" aria-checked={closeFriend} class="item" data-testid="popout-menu-close-friend" onclick={() => void act(() => toggleCloseFriend(userId))}>
          <Icon name="star" size={14} />Ami proche (contourne NPD)
        </button>
        <button type="button" role="menuitem" class="item danger" data-testid="popout-menu-unfriend" onclick={unfriend}>
          <Icon name="close" size={14} />{confirming === "unfriend" ? "Confirmer le retrait de l'ami" : "Retirer des amis"}
        </button>
      {:else if relation === "pending_out"}
        <button type="button" role="menuitem" class="item" onclick={() => void act(() => removeFriend(userId)).then(() => void closeMenu())}>
          <Icon name="close" size={14} />Annuler la demande d'ami
        </button>
      {/if}
      {#if !self && !system}
        <button type="button" role="menuitemcheckbox" aria-checked={ignored} class="item" data-testid="popout-menu-ignore" title="Masque ses messages, mentions et alertes sans l'avertir. « Bloquer » l'empêche de vous écrire." onclick={() => void ignore()}>
          <Icon name="eye-off" size={14} />Ignorer
        </button>
        {#if blocked}
          <button type="button" role="menuitem" class="item" onclick={() => void act(() => removeFriend(userId)).then(() => void closeMenu())}>
            <Icon name="ban" size={14} />Débloquer
          </button>
        {:else}
          <button type="button" role="menuitem" class="item danger" data-testid="popout-menu-block" onclick={block}>
            <Icon name="ban" size={14} />{confirming === "block" ? "Confirmer le blocage" : "Bloquer"}
          </button>
        {/if}
      {/if}
      {#if canReport}
        <button type="button" role="menuitem" class="item" data-testid="report-user" onclick={report}>
          <Icon name="flag" size={14} />Signaler
        </button>
      {/if}
      {#if moderates}
        <div class="separator" role="separator"></div>
        {#if rights.untimeout && silencedUntil !== null}
          <button type="button" role="menuitem" class="item" data-testid="mod-untimeout" onclick={() => chooseModeration("untimeout")}>
            <Icon name="clock" size={14} />Lever l'exclusion
          </button>
        {:else if rights.timeout && silencedUntil === null}
          <button type="button" role="menuitem" class="item" data-testid="mod-timeout" onclick={() => chooseModeration("timeout")}>
            <Icon name="clock" size={14} />Exclure temporairement
          </button>
        {/if}
        {#if rights.kick}
          <button type="button" role="menuitem" class="item danger" data-testid="mod-kick" onclick={() => chooseModeration("kick")}>
            <Icon name="logout" size={14} />Expulser
          </button>
        {/if}
        {#if rights.ban}
          <button type="button" role="menuitem" class="item danger" data-testid="mod-ban" onclick={() => chooseModeration("ban")}>
            <Icon name="ban" size={14} />Bannir
          </button>
        {/if}
      {/if}
      {#if identifier !== null}
        <div class="separator" role="separator"></div>
        <button type="button" role="menuitem" class="item" data-testid="popout-menu-copy-id" onclick={copyId}>
          <Icon name="copy" size={14} />Copier l'identifiant
        </button>
      {/if}
    </div>
  {/if}

  <div class="scroll">
    <div class="identity">
      <button
        type="button"
        class="avatar"
        style:background={avatar === null ? accent : undefined}
        aria-label={`Voir le profil complet de ${name}`}
        data-testid="popout-avatar"
        onclick={() => full()}
        onmouseenter={() => (hoveringAvatar = true)}
        onmouseleave={() => (hoveringAvatar = false)}
      >
        {#if avatar}
          <img class="face" src={avatar} alt="" referrerpolicy="no-referrer" />
        {:else}
          <span class="face initials" style:background-color={accentColor(userId)}>{initials(name)}</span>
        {/if}
        <span class="veil" aria-hidden="true">Voir le profil</span>
        {#if decoration !== null}
          <img class="rcord-decoration" src={decoration} alt="" aria-hidden="true" data-testid="popout-decoration" />
        {/if}
        <span class="dot rcord-presence {presence}" title={PRESENCE_LABELS[presence]}></span>
      </button>
    </div>

    <div class="panel">
      <div class="names">
        <div class="name-line">
          <h2
            id={`${uid}-name`}
            class="rcord-name"
            data-name-font={look?.font}
            data-gradient={look?.gradient ? "" : undefined}
            style:color={look?.color ?? undefined}
            style:--name-from={look?.gradient ? look.color : undefined}
            style:--name-to={look?.gradient ?? undefined}
            data-testid="user-popover-name"
          >
            {name}
          </h2>
          {#if cosmetics?.tag !== undefined}
            <TagPill tag={cosmetics.tag} />
          {/if}
        </div>
        <p class="handle">
          <span>@{username}</span>
          {#if pronouns}
            <span aria-hidden="true">·</span><span data-testid="user-popover-pronouns">{pronouns}</span>
          {/if}
        </p>
        {#if system || user?.bot === true || closeFriend}
          <p class="tags">
            {#if system}
              <OfficialBadge />
            {:else if user?.bot === true}
              {#if user.official === true}
                <OfficialBadge kind="bot" />
              {/if}
              <span class="tag" data-testid="user-popover-bot">APP</span>
            {/if}
            {#if closeFriend}
              <span class="tag" data-testid="user-popover-close-badge"><Icon name="star" size={12} />Ami proche</span>
            {/if}
          </p>
        {/if}
        {#if medals.length + rankedMedals.length > 0}
          <ul class="medals" aria-label="Badges" data-testid="user-popover-badges">
            {#each medals as badge (badge)}
              <li><RcordBadge item={badge} size={22} /></li>
            {/each}
            {#each rankedMedals as entry (entry.kind)}
              <li><RcordBadge item={entry} size={22} /></li>
            {/each}
          </ul>
        {/if}
      </div>

      {#if mutualLines.length > 0}
        <div class="mutuals" data-testid="popout-mutuals">
          {#if mutuals.friends.length > 0}
            <button type="button" class="mutual" data-testid="popout-mutual-friends" onclick={() => full("friends")}>
              <span class="stack" aria-hidden="true">
                {#each friendStack.shown as friend (friend.id)}
                  {@const picture = avatarSource(friend.avatar_url)}
                  <span class="mini" style:background={picture === null ? accentColor(friend.id) : undefined}>
                    {#if picture}<img src={picture} alt="" loading="lazy" referrerpolicy="no-referrer" />{:else}{initials(displayName(friend))}{/if}
                  </span>
                {/each}
              </span>
              <span>{mutualLines[0]}</span>
            </button>
          {/if}
          {#if mutuals.guilds.length > 0}
            <button type="button" class="mutual" data-testid="popout-mutual-guilds" onclick={() => full("guilds")}>
              <span class="stack" aria-hidden="true">
                {#each guildStack.shown as guild (guild.id)}
                  {@const picture = avatarSource(guild.icon_url)}
                  <span class="mini square" style:background={picture === null ? accentColor(guild.id) : undefined}>
                    {#if picture}<img src={picture} alt="" loading="lazy" referrerpolicy="no-referrer" />{:else}{initials(guild.name)}{/if}
                  </span>
                {/each}
              </span>
              <span>{mutualLines[mutualLines.length - 1]}</span>
            </button>
          {/if}
        </div>
      {/if}

      {#if customStatus}
        <p class="status" data-testid="user-popover-status">
          {#if customStatus.emoji}
            <span class="status-emoji" aria-hidden="true">{customStatus.emoji}</span>
          {/if}
          <span>{customStatus.text ?? ""}</span>
        </p>
      {/if}

      {#if bio.segments.length > 0}
        <p class="bio" data-testid="popout-bio">
          <BioText segments={bio.segments} />
          {#if bio.clipped}
            <button type="button" class="more-link" onclick={() => full()}>Voir plus</button>
          {/if}
        </p>
      {:else if extrasLoaded && !self}
        <p class="bio empty">Aucune bio renseignée.</p>
      {/if}

      {#each rich.activities as activity (`${activity.kind}:${activity.name}`)}
        <ActivityCard {activity} />
      {/each}

      {#if silencedUntil !== null}
        <p class="silenced" role="status">Exclu temporairement jusqu'au {formatDate(silencedUntil)}</p>
      {/if}

      {#if !system && (details?.connections.length ?? 0) > 0}
        {#await import("./ProfileConnections.svelte") then loaded}
          <loaded.default
            raw={details?.connections ?? []}
            {self}
            compact
            onmore={() => full()}
            testid="popout-connections"
          />
        {:catch}
          <p class="hint" data-testid="popout-connections-offline">Les connexions ne peuvent pas s'afficher hors ligne.</p>
        {/await}
      {/if}

      {#if inGuild && !system}
        <PopoutRoles {userId} />
      {/if}

      {#if !self && !system && noteText !== null}
        <PopoutNote {userId} initial={noteText} />
      {/if}

      {#if system}
        <p class="hint" data-testid="user-popover-official">
          Compte officiel de l'instance : il publie les alertes de sécurité et les annonces, et ne reçoit aucun message.
        </p>
      {/if}

      {#if moderation !== null}
        <PopoutModeration
          {userId}
          {name}
          action={moderation}
          custom={card.intent === "timeout"}
          oncancel={() => (moderation = null)}
          ondone={(message) => {
            moderation = null;
            modDone = message;
          }}
        />
      {/if}
      {#if modDone}
        <p class="done" role="status" data-testid="mod-done">{modDone}</p>
      {/if}
    </div>
  </div>

  {#if dmAllowed}
    <div class="quick-dm">
      <div class="dm-row">
        <input
          use:formatField={{ inline: true }}
          class="dm-field"
          type="text"
          maxlength="2000"
          enterkeyhint="send"
          autocomplete="off"
          aria-label={`Envoyer un message à @${username}`}
          placeholder={`Envoyer un message à @${username}`}
          data-testid="popout-quick-dm"
          disabled={sending}
          bind:value={dmText}
          bind:this={dmField}
          oninput={() => (dmStatus = null)}
          oncompositionstart={() => (composing = true)}
          oncompositionend={() => (composing = false)}
          onkeydown={onDmKey}
        />
        <button
          type="button"
          class="emoji-toggle"
          aria-label="Ajouter un émoji"
          aria-expanded={pickerOpen}
          data-testid="emoji-button"
          onclick={() => void togglePicker()}
        >
          <Icon name="smile" size={18} />
        </button>
      </div>
      {#if pickerOpen}
        {#await import("./EmojiPicker.svelte") then picked}
          {@const Picker = picked.default}
          <Picker
            groups={[]}
            {catalog}
            onpick={insertEmoji}
            onclose={() => {
              pickerOpen = false;
              dmField?.focus();
            }}
          />
        {:catch}
          <p class="dm-status error" role="alert">Sélecteur d'émojis indisponible hors ligne : reconnectez-vous puis réessayez.</p>
        {/await}
      {/if}
      <p class="dm-status" class:error={dmStatus?.tone === "error"} role="status" data-testid="popout-quick-dm-status">
        {dmStatus?.text ?? ""}
      </p>
    </div>
  {/if}
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: var(--z-popover);
    padding: 0;
    border: 0;
    background: transparent;
    cursor: default;
  }
  .backdrop.sheet {
    background-color: var(--scrim-soft);
  }
  .card {
    --pop-bg: var(--bg-floating);
    --pop-text: var(--text-normal);
    --pop-strong: var(--text-strong);
    --pop-muted: var(--text-muted);
    --pop-panel: transparent;
    --pop-pill: var(--surface-raised);
    --pop-border: var(--border-subtle);
    --pop-cutout: var(--bg-floating);
    position: fixed;
    z-index: calc(var(--z-popover) + 1);
    display: flex;
    flex-direction: column;
    box-sizing: border-box;
    width: 340px;
    max-width: calc(100vw - 16px);
    max-height: calc(100vh - 16px);
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-xl);
    background: var(--pop-bg);
    color: var(--pop-text);
    box-shadow: var(--shadow-lg);
    outline: none;
  }
  .card.veiled {
    --pop-panel: color-mix(in srgb, var(--bg-floating) 88%, transparent);
  }
  .card.sheet {
    right: 0;
    bottom: 0;
    left: 0;
    width: 100%;
    max-width: none;
    max-height: 88vh;
    border-radius: var(--radius-xl) var(--radius-xl) 0 0;
  }
  .effect {
    position: absolute;
    inset: 0;
    z-index: 0;
    width: 100%;
    height: 100%;
    border-radius: inherit;
    object-fit: cover;
    pointer-events: none;
  }
  .banner {
    position: relative;
    z-index: 0;
    flex: none;
    height: 104px;
    border-radius: var(--radius-xl) var(--radius-xl) 0 0;
    background-position: center;
    background-size: cover;
  }
  .top-actions {
    position: absolute;
    top: 8px;
    right: 8px;
    z-index: 3;
    display: flex;
    gap: 6px;
  }
  .round {
    display: inline-grid;
    place-items: center;
    width: 32px;
    height: 32px;
    padding: 0;
    border: 1px solid var(--stage-border);
    border-radius: 50%;
    background-color: var(--stage-control-solid);
    color: var(--stage-text);
    cursor: pointer;
  }
  .round:hover:not(:disabled) {
    background-color: var(--stage-control-hover);
  }
  .round:disabled {
    opacity: 0.7;
    cursor: default;
  }
  .menu {
    position: absolute;
    top: 46px;
    right: 8px;
    z-index: 4;
    display: flex;
    flex-direction: column;
    box-sizing: border-box;
    min-width: 220px;
    max-width: calc(100% - 16px);
    padding: 6px;
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-lg);
    background-color: var(--bg-floating);
    color: var(--text-normal);
    box-shadow: var(--shadow-lg);
  }
  .item {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 32px;
    padding: 6px 8px;
    border: 0;
    border-radius: var(--radius-sm);
    background-color: transparent;
    color: var(--text-normal);
    font-size: 0.8125rem;
    text-align: left;
    cursor: pointer;
  }
  .item:hover,
  .item:focus-visible {
    background-color: var(--bg-hover);
  }
  .item.danger {
    color: var(--text-danger);
  }
  .item[aria-checked="true"] {
    color: var(--text-strong);
    font-weight: 600;
  }
  .separator {
    height: 1px;
    margin: 4px 2px;
    background-color: var(--divider);
  }
  .scroll {
    position: relative;
    z-index: 1;
    display: flex;
    flex-direction: column;
    min-height: 0;
    margin-top: -56px;
    padding-top: 12px;
    overflow-y: auto;
    overscroll-behavior: contain;
  }
  .identity {
    display: flex;
    flex: none;
    padding: 0 16px;
  }
  .avatar {
    position: relative;
    display: grid;
    place-items: center;
    width: 88px;
    height: 88px;
    padding: 0;
    border: 4px solid var(--pop-cutout);
    border-radius: 50%;
    background-color: var(--pop-cutout);
    color: var(--text-on-accent);
    font-size: 1.5rem;
    font-weight: 700;
    cursor: pointer;
    box-sizing: border-box;
  }
  .face {
    width: 80px;
    height: 80px;
    border-radius: 50%;
    object-fit: cover;
  }
  .initials {
    display: grid;
    place-items: center;
  }
  .veil {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    border-radius: 50%;
    background-color: var(--overlay);
    color: var(--text-on-accent);
    font-size: 0.6875rem;
    font-weight: 700;
    text-align: center;
    opacity: 0;
    transition: opacity var(--transition);
  }
  .avatar:hover .veil,
  .avatar:focus-visible .veil {
    opacity: 1;
  }
  .dot {
    --presence-cutout: var(--pop-cutout);
    position: absolute;
    right: 1px;
    bottom: 1px;
    z-index: 2;
    width: 18px;
    height: 18px;
    border-radius: 50%;
    background-color: var(--status-offline);
    box-shadow: 0 0 0 3px var(--pop-cutout);
  }
  .dot.online {
    background-color: var(--status-online);
  }
  .dot.idle {
    background-color: var(--status-idle);
  }
  .dot.dnd {
    background-color: var(--status-dnd);
  }
  .panel {
    display: flex;
    flex-direction: column;
    gap: 12px;
    margin: 10px 12px 12px;
    padding: 12px;
    border-radius: var(--radius-lg);
    background-color: var(--pop-panel);
    min-width: 0;
  }
  .names {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }
  .name-line {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }
  h2 {
    min-width: 0;
    margin: 0;
    overflow: hidden;
    color: var(--pop-strong);
    font-size: 1.25rem;
    line-height: 1.2;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .handle {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    margin: 0;
    color: var(--pop-text);
    font-size: 0.875rem;
  }
  .tags {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    margin: 0;
  }
  .tag {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 1px 6px;
    border: 1px solid var(--pop-border);
    border-radius: var(--radius-sm);
    background-color: var(--pop-pill);
    color: var(--pop-text);
    font-size: 0.6875rem;
    font-weight: 700;
  }
  .medals {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin: 2px 0 0;
    padding: 3px 6px;
    border-radius: var(--radius-md);
    background-color: var(--pop-pill);
    list-style: none;
    width: fit-content;
    max-width: 100%;
    box-sizing: border-box;
  }
  .mutuals {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .mutual {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 28px;
    padding: 2px 8px 2px 2px;
    border: 1px solid var(--pop-border);
    border-radius: 999px;
    background-color: var(--pop-pill);
    color: var(--pop-text);
    font-size: 0.75rem;
    cursor: pointer;
  }
  .mutual:hover {
    border-color: var(--pop-text);
  }
  .stack {
    display: inline-flex;
  }
  .mini {
    display: inline-grid;
    place-items: center;
    width: 20px;
    height: 20px;
    margin-left: -6px;
    overflow: hidden;
    border: 2px solid var(--pop-cutout);
    border-radius: 50%;
    color: var(--text-on-accent);
    font-size: 0.5rem;
    font-weight: 700;
  }
  .mini:first-child {
    margin-left: 0;
  }
  .mini.square {
    border-radius: 6px;
  }
  .mini img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .status {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    color: var(--pop-text);
    font-size: 0.875rem;
    overflow-wrap: anywhere;
  }
  .bio {
    margin: 0;
    color: var(--pop-text);
    font-size: 0.875rem;
    line-height: 1.4;
    overflow-wrap: anywhere;
  }
  .bio.empty {
    color: var(--pop-muted);
  }
  .more-link {
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--pop-strong);
    font: inherit;
    font-weight: 700;
    text-decoration: underline;
    cursor: pointer;
  }
  .silenced,
  .done,
  .hint {
    margin: 0;
    padding: 6px 8px;
    border-radius: var(--radius-md);
    background-color: var(--bg-floating);
    color: var(--text-normal);
    font-size: 0.75rem;
  }
  .quick-dm {
    position: relative;
    z-index: 2;
    display: flex;
    flex-direction: column;
    gap: 2px;
    flex: none;
    padding: 0 12px 10px;
  }
  .dm-row {
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 2px 4px 2px 0;
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-lg);
    background-color: var(--bg-input);
  }
  .dm-field {
    flex: 1;
    min-width: 0;
    min-height: 36px;
    padding: 6px 10px;
    border: 0;
    background: transparent;
    color: var(--text-normal);
    font: inherit;
    font-size: 0.875rem;
  }
  .dm-field::placeholder {
    color: var(--text-muted);
  }
  .dm-field:focus-visible {
    outline: none;
  }
  .dm-row:focus-within {
    box-shadow: 0 0 0 2px var(--focus-ring);
  }
  .emoji-toggle {
    display: inline-grid;
    place-items: center;
    width: 32px;
    height: 32px;
    padding: 0;
    border: 0;
    border-radius: var(--radius-md);
    background: transparent;
    color: var(--text-muted);
    cursor: pointer;
  }
  .emoji-toggle:hover {
    color: var(--text-strong);
  }
  .quick-dm :global(.emoji-picker) {
    right: 0;
    bottom: calc(100% + 4px);
    width: min(340px, calc(100vw - 16px));
  }
  .dm-status {
    min-height: 1rem;
    margin: 0;
    padding: 0 4px;
    border-radius: var(--radius-sm);
    color: var(--pop-text);
    font-size: 0.75rem;
  }
  .dm-status:not(:empty) {
    align-self: flex-start;
    background-color: var(--bg-floating);
    color: var(--text-normal);
  }
  .dm-status.error:not(:empty) {
    background-color: var(--bg-danger-soft);
    color: var(--text-strong);
  }
  @media (max-width: 767px) {
    .round {
      width: 40px;
      height: 40px;
    }
    .item {
      min-height: 44px;
    }
    .dm-field {
      min-height: 44px;
    }
    .emoji-toggle {
      width: 44px;
      height: 44px;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .veil {
      transition: none;
    }
  }
</style>
