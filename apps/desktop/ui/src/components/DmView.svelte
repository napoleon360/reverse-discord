<script lang="ts">
  import { onMount } from "svelte";
  import type { DmChannel, Id, Relationship, User } from "../lib/api";
  import { openContextMenu } from "../lib/contextMenu";
  import { motion } from "../lib/avatarMotion";
  import { OFFICIAL_AVATAR, accentColor, avatarPicture, displayName, handleOf, initials } from "../lib/format";
  import { officialBot, officialOnline } from "../lib/officialBot";
  import { openFullProfile } from "../lib/profileModal";
  import { presenceLine } from "../lib/richPresence";
  import { openRequests } from "../lib/messageRequests";
  import { app, isCloseFriend, scopeMuted, selectDm, showFriends } from "../lib/store";
  import { acceptFriendRequest, blockFriend, openDirectMessage, removeFriend, showSaved, toggleCloseFriend } from "../lib/sharedActions";
  import { createGroupDm, dmUnreadCount, sendFriendRequest } from "../lib/dmActions";
  import { inactiveGroupsOpen } from "../lib/panels";
  import type { PresenceStatus } from "../lib/store";
  import DmConversation from "./DmConversation.svelte";
  import InboxButton from "./InboxButton.svelte";
  import Icon from "./Icon.svelte";
  import OfficialBadge from "./OfficialBadge.svelte";
  import TagPill from "./TagPill.svelte";
  import { profileLook, shownCosmetics } from "../lib/cosmeticIds";

  type Tab = "online" | "all" | "pending" | "blocked" | "add";

  type Pending = { userId: Id; action: "remove" | "block" };

  type Props = { drawerId?: string; drawerOpen?: boolean; onnavigate?: () => void };

  let { drawerId, drawerOpen = false, onnavigate }: Props = $props();

  const TABS: ReadonlyArray<{ id: Tab; label: string }> = [
    { id: "online", label: "En ligne" },
    { id: "all", label: "Tous" },
    { id: "pending", label: "En attente" },
    { id: "blocked", label: "Ignorés et bloqués" },
    { id: "add", label: "Ajouter un ami" },
  ];
  const PRESENCE_LABELS: Record<PresenceStatus, string> = {
    online: "En ligne",
    idle: "Absent",
    dnd: "Ne pas déranger",
    offline: "Hors ligne",
  };
  const GROUP_MAX_FRIENDS = 9;

  let tab = $state<Tab>("online");
  let confirming = $state<Pending | null>(null);
  let friendName = $state("");
  let feedback = $state<{ ok: boolean; text: string } | null>(null);
  let busy = $state(false);
  let groupOpen = $state(false);
  let groupName = $state("");
  let groupMembers = $state<Id[]>([]);

  const selfId = $derived($app.user?.id ?? null);
  const friends = $derived($app.relationships.filter((entry) => entry.kind === "friend"));
  const onlineFriends = $derived(friends.filter((entry) => presenceOf(entry.user.id) !== "offline"));
  const incoming = $derived($app.relationships.filter((entry) => entry.kind === "pending_in"));
  const outgoing = $derived($app.relationships.filter((entry) => entry.kind === "pending_out"));
  const blocked = $derived($app.relationships.filter((entry) => entry.kind === "blocked"));
  const activeDm = $derived($app.dms.find((entry) => entry.id === $app.activeDmId) ?? null);
  const notesChannel = $derived($app.dms.find((entry) => entry.saved_notes === true) ?? null);
  const official = $derived($officialBot.user);
  const officialDm = $derived(
    official === null
      ? null
      : ($app.dms.find(
          (entry) =>
            entry.is_group !== true &&
            entry.saved_notes !== true &&
            entry.recipients.some((user) => user.id === official.id),
        ) ?? null),
  );
  const officialUp = $derived(official !== null && officialOnline($officialBot, $app.presences[official.id]));
  const conversations = $derived($app.dms.filter((entry) => entry.saved_notes !== true && entry.id !== officialDm?.id));
  let openingOfficial = $state(false);

  async function openOfficial(userId: Id): Promise<void> {
    if (openingOfficial) {
      return;
    }
    openingOfficial = true;
    try {
      if (officialDm !== null) {
        await selectDm(officialDm.id);
      } else {
        await openDirectMessage(userId);
      }
    } finally {
      openingOfficial = false;
    }
  }
  const notesActive = $derived(activeDm !== null && activeDm.saved_notes === true);
  const savedView = $derived(activeDm === null && $app.homeView === "saved");
  const requestsView = $derived(activeDm === null && $app.homeView === "requests");
  const requestCount = $derived(openRequests($app).length);
  const globalSearch = $derived($app.dmSearch.open && $app.dmSearch.dmId === null);

  let searchQuery = $state("");

  function submitSearch(event: SubmitEvent): void {
    event.preventDefault();
    const query = searchQuery.trim();
    if (query === "") {
      return;
    }
    const sort = $app.dmSearch.open ? $app.dmSearch.sort : "relevance";
    void import("../lib/dmSearch").then((loaded) => loaded.runDmSearch(query, sort, null));
  }

  function presenceOf(userId: Id): PresenceStatus {
    const known = $app.presences[userId] ?? "offline";
    return official !== null && userId === official.id && officialUp && known === "offline" ? "online" : known;
  }

  function others(channel: DmChannel): User[] {
    const listed = channel.recipients.filter((user) => user.id !== selfId);
    return listed.length > 0 ? listed : channel.recipients;
  }

  function title(channel: DmChannel): string {
    if (channel.saved_notes === true) {
      return "Messages enregistrés";
    }
    if (channel.is_group && channel.name) {
      return channel.name;
    }
    return others(channel)
      .map((user) => (channel.is_group ? displayName(user) : (nicknameOf(user.id) ?? displayName(user))))
      .join(", ");
  }

  function nicknameOf(userId: Id): string | null {
    return $app.relationships.find((entry) => entry.user.id === userId && entry.kind === "friend")?.nickname ?? null;
  }

  function subtitle(channel: DmChannel): string {
    if (channel.saved_notes === true) {
      return "Bloc-notes privé";
    }
    if (channel.is_group) {
      return `${channel.recipients.length} membres`;
    }
    if (channel.is_system_dm === true) {
      return "Compte officiel de l'instance";
    }
    const other = others(channel)[0];
    if (other === undefined) {
      return "";
    }
    return presenceLine($app.rich[other.id], Date.now() / 1000) ?? PRESENCE_LABELS[presenceOf(other.id)];
  }

  function headline(channel: DmChannel): string {
    const handle = channel.is_group || channel.is_system_dm === true ? "" : handleOf(others(channel)[0]);
    return [handle, subtitle(channel)].filter((part) => part !== "").join(" · ");
  }

  async function act(task: () => Promise<unknown>): Promise<void> {
    if (busy) {
      return;
    }
    busy = true;
    await task();
    busy = false;
  }

  async function addFriend(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    const name = friendName.trim();
    if (name === "" || busy) {
      return;
    }
    feedback = null;
    await act(async () => {
      const outcome = await sendFriendRequest(name);
      const relation = outcome.ok ? outcome.value : null;
      if (!outcome.ok || relation === null) {
        feedback = { ok: false, text: outcome.ok ? "La demande d'ami n'a pas pu être envoyée." : outcome.error };
      } else if (relation.kind === "friend") {
        feedback = { ok: true, text: `Vous êtes maintenant ami avec ${relation.user.username}.` };
        friendName = "";
      } else {
        feedback = { ok: true, text: `Demande envoyée à ${relation.user.username}.` };
        friendName = "";
      }
    });
  }

  function toggleGroupMember(userId: Id, event: Event): void {
    const input = event.currentTarget as HTMLInputElement;
    const kept = groupMembers.filter((id) => id !== userId);
    groupMembers = input.checked ? [...kept, userId].slice(0, GROUP_MAX_FRIENDS) : kept;
    input.checked = groupMembers.includes(userId);
  }

  async function createGroup(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (groupMembers.length < 2) {
      return;
    }
    await act(async () => {
      if (await createGroupDm(groupMembers, groupName)) {
        groupOpen = false;
        groupName = "";
        groupMembers = [];
      }
    });
  }

  let hovered = $state<string | null>(null);

  onMount(() => {
    void import("../lib/secretDm").then((loaded) => loaded.provisionIdentity());
  });
</script>

{#snippet avatar(user: User, withPresence: boolean, hovering: boolean)}
  {@const picture = user.system === true ? OFFICIAL_AVATAR : avatarPicture(user.avatar_url, { motion: $motion, hovering })}
  <span class="avatar" style:background={picture === null ? accentColor(user.id) : undefined}>
    {#if picture}
      <img src={picture} alt="" loading="lazy" referrerpolicy="no-referrer" />
    {:else}
      {initials(displayName(user))}
    {/if}
    {#if withPresence}
      <span class="dot rcord-presence {presenceOf(user.id)}"></span>
    {/if}
  </span>
{/snippet}

{#snippet person(entry: Relationship)}
  <button
    type="button"
    class="person"
    data-testid="friend-person"
    onclick={() => openFullProfile(entry.user.id)}
    onpointerenter={() => (hovered = entry.user.id)}
    onpointerleave={() => (hovered = null)}
  >
    {@render avatar(entry.user, entry.kind === "friend", hovered === entry.user.id)}
    <span class="person-text">
      <span class="sr-only">Profil de </span>
      <strong>
        {entry.kind === "friend" ? (entry.nickname ?? displayName(entry.user)) : displayName(entry.user)}
        {#if entry.kind === "friend" && entry.nickname}
          <span class="real-name" data-testid="friend-real-name">{displayName(entry.user)}</span>
        {/if}
        {#if entry.kind === "friend" && isCloseFriend($app, entry.user.id)}
          <span class="close-badge" title="Ami proche" data-testid="close-friend-badge">
            <Icon name="star" size={12} />
            <span class="sr-only">Ami proche</span>
          </span>
        {/if}
      </strong>
      <span class="muted">
        {#if entry.kind === "friend"}
          {presenceLine($app.rich[entry.user.id], Date.now() / 1000) ?? PRESENCE_LABELS[presenceOf(entry.user.id)]}
        {:else}
          {#if handleOf(entry.user) !== ""}<bdi data-testid="friend-handle">{handleOf(entry.user)}</bdi>{" · "}{/if}{#if entry.kind === "pending_in"}Demande d'ami reçue{:else if entry.kind === "pending_out"}Demande d'ami envoyée{:else}Bloqué{/if}
        {/if}
      </span>
    </span>
  </button>
{/snippet}

{#snippet friendRow(entry: Relationship)}
  {@const starred = isCloseFriend($app, entry.user.id)}
  <li
    data-testid="friend-row"
    data-user-id={entry.user.id}
    oncontextmenu={(event) => openContextMenu(event, { kind: "member", userId: entry.user.id })}
  >
    {@render person(entry)}
    <span class="row-actions">
      <button
        type="button"
        class="star"
        class:on={starred}
        disabled={busy}
        aria-pressed={starred}
        aria-label={starred
          ? `Retirer ${displayName(entry.user)} des amis proches`
          : `Ajouter ${displayName(entry.user)} aux amis proches (contourne Ne pas déranger)`}
        title="Ami proche (contourne NPD)"
        data-testid="close-friend-toggle"
        onclick={() => void act(() => toggleCloseFriend(entry.user.id))}
      >
        <Icon name="star" size={14} />
      </button>
      <button
        type="button"
        class="secondary"
        title="Surnom d'ami (visible de vous seul)"
        aria-label={`Modifier le surnom d'ami de ${displayName(entry.user)}`}
        data-testid="friend-nickname-edit"
        onclick={() => openFullProfile(entry.user.id, null, "nickname")}
      >
        <Icon name="pencil" size={14} />
      </button>
      <button
        type="button"
        disabled={busy}
        onclick={() => void act(() => openDirectMessage(entry.user.id))}
      >
        Message
      </button>
      <button
        type="button"
        class="secondary"
        disabled={busy}
        title="Conversation secrète chiffrée de bout en bout"
        aria-label={`Conversation secrète avec ${displayName(entry.user)}`}
        data-testid="friend-secret-dm"
        onclick={() => void act(() => import("../lib/secretDm").then((loaded) => loaded.startSecretConversation(entry.user.id)))}
      >
        <Icon name="lock" size={14} />
      </button>
      {#if confirming !== null && confirming.userId === entry.user.id}
        <span class="confirm" role="group" aria-label={`Confirmer l'action sur ${displayName(entry.user)}`} data-testid="friend-confirm">
          <button
            type="button"
            class="danger"
            disabled={busy}
            data-testid={confirming.action === "block" ? "friend-block-confirm" : "friend-remove-confirm"}
            onclick={() => {
              const chosen = confirming;
              confirming = null;
              if (chosen !== null) {
                void act(() => (chosen.action === "block" ? blockFriend(chosen.userId) : removeFriend(chosen.userId)));
              }
            }}
          >
            {confirming.action === "block" ? "Confirmer : Bloquer" : "Confirmer : Retirer"}
          </button>
          <button type="button" class="secondary" data-testid="friend-confirm-cancel" onclick={() => (confirming = null)}>
            Annuler
          </button>
        </span>
      {:else}
        <button
          type="button"
          class="secondary"
          disabled={busy}
          data-testid="friend-remove"
          onclick={() => (confirming = { userId: entry.user.id, action: "remove" })}
        >
          Retirer
        </button>
        <button
          type="button"
          class="danger"
          disabled={busy}
          data-testid="friend-block"
          onclick={() => (confirming = { userId: entry.user.id, action: "block" })}
        >
          Bloquer
        </button>
      {/if}
    </span>
  </li>
{/snippet}

<div class="home">
  <nav class="sidebar" class:open={drawerOpen} id={drawerId} aria-label="Messages privés">
    <button
      type="button"
      class="entry friends-entry"
      class:active={activeDm === null && !savedView && !requestsView}
      aria-current={activeDm === null && !savedView && !requestsView ? "page" : undefined}
      onclick={() => {
        showFriends();
        onnavigate?.();
      }}
    >
      <span class="glyph" aria-hidden="true"><Icon name="users" size={18} /></span>
      <span class="entry-text"><strong>Amis</strong></span>
      {#if incoming.length > 0}
        <span class="badge" aria-label={incoming.length > 1 ? `${incoming.length} demandes en attente` : "1 demande en attente"}>
          {incoming.length}
        </span>
      {/if}
    </button>
    <button
      type="button"
      class="entry friends-entry"
      class:active={savedView}
      aria-current={savedView ? "page" : undefined}
      data-testid="open-saved"
      onclick={() => {
        showSaved();
        onnavigate?.();
      }}
    >
      <span class="glyph" aria-hidden="true"><Icon name="bookmark" size={18} /></span>
      <span class="entry-text"><strong>Signets</strong></span>
    </button>
    <button
      type="button"
      class="entry friends-entry"
      class:active={requestsView}
      aria-current={requestsView ? "page" : undefined}
      data-testid="open-message-requests"
      onclick={() => {
        showSaved("requests");
        onnavigate?.();
      }}
    >
      <span class="glyph" aria-hidden="true"><Icon name="inbox" size={18} /></span>
      <span class="entry-text"><strong>Demandes de messages</strong></span>
      {#if requestCount > 0}
        <span class="count-chip" data-testid="message-requests-badge">
          {requestCount}<span class="sr-only"> en attente</span>
        </span>
      {/if}
    </button>

    <div class="section-title">
      <h2>Messages privés</h2>
      <button
        type="button"
        class="icon"
        title="Nettoyer les groupes inactifs"
        aria-label="Nettoyer les groupes inactifs"
        data-testid="open-inactive-groups"
        onclick={() => inactiveGroupsOpen.set(true)}
      >
        <Icon name="hourglass" size={16} />
      </button>
      <button
        type="button"
        class="icon"
        title="Créer un groupe"
        aria-label="Créer un groupe privé"
        aria-expanded={groupOpen}
        onclick={() => (groupOpen = !groupOpen)}
      >
        <Icon name="plus" size={16} />
      </button>
    </div>

    {#if groupOpen}
      <form class="group-form" onsubmit={createGroup}>
        <label>
          Nom du groupe
          <input type="text" bind:value={groupName} maxlength="64" placeholder="Facultatif" />
        </label>
        <fieldset>
          <legend>Amis à inviter ({groupMembers.length} / {GROUP_MAX_FRIENDS})</legend>
          {#each friends as entry (entry.user.id)}
            <label class="check">
              <input
                type="checkbox"
                checked={groupMembers.includes(entry.user.id)}
                onchange={(event) => toggleGroupMember(entry.user.id, event)}
              />
              {displayName(entry.user)}
            </label>
          {:else}
            <p class="muted">Ajoutez d'abord des amis.</p>
          {/each}
        </fieldset>
        <button type="submit" disabled={busy || groupMembers.length < 2}>Créer le groupe</button>
      </form>
    {/if}

    <ul class="conversations">
      <li>
        <button
          type="button"
          class="entry notes-entry"
          class:active={notesActive}
          aria-current={notesActive ? "page" : undefined}
          data-testid="saved-notes-entry"
          data-dm-id={notesChannel?.id}
          oncontextmenu={(event) => {
            if (notesChannel !== null) {
              openContextMenu(event, { kind: "dm", dmId: notesChannel.id });
            }
          }}
          onclick={() => {
            void import("../lib/savedNotes").then((loaded) => loaded.openSavedNotes());
            onnavigate?.();
          }}
        >
          <span class="glyph notes" aria-hidden="true"><Icon name="notebook" size={18} /></span>
          <span class="entry-text">
            <strong>Messages enregistrés</strong>
            <span class="muted">Bloc-notes privé</span>
          </span>
          {#if notesChannel !== null && dmUnreadCount($app, notesChannel.id) > 0}
            <span class="badge">{dmUnreadCount($app, notesChannel.id)}</span>
          {/if}
        </button>
      </li>
      {#if official !== null}
        {@const bot = official}
        {@const botUnread = officialDm === null ? 0 : dmUnreadCount($app, officialDm.id)}
        {@const botActive = officialDm !== null && officialDm.id === $app.activeDmId}
        <li>
          <button
            type="button"
            class="entry"
            class:active={botActive}
            class:unread={botUnread > 0}
            aria-current={botActive ? "page" : undefined}
            data-testid="official-bot-entry"
            data-dm-id={officialDm?.id}
            disabled={openingOfficial}
            onpointerenter={() => (hovered = bot.id)}
            onpointerleave={() => (hovered = null)}
            oncontextmenu={(event) => {
              if (officialDm !== null) {
                openContextMenu(event, { kind: "dm", dmId: officialDm.id });
              }
            }}
            onclick={() => {
              void openOfficial(bot.id);
              onnavigate?.();
            }}
          >
            {@render avatar(bot, true, hovered === bot.id)}
            <span class="entry-text">
              <strong>{displayName(bot, bot.id)}</strong>
              <span class="muted">{officialUp ? "Aide et commandes" : "Injoignable pour le moment"}</span>
            </span>
            <OfficialBadge compact kind="bot" />
            {#if botUnread > 0}
              <span class="badge" aria-label={botUnread > 1 ? `${botUnread} messages non lus` : "1 message non lu"}>{botUnread}</span>
            {/if}
          </button>
        </li>
      {/if}
      {#each conversations as channel (channel.id)}
        {@const unread = dmUnreadCount($app, channel.id)}
        {@const first = others(channel)[0]}
        {@const worn = channel.is_group || first === undefined ? undefined : shownCosmetics(first.cosmetics, $profileLook, false)?.tag}
        <li>
          <button
            type="button"
            class="entry"
            class:active={channel.id === $app.activeDmId}
            class:unread={unread > 0}
            aria-current={channel.id === $app.activeDmId ? "page" : undefined}
            data-testid="dm-entry"
            data-dm-id={channel.id}
            onpointerenter={() => (hovered = channel.id)}
            onpointerleave={() => (hovered = null)}
            oncontextmenu={(event) => openContextMenu(event, { kind: "dm", dmId: channel.id })}
            onclick={() => {
              void selectDm(channel.id);
              onnavigate?.();
            }}
          >
            {#if channel.is_group || first === undefined}
              {@const groupIcon = avatarPicture(channel.icon_url, { motion: $motion, hovering: hovered === channel.id })}
              {#if groupIcon}
                <span class="avatar" data-testid="dm-group-icon">
                  <img src={groupIcon} alt="" loading="lazy" referrerpolicy="no-referrer" />
                </span>
              {:else}
                <span class="glyph group" aria-hidden="true"><Icon name="users" size={18} /></span>
              {/if}
            {:else}
              {@render avatar(first, true, hovered === channel.id)}
            {/if}
            <span class="entry-text">
              <span class="title-line">
                <strong>
                  {title(channel)}
                  {#if !channel.is_group && first !== undefined && nicknameOf(first.id) !== null}
                    <span class="real-name">{displayName(first)}</span>
                  {/if}
                </strong>
                {#if worn !== undefined}<TagPill tag={worn} inert />{/if}
              </span>
              <span class="muted">{subtitle(channel)}</span>
            </span>
            {#if channel.is_system_dm === true}
              <OfficialBadge compact />
            {:else if !channel.is_group && first?.bot === true && first.official === true}
              <OfficialBadge compact kind="bot" />
            {/if}
            {#if scopeMuted($app, "dm", channel.id)}
              <span class="call-mark" title="Son coupé" data-testid="dm-muted-mark">
                <Icon name="bell-off" size={14} />
                <span class="sr-only">Son coupé</span>
              </span>
            {/if}
            {#if channel.is_encrypted}
              <span class="call-mark" title="Conversation secrète" data-testid="dm-secret-mark">
                <Icon name="lock" size={14} />
                <span class="sr-only">Conversation secrète</span>
              </span>
            {/if}
            {#if $app.calls[channel.id]}
              <span class="call-mark" title="Appel en cours" data-testid="dm-call-indicator">
                <Icon name="phone" size={14} />
                <span class="sr-only">Appel en cours</span>
              </span>
            {/if}
            {#if unread > 0}
              <span class="badge" aria-label={unread > 1 ? `${unread} messages non lus` : "1 message non lu"}>{unread}</span>
            {/if}
          </button>
        </li>
      {:else}
        <li class="muted empty">Aucune conversation pour l'instant.</li>
      {/each}
    </ul>
    <div class="plugin-slot" data-plugin-slot="sidebar"></div>
  </nav>

  <section class="main">
    {#if activeDm}
      <DmConversation
        channel={activeDm}
        title={title(activeDm)}
        subtitle={headline(activeDm)}
      />
    {:else if savedView}
      {#await import("./SavedMessages.svelte") then loaded}
        {@const Saved = loaded.default}
        <Saved />
      {:catch}
        <p class="ui-hint lazy-offline" role="status" data-testid="lazy-offline">Messages enregistrés indisponible hors ligne : reconnectez-vous puis réessayez.</p>
      {/await}
    {:else if requestsView}
      {#await import("./MessageRequests.svelte") then loaded}
        <loaded.default />
      {:catch}
        <p class="ui-hint lazy-offline" role="status" data-testid="lazy-offline">Demandes de messages indisponibles hors ligne : reconnectez-vous puis réessayez.</p>
      {/await}
    {:else}
      <header class="tabs ui-glass">
        <h2><Icon name="users" size={20} /><span>Amis</span></h2>
        <form class="search search-box" role="search" onsubmit={submitSearch}>
          <input
            type="search"
            bind:value={searchQuery}
            maxlength="256"
            placeholder="Rechercher dans les messages privés"
            aria-label="Rechercher dans tous les messages privés"
            aria-keyshortcuts="Control+F"
            data-testid="dm-global-search"
          />
          <button type="submit" title="Rechercher" disabled={searchQuery.trim() === ""}>
            <Icon name="search" size={16} />
            <span class="sr-only">Rechercher</span>
          </button>
        </form>
        <div role="tablist" aria-label="Filtrer les amis">
          {#each TABS as entry (entry.id)}
            <button
              type="button"
              role="tab"
              class="tab"
              class:active={tab === entry.id}
              class:accent={entry.id === "add"}
              aria-selected={tab === entry.id}
              onclick={() => (tab = entry.id)}
            >
              {entry.label}
              {#if entry.id === "pending" && incoming.length > 0}
                <span class="badge">{incoming.length}</span>
              {/if}
              {#if entry.id === "blocked" && blocked.length + $app.ignoredUsers.length > 0}
                <span class="count-chip">{blocked.length + $app.ignoredUsers.length}</span>
              {/if}
            </button>
          {/each}
        </div>
        <span class="plugin-slot" data-plugin-slot="toolbar"></span>
        <InboxButton />
      </header>

      {#if globalSearch}
        <div class="search-page">
          {#await import("./DmSearchResults.svelte") then loaded}
            {@const Results = loaded.default}
            <Results />
          {:catch}
            <p class="ui-hint lazy-offline" role="status" data-testid="lazy-offline">Recherche indisponible hors ligne : reconnectez-vous puis réessayez.</p>
          {/await}
        </div>
      {:else}
      <div class="friends-body">
      <div class="panel" role="tabpanel">
        {#if $app.settings.ui.message_requests_offer === true}
          {#await import("./RequestsOffer.svelte") then loaded}
            <loaded.default />
          {:catch}
            <span class="sr-only">Module indisponible hors ligne.</span>
          {/await}
        {/if}
        {#if tab === "online"}
          <h3>En ligne — {onlineFriends.length}</h3>
          <ul class="people">
            {#each onlineFriends as entry (entry.user.id)}
              {@render friendRow(entry)}
            {:else}
              <li class="muted empty">Aucun ami en ligne pour le moment.</li>
            {/each}
          </ul>
        {:else if tab === "all"}
          <h3>Tous les amis — {friends.length}</h3>
          <ul class="people">
            {#each friends as entry (entry.user.id)}
              {@render friendRow(entry)}
            {:else}
              <li class="muted empty">Vous n'avez pas encore d'amis. Ajoutez-en un !</li>
            {/each}
          </ul>
        {:else if tab === "blocked"}
          <h3>Bloqués — {blocked.length}</h3>
          <ul class="people" data-testid="blocked-list">
            {#each blocked as entry (entry.user.id)}
              <li data-testid="blocked-row" data-user-id={entry.user.id}>
                {@render person(entry)}
                <span class="row-actions">
                  <button
                    type="button"
                    class="secondary"
                    disabled={busy}
                    data-testid="blocked-unblock"
                    onclick={() => void act(() => removeFriend(entry.user.id))}
                  >
                    Débloquer
                  </button>
                </span>
              </li>
            {:else}
              <li class="muted empty">Vous n'avez bloqué personne.</li>
            {/each}
          </ul>
          {#await import("./IgnoredList.svelte") then loaded}
            <loaded.default />
          {:catch}
            <p class="ui-hint lazy-offline" role="status" data-testid="lazy-offline">Liste des personnes ignorées indisponible hors ligne : reconnectez-vous puis réessayez.</p>
          {/await}
        {:else if tab === "pending"}
          <h3>Demandes reçues — {incoming.length}</h3>
          <ul class="people">
            {#each incoming as entry (entry.user.id)}
              <li>
                {@render person(entry)}
                <span class="row-actions">
                  <button
                    type="button"
                    disabled={busy}
                    onclick={() => void act(() => acceptFriendRequest(entry.user.id))}
                  >
                    Accepter
                  </button>
                  <button
                    type="button"
                    class="secondary"
                    disabled={busy}
                    onclick={() => void act(() => removeFriend(entry.user.id))}
                  >
                    Refuser
                  </button>
                </span>
              </li>
            {:else}
              <li class="muted empty">Aucune demande en attente.</li>
            {/each}
          </ul>
          <h3>Demandes envoyées — {outgoing.length}</h3>
          <ul class="people">
            {#each outgoing as entry (entry.user.id)}
              <li>
                {@render person(entry)}
                <span class="row-actions">
                  <button
                    type="button"
                    class="secondary"
                    disabled={busy}
                    onclick={() => void act(() => removeFriend(entry.user.id))}
                  >
                    Annuler
                  </button>
                </span>
              </li>
            {:else}
              <li class="muted empty">Aucune demande envoyée.</li>
            {/each}
          </ul>
        {:else}
          <h3>Ajouter un ami</h3>
          <p class="muted">Saisissez le nom d'utilisateur exact de la personne à ajouter.</p>
          <form class="add-form" onsubmit={addFriend}>
            <input
              type="text"
              bind:value={friendName}
              maxlength="32"
              placeholder="nom_utilisateur"
              aria-label="Nom d'utilisateur"
              autocomplete="off"
            />
            <button type="submit" disabled={busy || friendName.trim() === ""}>
              Envoyer une demande d'ami
            </button>
          </form>
          {#if feedback}
            <p class="feedback" class:ok={feedback.ok} role="status">{feedback.text}</p>
          {/if}
        {/if}
      </div>
      <aside class="active-column" aria-label="Activité en cours">
        {#await import("./ActiveNowPanel.svelte") then loaded}
          <loaded.default />
        {:catch}
          <span class="sr-only">Module indisponible hors ligne.</span>
        {/await}
      </aside>
      </div>
      {/if}
    {/if}
  </section>
</div>

<style>
  .plugin-slot {
    display: contents;
  }
  .home {
    display: grid;
    grid-template-columns: var(--sidebar-width) minmax(0, 1fr);
    min-height: 0;
    height: 100%;
  }
  .sidebar {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-height: 0;
    padding: 12px 8px calc(var(--dock-space, 0px) + 12px);
    overflow-y: auto;
    background: var(--bg-secondary);
  }
  .entry {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    padding: 6px 8px;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--text-muted);
    text-align: left;
    cursor: pointer;
  }
  .entry:hover {
    background: var(--bg-hover);
  }
  .entry.active {
    background: var(--bg-selected);
    color: var(--text-selected);
  }
  .entry.active .muted {
    color: var(--text-muted);
  }
  .entry.unread {
    color: var(--text-strong);
  }
  .entry-text,
  .person-text {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }
  .title-line {
    display: flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
  }
  .entry-text strong,
  .entry-text .muted,
  .person-text strong,
  .person-text .muted {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .glyph {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 32px;
    height: 32px;
    border-radius: 50%;
    background: var(--bg-input);
  }
  .section-title {
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 8px 8px 0;
  }
  h3,
  .section-title h2 {
    flex: 1;
    min-width: 0;
    margin: 0;
    color: var(--text-faint);
    font-size: 0.6875rem;
    text-transform: uppercase;
  }
  .icon {
    width: 22px;
    height: 22px;
    padding: 0;
    border: 0;
    border-radius: 4px;
    background: transparent;
    color: var(--text-muted);
    font-size: 1rem;
    cursor: pointer;
  }
  .icon:hover {
    background: var(--bg-selected);
    color: var(--text-selected);
  }
  .conversations {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .conversations > li {
    min-width: 0;
  }
  .confirm {
    display: inline-flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .count-chip {
    margin-left: 4px;
    color: var(--text-muted);
    font-size: 0.75rem;
    font-variant-numeric: tabular-nums;
  }
  .people {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .avatar {
    position: relative;
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 32px;
    height: 32px;
    border-radius: 50%;
    color: var(--text-on-accent);
    font-size: 0.75rem;
    font-weight: 600;
  }
  .avatar img {
    width: 100%;
    height: 100%;
    border-radius: 50%;
    object-fit: cover;
  }
  .dot {
    position: absolute;
    right: -2px;
    bottom: -2px;
    width: 10px;
    height: 10px;
    border: 2px solid var(--presence-cutout);
    border-radius: 50%;
    background: var(--status-offline);
    --presence-cutout: var(--bg-secondary);
  }
  .dot.online {
    background: var(--status-online);
  }
  .dot.idle {
    background: var(--status-idle);
  }
  .dot.dnd {
    background: var(--status-dnd);
  }
  .call-mark {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 1.5rem;
    height: 1.5rem;
    border-radius: 50%;
    background-color: var(--bg-success-soft);
    color: var(--text-success);
  }
  .badge {
    flex: none;
    min-width: 18px;
    padding: 1px 5px;
    border-radius: 9px;
    background: var(--danger);
    color: var(--text-on-accent);
    font-size: 0.6875rem;
    font-weight: 700;
    text-align: center;
  }
  .muted {
    color: var(--text-faint);
    font-size: 0.75rem;
  }
  .empty {
    padding: 12px 8px;
    font-size: 0.8125rem;
  }
  .group-form {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 8px;
    border-radius: 8px;
    background: var(--bg-secondary-alt);
  }
  .group-form label {
    display: flex;
    flex-direction: column;
    gap: 4px;
    color: var(--text-muted);
    font-size: 0.75rem;
  }
  .group-form fieldset {
    display: flex;
    flex-direction: column;
    gap: 4px;
    max-height: 160px;
    margin: 0;
    padding: 6px;
    overflow-y: auto;
    border: 1px solid var(--border-subtle);
    border-radius: 6px;
  }
  .group-form legend {
    padding: 0 4px;
    color: var(--text-faint);
    font-size: 0.6875rem;
  }
  .group-form .check {
    flex-direction: row;
    align-items: center;
    gap: 6px;
    color: var(--text-normal);
  }
  input[type="text"] {
    padding: 8px;
    border: 0;
    border-radius: 6px;
    background: var(--bg-tertiary);
    color: var(--text-strong);
  }
  .main {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    border-left: 1px solid var(--border-subtle);
    background: var(--bg-primary);
  }
  .search-page {
    display: flex;
    flex: 1;
    min-height: 0;
  }
  .tabs {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 12px;
    padding: 10px 16px;
    border-bottom: 1px solid var(--border-subtle);
  }
  h2 {
    margin: 0;
    font-size: 1rem;
  }
  [role="tablist"] {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .tab {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 4px 10px;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--text-muted);
    cursor: pointer;
  }
  .tab:hover {
    background: var(--bg-hover);
  }
  .tab.active {
    background: var(--bg-selected);
    color: var(--text-selected);
  }
  .tab.accent {
    background: var(--success);
    color: var(--text-on-accent);
  }
  .tab.accent.active {
    background: transparent;
    color: var(--text-success);
  }
  .panel {
    flex: 1;
    min-width: 0;
    min-height: 0;
    padding: 16px;
    overflow-y: auto;
  }
  .friends-body {
    display: flex;
    flex: 1;
    min-height: 0;
  }
  .active-column {
    flex: none;
    width: 340px;
    min-height: 0;
    overflow-y: auto;
    border-left: 1px solid var(--border-subtle);
  }
  .real-name {
    margin-left: 6px;
    color: var(--text-faint);
    font-size: 0.75rem;
    font-weight: 500;
  }
  @media (max-width: 1099px) {
    .active-column {
      display: none;
    }
  }
  .panel h3 {
    margin: 12px 0 8px;
  }
  .panel h3:first-child {
    margin-top: 0;
  }
  .people li {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 8px;
    border-top: 1px solid var(--border-muted);
  }
  .people li.empty {
    border-top: 0;
  }
  .person {
    display: flex;
    flex: 1;
    align-items: center;
    gap: 10px;
    min-width: 0;
    padding: 0;
    border: 0;
    background: transparent;
    color: inherit;
    text-align: left;
    cursor: pointer;
  }
  .row-actions {
    display: flex;
    flex: none;
    gap: 6px;
  }
  .row-actions button,
  .add-form button,
  .group-form button {
    padding: 6px 10px;
    border: 0;
    border-radius: 6px;
    background: var(--accent);
    color: var(--text-on-accent);
    font-size: 0.8125rem;
    cursor: pointer;
  }
  button.secondary {
    background: var(--button-secondary-bg);
  }
  button.danger {
    background: var(--danger);
  }
  button:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .add-form {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-top: 12px;
  }
  .add-form input {
    flex: 1;
    min-width: 200px;
  }
  .feedback {
    margin: 12px 0 0;
    color: var(--text-danger);
    font-size: 0.8125rem;
  }
  .feedback.ok {
    color: var(--text-success);
  }
  .entry {
    border-radius: var(--radius-md);
    transition:
      background-color var(--transition),
      color var(--transition);
  }
  .glyph {
    background-color: var(--bg-selected);
    color: var(--text-strong);
  }
  .glyph.notes {
    background-color: var(--bg-accent-soft);
    color: var(--text-accent);
  }
  .entry.active .glyph {
    background-color: var(--accent);
    background-image: var(--accent-gradient);
    color: var(--text-on-accent);
  }
  .icon {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 1.5rem;
    height: 1.5rem;
    border-radius: var(--radius-sm);
    transition:
      background-color var(--transition),
      color var(--transition);
  }
  .group-form {
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
  }
  input[type="text"] {
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-md);
    background-color: var(--surface-inset);
  }
  .tabs {
    position: relative;
    z-index: 3;
    box-sizing: border-box;
    min-height: var(--header-height);
    margin: 8px 12px 0;
    padding: 6px 10px 6px 14px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    box-shadow: var(--shadow-md);
  }
  .tabs h2 {
    display: flex;
    align-items: center;
    gap: 8px;
    padding-right: 12px;
    border-right: 1px solid var(--border-muted);
    color: var(--text-strong);
    font-weight: 700;
  }
  .tab {
    padding: 5px 12px;
    border-radius: var(--radius-md);
    font-weight: 600;
    transition:
      background-color var(--transition),
      color var(--transition);
  }
  .tab.active {
    background-color: var(--bg-accent-soft);
    color: var(--text-strong);
  }
  .panel {
    padding: 16px 20px;
  }
  .people li {
    border-top: 0;
    border-radius: var(--radius-md);
    transition: background-color var(--transition);
  }
  .people li:hover {
    background-color: var(--bg-hover);
  }
  .row-actions button,
  .add-form button,
  .group-form button {
    min-height: 1.875rem;
    padding: 5px 12px;
    border: 1px solid transparent;
    border-radius: var(--radius-md);
    background-color: var(--accent);
    background-image: var(--accent-gradient);
    font-weight: 600;
    cursor: pointer;
    transition:
      border-color var(--transition),
      box-shadow var(--transition);
  }
  .row-actions button:hover:not(:disabled),
  .add-form button:hover:not(:disabled),
  .group-form button:hover:not(:disabled) {
    box-shadow: 0 0 0 3px var(--glow-brand);
  }
  .row-actions button.secondary {
    border-color: var(--border-muted);
    background-color: var(--bg-hover);
    background-image: none;
    color: var(--text-normal);
  }
  .row-actions button.danger {
    background-color: var(--danger);
    background-image: none;
  }
  .row-actions button.star {
    display: inline-flex;
    align-items: center;
    border-color: var(--border-muted);
    background-color: var(--bg-hover);
    background-image: none;
    color: var(--text-muted);
  }
  .row-actions button.star.on {
    border-color: var(--warning);
    color: var(--warning);
  }
  .close-badge {
    display: inline-flex;
    margin-left: 4px;
    color: var(--warning);
    vertical-align: -1px;
  }
  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
  @media (max-width: 767px) {
    .row-actions button,
    .add-form button,
    .group-form button {
      min-height: 44px;
    }
    .section-title .icon {
      width: 44px;
      height: 44px;
    }
    .home {
      grid-template-columns: minmax(0, 1fr);
    }
    .sidebar {
      position: fixed;
      top: 0;
      bottom: 0;
      left: var(--rail-width);
      z-index: var(--z-drawer);
      width: min(var(--sidebar-width), calc(100vw - 120px));
      visibility: hidden;
      transform: translateX(calc(-100% - 72px));
      transition:
        transform 0.2s ease,
        visibility 0s linear 0.2s;
    }
    .sidebar.open {
      visibility: visible;
      transform: none;
      box-shadow: 0 0 24px var(--shadow-high);
      transition: transform 0.2s ease;
    }
    .main {
      border-left: 0;
    }
    .people li {
      flex-wrap: wrap;
    }
    .row-actions {
      flex-wrap: wrap;
    }
    .add-form input {
      min-width: 0;
    }
  }
</style>
