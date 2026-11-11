<script lang="ts">
  import type { DmChannel, Id, Relationship, User } from "../lib/api";
  import { accentColor, displayName, initials } from "../lib/format";
  import { safeHttpUrl } from "../lib/markdown";
  import {
    acceptFriendRequest,
    app,
    blockFriend,
    createGroupDm,
    findUser,
    openDirectMessage,
    openProfile,
    postDirectMessage,
    removeFriend,
    selectDm,
    sendFriendRequest,
    showFriends,
  } from "../lib/store";
  import type { PresenceStatus } from "../lib/store";
  import Composer from "./Composer.svelte";
  import RichMessage from "./RichMessage.svelte";

  type Tab = "online" | "all" | "pending" | "add";

  const TABS: ReadonlyArray<{ id: Tab; label: string }> = [
    { id: "online", label: "En ligne" },
    { id: "all", label: "Tous" },
    { id: "pending", label: "En attente" },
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
  let friendName = $state("");
  let feedback = $state<{ ok: boolean; text: string } | null>(null);
  let busy = $state(false);
  let groupOpen = $state(false);
  let groupName = $state("");
  let groupMembers = $state<Id[]>([]);
  let viewport = $state<HTMLDivElement | undefined>(undefined);

  const selfId = $derived($app.user?.id ?? null);
  const friends = $derived($app.relationships.filter((entry) => entry.kind === "friend"));
  const onlineFriends = $derived(friends.filter((entry) => presenceOf(entry.user.id) !== "offline"));
  const incoming = $derived($app.relationships.filter((entry) => entry.kind === "pending_in"));
  const outgoing = $derived($app.relationships.filter((entry) => entry.kind === "pending_out"));
  const blocked = $derived($app.relationships.filter((entry) => entry.kind === "blocked"));
  const activeDm = $derived($app.dms.find((entry) => entry.id === $app.activeDmId) ?? null);
  const mentionable = $derived(
    new Set((activeDm?.recipients ?? []).map((user) => user.username.toLowerCase())),
  );

  function presenceOf(userId: Id): PresenceStatus {
    return $app.presences[userId] ?? "offline";
  }

  function others(channel: DmChannel): User[] {
    const listed = channel.recipients.filter((user) => user.id !== selfId);
    return listed.length > 0 ? listed : channel.recipients;
  }

  function title(channel: DmChannel): string {
    if (channel.is_group && channel.name) {
      return channel.name;
    }
    return others(channel)
      .map((user) => displayName(user))
      .join(", ");
  }

  function subtitle(channel: DmChannel): string {
    if (channel.is_group) {
      return `${channel.recipients.length} membres`;
    }
    const other = others(channel)[0];
    if (other === undefined) {
      return "";
    }
    return other.custom_status ?? PRESENCE_LABELS[presenceOf(other.id)];
  }

  function showProfile(event: MouseEvent, userId: Id): void {
    openProfile(userId, event.clientX, event.clientY);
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
      const relation = await sendFriendRequest(name);
      if (relation === null) {
        feedback = { ok: false, text: "La demande n'a pas pu être envoyée." };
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

  $effect(() => {
    const count = $app.dmMessages.length;
    if (viewport && count > 0) {
      viewport.scrollTop = viewport.scrollHeight;
    }
  });
</script>

{#snippet avatar(user: User, withPresence: boolean)}
  {@const picture = safeHttpUrl(user.avatar_url)}
  <span class="avatar" style:background={picture === null ? accentColor(user.id) : undefined}>
    {#if picture}
      <img src={picture} alt="" loading="lazy" referrerpolicy="no-referrer" />
    {:else}
      {initials(displayName(user))}
    {/if}
    {#if withPresence}
      <span class="dot {presenceOf(user.id)}"></span>
    {/if}
  </span>
{/snippet}

{#snippet person(entry: Relationship)}
  <button
    type="button"
    class="person"
    aria-label={`Profil de ${displayName(entry.user)}`}
    onclick={(event) => showProfile(event, entry.user.id)}
  >
    {@render avatar(entry.user, entry.kind === "friend")}
    <span class="person-text">
      <strong>{displayName(entry.user)}</strong>
      <span class="muted">
        {#if entry.kind === "friend"}
          {entry.user.custom_status ?? PRESENCE_LABELS[presenceOf(entry.user.id)]}
        {:else if entry.kind === "pending_in"}
          Demande d'ami reçue
        {:else if entry.kind === "pending_out"}
          Demande d'ami envoyée
        {:else}
          Bloqué
        {/if}
      </span>
    </span>
  </button>
{/snippet}

{#snippet friendRow(entry: Relationship)}
  <li>
    {@render person(entry)}
    <span class="row-actions">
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
        onclick={() => void act(() => removeFriend(entry.user.id))}
      >
        Retirer
      </button>
      <button
        type="button"
        class="danger"
        disabled={busy}
        onclick={() => void act(() => blockFriend(entry.user.id))}
      >
        Bloquer
      </button>
    </span>
  </li>
{/snippet}

<div class="home">
  <nav class="sidebar" aria-label="Messages privés">
    <button
      type="button"
      class="entry friends-entry"
      class:active={activeDm === null}
      aria-current={activeDm === null ? "page" : undefined}
      onclick={showFriends}
    >
      <span class="glyph" aria-hidden="true">👥</span>
      <span class="entry-text"><strong>Amis</strong></span>
      {#if incoming.length > 0}
        <span class="badge" aria-label={`${incoming.length} demandes en attente`}>
          {incoming.length}
        </span>
      {/if}
    </button>

    <div class="section-title">
      <h3>Messages privés</h3>
      <button
        type="button"
        class="icon"
        title="Créer un groupe"
        aria-label="Créer un groupe privé"
        aria-expanded={groupOpen}
        onclick={() => (groupOpen = !groupOpen)}
      >
        +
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
      {#each $app.dms as channel (channel.id)}
        {@const unread = $app.dmUnread[channel.id] ?? 0}
        {@const first = others(channel)[0]}
        <li>
          <button
            type="button"
            class="entry"
            class:active={channel.id === $app.activeDmId}
            aria-current={channel.id === $app.activeDmId ? "page" : undefined}
            onclick={() => void selectDm(channel.id)}
          >
            {#if channel.is_group || first === undefined}
              <span class="glyph group" aria-hidden="true">👪</span>
            {:else}
              {@render avatar(first, true)}
            {/if}
            <span class="entry-text">
              <strong>{title(channel)}</strong>
              <span class="muted">{subtitle(channel)}</span>
            </span>
            {#if unread > 0}
              <span class="badge" aria-label={`${unread} messages non lus`}>{unread}</span>
            {/if}
          </button>
        </li>
      {:else}
        <li class="muted empty">Aucune conversation pour l'instant.</li>
      {/each}
    </ul>
  </nav>

  <section class="main">
    {#if activeDm}
      <header class="conversation-header">
        <h2>{activeDm.is_group ? "👪" : "@"} {title(activeDm)}</h2>
        <span class="muted">{subtitle(activeDm)}</span>
      </header>
      <div class="messages" bind:this={viewport}>
        {#each $app.dmMessages as message (message.id)}
          {@const author = findUser($app, message.author_id)}
          <RichMessage
            id={message.id}
            content={message.content}
            edited={message.edited}
            authorName={displayName(author, message.author_id)}
            avatarUrl={author?.avatar_url ?? null}
            accent={accentColor(message.author_id)}
            {mentionable}
            selfName={$app.user?.username ?? null}
            onauthor={(event) => showProfile(event, message.author_id)}
          />
        {:else}
          <p class="muted empty">
            C'est le début de votre conversation avec {title(activeDm)}.
          </p>
        {/each}
      </div>
      <Composer
        placeholder={`Envoyer un message à ${title(activeDm)}`}
        label="Message privé"
        onsend={postDirectMessage}
      />
    {:else}
      <header class="tabs">
        <h2>Amis</h2>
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
            </button>
          {/each}
        </div>
      </header>

      <div class="panel" role="tabpanel">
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
          {#if blocked.length > 0}
            <h3>Bloqués — {blocked.length}</h3>
            <ul class="people">
              {#each blocked as entry (entry.user.id)}
                <li>
                  {@render person(entry)}
                  <span class="row-actions">
                    <button
                      type="button"
                      class="secondary"
                      disabled={busy}
                      onclick={() => void act(() => removeFriend(entry.user.id))}
                    >
                      Débloquer
                    </button>
                  </span>
                </li>
              {/each}
            </ul>
          {/if}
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
    {/if}
  </section>
</div>

<style>
  .home {
    display: grid;
    grid-template-columns: 240px minmax(0, 1fr);
    min-height: 0;
    height: 100%;
  }
  .sidebar {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-height: 0;
    padding: 12px 8px;
    overflow-y: auto;
    background: #2b2d31;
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
    color: #b5bac1;
    text-align: left;
    cursor: pointer;
  }
  .entry:hover {
    background: #35373c;
  }
  .entry.active {
    background: #404249;
    color: #fff;
  }
  .entry-text,
  .person-text {
    display: flex;
    flex: 1;
    flex-direction: column;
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
    background: #383a40;
  }
  .section-title {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 8px 8px 0;
  }
  h3 {
    margin: 0;
    color: #949ba4;
    font-size: 11px;
    text-transform: uppercase;
  }
  .icon {
    width: 22px;
    height: 22px;
    padding: 0;
    border: 0;
    border-radius: 4px;
    background: transparent;
    color: #b5bac1;
    font-size: 16px;
    cursor: pointer;
  }
  .icon:hover {
    background: #404249;
    color: #fff;
  }
  .conversations,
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
    color: #fff;
    font-size: 12px;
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
    border: 2px solid #2b2d31;
    border-radius: 50%;
    background: #80848e;
  }
  .dot.online {
    background: #23a559;
  }
  .dot.idle {
    background: #f0b232;
  }
  .dot.dnd {
    background: #f23f43;
  }
  .badge {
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
  .muted {
    color: #949ba4;
    font-size: 12px;
  }
  .empty {
    padding: 12px 8px;
    font-size: 13px;
  }
  .group-form {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 8px;
    border-radius: 8px;
    background: #232428;
  }
  .group-form label {
    display: flex;
    flex-direction: column;
    gap: 4px;
    color: #b5bac1;
    font-size: 12px;
  }
  .group-form fieldset {
    display: flex;
    flex-direction: column;
    gap: 4px;
    max-height: 160px;
    margin: 0;
    padding: 6px;
    overflow-y: auto;
    border: 1px solid #1e1f22;
    border-radius: 6px;
  }
  .group-form legend {
    padding: 0 4px;
    color: #949ba4;
    font-size: 11px;
  }
  .group-form .check {
    flex-direction: row;
    align-items: center;
    gap: 6px;
    color: #dbdee1;
  }
  input[type="text"] {
    padding: 8px;
    border: 0;
    border-radius: 6px;
    background: #1e1f22;
    color: #f2f3f5;
  }
  .main {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    border-left: 1px solid #1e1f22;
    background: #313338;
  }
  .tabs,
  .conversation-header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 12px;
    padding: 10px 16px;
    border-bottom: 1px solid #1e1f22;
  }
  h2 {
    margin: 0;
    font-size: 16px;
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
    color: #b5bac1;
    cursor: pointer;
  }
  .tab:hover {
    background: #35373c;
  }
  .tab.active {
    background: #404249;
    color: #fff;
  }
  .tab.accent {
    background: #248046;
    color: #fff;
  }
  .tab.accent.active {
    background: transparent;
    color: #2dc770;
  }
  .panel {
    flex: 1;
    min-height: 0;
    padding: 16px;
    overflow-y: auto;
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
    border-top: 1px solid #3f4147;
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
    background: #5865f2;
    color: #fff;
    font-size: 13px;
    cursor: pointer;
  }
  button.secondary {
    background: #4e5058;
  }
  button.danger {
    background: #da373c;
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
    color: #f23f43;
    font-size: 13px;
  }
  .feedback.ok {
    color: #2dc770;
  }
  .messages {
    flex: 1;
    min-height: 0;
    padding: 16px 0;
    overflow-y: auto;
  }
</style>
