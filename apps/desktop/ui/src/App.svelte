<script lang="ts">
  import { fade, fly } from "svelte/transition";
  import type { Id, SearchSort } from "./lib/api";
  import { accentColor, avatarSource, displayName, initials } from "./lib/format";
  import {
    app,
    closeOverwriteEditor,
    closePins,
    closeProfile,
    closeSearch,
    findUser,
    jumpToMessage,
    openOverwriteEditor,
    openPins,
    openProfile,
    runSearch,
    searchMore,
  } from "./lib/store";
  import AccountSettings from "./components/AccountSettings.svelte";
  import AdminPanel from "./components/AdminPanel.svelte";
  import ChannelList from "./components/ChannelList.svelte";
  import ChannelPermissions from "./components/ChannelPermissions.svelte";
  import DmView from "./components/DmView.svelte";
  import GuildMessage from "./components/GuildMessage.svelte";
  import GuildSettings from "./components/GuildSettings.svelte";
  import MemberList from "./components/MemberList.svelte";
  import MessageInput from "./components/MessageInput.svelte";
  import MessageList from "./components/MessageList.svelte";
  import ReportDialog from "./components/ReportDialog.svelte";
  import RoleManager from "./components/RoleManager.svelte";
  import ScreenShare from "./components/ScreenShare.svelte";
  import StreamViewer from "./components/StreamViewer.svelte";
  import ServerList from "./components/ServerList.svelte";
  import Settings from "./components/Settings.svelte";
  import TypingBar from "./components/TypingBar.svelte";
  import UserPopover from "./components/UserPopover.svelte";
  import VoicePanel from "./components/VoicePanel.svelte";

  type VoiceMember = {
    id: Id;
    name: string;
    picture: string | null;
    muted: boolean;
    deafened: boolean;
    streaming: boolean;
    video: boolean;
    speaking: boolean;
  };

  let rolesOpen = $state(false);
  let settingsOpen = $state(false);
  let accountOpen = $state(false);
  let adminOpen = $state(false);
  let query = $state("");
  let sort = $state<SearchSort>("relevance");

  const homeMode = $derived($app.mode === "home");
  const signedOut = $derived($app.user === null);

  $effect(() => {
    if (signedOut) {
      accountOpen = false;
      adminOpen = false;
    }
  });
  const channel = $derived(
    $app.channels.find((entry) => entry.id === $app.activeChannelId) ?? null,
  );
  const voiceMembers = $derived.by((): Map<Id, VoiceMember[]> => {
    const grouped = new Map<Id, VoiceMember[]>();
    for (const [userId, presence] of Object.entries($app.voiceStates)) {
      const user = findUser($app, userId);
      const listed = grouped.get(presence.channelId) ?? [];
      listed.push({
        id: userId,
        name: displayName(user, userId),
        picture: avatarSource(user?.avatar_url),
        muted: presence.muted || presence.serverMuted,
        deafened: presence.deafened || presence.serverDeafened,
        streaming: presence.streaming,
        video: presence.video,
        speaking: $app.speaking[userId] === true && !presence.muted && !presence.serverMuted,
      });
      grouped.set(presence.channelId, listed);
    }
    for (const listed of grouped.values()) {
      listed.sort((left, right) => left.name.localeCompare(right.name));
    }
    return grouped;
  });

  function channelName(channelId: Id): string {
    return $app.channels.find((entry) => entry.id === channelId)?.name ?? "salon inconnu";
  }

  function submitSearch(event: SubmitEvent): void {
    event.preventDefault();
    if (query.trim() !== "") {
      void runSearch(query, sort);
    }
  }

  function changeSort(next: SearchSort): void {
    sort = next;
    if ($app.search.open) {
      void runSearch($app.search.query, next);
    }
  }

  function dismissSearch(): void {
    query = "";
    closeSearch();
  }

  function togglePins(): void {
    if ($app.pinsOpen) {
      closePins();
    } else {
      closeSearch();
      void openPins();
    }
  }
</script>

{#snippet voiceParticipants(channelId: Id)}
  {@const listed = voiceMembers.get(channelId) ?? []}
  {#if listed.length > 0}
    <ul class="voice-members">
      {#each listed as member (member.id)}
        <li>
          <button
            type="button"
            class="voice-member"
            aria-label={`${member.name}${member.speaking ? ", en train de parler" : ""}${member.streaming ? ", partage son écran" : ""}${member.video ? ", caméra allumée" : ""}`}
            onclick={(event) => openProfile(member.id, event.clientX, event.clientY)}
          >
            <span
              class="voice-avatar"
              class:speaking={member.speaking}
              style:background={member.picture === null ? accentColor(member.id) : undefined}
            >
              {#if member.picture}
                <img src={member.picture} alt="" loading="lazy" referrerpolicy="no-referrer" />
              {:else}
                {initials(member.name)}
              {/if}
            </span>
            <span class="voice-name" class:speaking={member.speaking}>{member.name}</span>
            {#if member.streaming}
              <span class="live">LIVE</span>
            {/if}
            {#if member.video}
              <span class="live camera">CAM</span>
            {/if}
            {#if member.muted}
              <span class="voice-flag" title="Micro coupé">🔇</span>
            {/if}
            {#if member.deafened}
              <span class="voice-flag" title="Sourdine">🎧</span>
            {/if}
          </button>
        </li>
      {/each}
    </ul>
  {/if}
{/snippet}

<main class="shell">
  <ServerList />

  {#if homeMode}
    <div class="stage" in:fade={{ duration: 160 }}>
      <DmView />
    </div>
  {:else}
    <div class="stage guild" in:fade={{ duration: 160 }}>
      <ChannelList
        participants={voiceParticipants}
        onroles={() => (rolesOpen = true)}
        onsettings={() => (settingsOpen = true)}
        onpermissions={(channelId) => void openOverwriteEditor(channelId)}
      />
      <section class="chat">
        <header class="chat-header">
          <h2>{channel ? `# ${channel.name}` : "Aucun salon"}</h2>
          <form class="search" role="search" onsubmit={submitSearch}>
            <input
              type="search"
              bind:value={query}
              maxlength="256"
              placeholder="Rechercher dans le serveur"
              aria-label="Rechercher dans les messages du serveur"
              disabled={$app.activeGuildId === null}
            />
            <button type="submit" disabled={query.trim() === "" || $app.activeGuildId === null}>
              Rechercher
            </button>
          </form>
          <button
            type="button"
            class="header-button"
            aria-pressed={$app.pinsOpen}
            disabled={channel === null}
            onclick={togglePins}
          >
            📌 Épinglés
          </button>
        </header>

        <StreamViewer />

        <div class="chat-body">
          <div class="conversation">
            <MessageList />
            <TypingBar conversationId={$app.activeChannelId} />
            <MessageInput />
          </div>

          {#if $app.search.open}
            <aside class="drawer" aria-label="Résultats de recherche" transition:fly={{ x: 24, duration: 160 }}>
              <header>
                <h3>
                  {$app.search.loading && $app.search.hits.length === 0
                    ? "Recherche…"
                    : `${$app.search.total} résultat${$app.search.total > 1 ? "s" : ""}`}
                </h3>
                <button type="button" class="close" aria-label="Fermer la recherche" onclick={dismissSearch}>
                  ✕
                </button>
              </header>
              <p class="query">« {$app.search.query} »</p>
              <div class="sort" role="group" aria-label="Trier les résultats">
                <button
                  type="button"
                  class:active={$app.search.sort === "relevance"}
                  aria-pressed={$app.search.sort === "relevance"}
                  onclick={() => changeSort("relevance")}
                >
                  Pertinence
                </button>
                <button
                  type="button"
                  class:active={$app.search.sort === "date"}
                  aria-pressed={$app.search.sort === "date"}
                  onclick={() => changeSort("date")}
                >
                  Plus récents
                </button>
              </div>
              <ul class="results">
                {#each $app.search.hits as hit (hit.message.id)}
                  <li>
                    <div class="result-meta">
                      <span># {channelName(hit.message.channel_id)}</span>
                      <button
                        type="button"
                        onclick={() => void jumpToMessage(hit.message.channel_id, hit.message.id)}
                      >
                        Aller au message
                      </button>
                    </div>
                    <GuildMessage message={hit.message} interactive={false} />
                  </li>
                {:else}
                  {#if !$app.search.loading}
                    <li class="empty">Aucun message ne correspond à cette recherche.</li>
                  {/if}
                {/each}
              </ul>
              {#if $app.search.hits.length < $app.search.total}
                <button
                  type="button"
                  class="more"
                  disabled={$app.search.loading}
                  onclick={() => void searchMore()}
                >
                  {$app.search.loading ? "Chargement…" : "Afficher plus de résultats"}
                </button>
              {/if}
            </aside>
          {:else if $app.pinsOpen}
            <aside class="drawer" aria-label="Messages épinglés" transition:fly={{ x: 24, duration: 160 }}>
              <header>
                <h3>Messages épinglés</h3>
                <button type="button" class="close" aria-label="Fermer les messages épinglés" onclick={closePins}>
                  ✕
                </button>
              </header>
              <ul class="results">
                {#each $app.pins as message (message.id)}
                  <li>
                    <div class="result-meta">
                      <span>📌 # {channelName(message.channel_id)}</span>
                      <button
                        type="button"
                        onclick={() => void jumpToMessage(message.channel_id, message.id)}
                      >
                        Aller au message
                      </button>
                    </div>
                    <GuildMessage {message} interactive={false} />
                  </li>
                {:else}
                  <li class="empty">Aucun message épinglé dans ce salon.</li>
                {/each}
              </ul>
            </aside>
          {/if}
        </div>
      </section>
    </div>
  {/if}

  <aside class="side">
    {#if !homeMode}
      <MemberList />
    {/if}
    <VoicePanel />
    <ScreenShare />
    <Settings onaccount={() => (accountOpen = true)} onadmin={() => (adminOpen = true)} />
  </aside>
</main>

{#if $app.profileCard}
  {#key $app.profileCard.userId}
    <UserPopover
      userId={$app.profileCard.userId}
      x={$app.profileCard.x}
      y={$app.profileCard.y}
      onclose={closeProfile}
    />
  {/key}
{/if}

{#if rolesOpen && !homeMode && $app.activeGuildId !== null}
  <RoleManager onclose={() => (rolesOpen = false)} />
{/if}

{#if settingsOpen && !homeMode && $app.activeGuildId !== null}
  <GuildSettings onclose={() => (settingsOpen = false)} />
{/if}

{#if $app.overwriteEditor !== null && !homeMode && $app.activeGuildId !== null}
  {#key $app.overwriteEditor.channelId}
    <ChannelPermissions onclose={closeOverwriteEditor} />
  {/key}
{/if}

{#if accountOpen && $app.user !== null}
  <AccountSettings onclose={() => (accountOpen = false)} />
{/if}

{#if adminOpen && $app.user !== null && $app.isInstanceAdmin}
  <AdminPanel onclose={() => (adminOpen = false)} />
{/if}

{#if $app.reportTarget !== null && !homeMode}
  <ReportDialog />
{/if}

<style>
  :global(html),
  :global(body) {
    height: 100%;
  }
  :global(body) {
    margin: 0;
    overflow: hidden;
    font-family: system-ui, sans-serif;
    background: #1e1f22;
    color: #f2f3f5;
  }
  :global(#app) {
    height: 100%;
  }
  .shell {
    display: grid;
    grid-template-columns: 72px minmax(0, 1fr) 240px;
    height: 100vh;
  }
  .stage {
    min-width: 0;
    min-height: 0;
    height: 100vh;
  }
  .stage.guild {
    display: grid;
    grid-template-columns: 240px minmax(0, 1fr);
  }
  .chat {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    border-left: 1px solid #1e1f22;
    border-right: 1px solid #1e1f22;
    background: #313338;
  }
  .chat-header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
    padding: 8px 16px;
    border-bottom: 1px solid #1e1f22;
  }
  .chat-header h2 {
    flex: 1;
    min-width: 120px;
    margin: 0;
    overflow: hidden;
    font-size: 16px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .search {
    display: flex;
    gap: 6px;
  }
  .search input {
    width: 220px;
    padding: 6px 8px;
    border: 0;
    border-radius: 6px;
    background: #1e1f22;
    color: #f2f3f5;
  }
  .search button,
  .header-button,
  .more,
  .result-meta button {
    padding: 6px 10px;
    border: 0;
    border-radius: 6px;
    background: #4e5058;
    color: #fff;
    font-size: 13px;
    cursor: pointer;
  }
  .header-button[aria-pressed="true"] {
    background: #5865f2;
  }
  button:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .chat-body {
    display: flex;
    flex: 1;
    min-height: 0;
  }
  .conversation {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }
  .drawer {
    display: flex;
    flex: none;
    flex-direction: column;
    gap: 8px;
    width: min(380px, 45%);
    min-height: 0;
    padding: 12px 0;
    overflow-y: auto;
    border-left: 1px solid #1e1f22;
    background: #2b2d31;
  }
  .drawer header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0 12px;
  }
  .drawer h3 {
    margin: 0;
    font-size: 14px;
  }
  .close {
    width: 24px;
    height: 24px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: #4e5058;
    color: #fff;
    cursor: pointer;
  }
  .query {
    margin: 0;
    padding: 0 12px;
    overflow: hidden;
    color: #b5bac1;
    font-size: 12px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .sort {
    display: flex;
    gap: 6px;
    padding: 0 12px;
  }
  .sort button {
    padding: 4px 10px;
    border: 0;
    border-radius: 12px;
    background: #1e1f22;
    color: #b5bac1;
    font-size: 12px;
    cursor: pointer;
  }
  .sort button.active {
    background: #5865f2;
    color: #fff;
  }
  .results {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin: 0;
    padding: 0 8px;
    list-style: none;
  }
  .results li {
    border-radius: 8px;
    background: #313338;
  }
  .results li.empty {
    padding: 12px;
    background: transparent;
    color: #949ba4;
    font-size: 13px;
  }
  .result-meta {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 6px 10px 0;
    color: #949ba4;
    font-size: 11px;
  }
  .result-meta button {
    padding: 2px 8px;
    font-size: 11px;
  }
  .more {
    margin: 0 12px;
  }
  .side {
    min-height: 0;
    overflow-y: auto;
    background: #2b2d31;
  }
  .voice-members {
    margin: 2px 0 6px;
    padding: 0 0 0 20px;
    list-style: none;
  }
  .voice-member {
    display: flex;
    align-items: center;
    gap: 6px;
    width: 100%;
    padding: 3px 6px;
    border: 0;
    border-radius: 4px;
    background: transparent;
    color: #949ba4;
    font-size: 13px;
    text-align: left;
    cursor: pointer;
  }
  .voice-member:hover {
    background: #35373c;
    color: #dbdee1;
  }
  .voice-avatar {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 22px;
    height: 22px;
    overflow: hidden;
    border-radius: 50%;
    color: #fff;
    font-size: 9px;
    font-weight: 600;
    box-shadow: 0 0 0 2px transparent;
    transition: box-shadow 0.12s ease;
  }
  .voice-avatar.speaking {
    box-shadow: 0 0 0 2px #23a559;
  }
  .voice-avatar img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .voice-name {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .voice-name.speaking {
    color: #f2f3f5;
  }
  .live.camera {
    background: #5865f2;
  }
  .live {
    flex: none;
    padding: 0 5px;
    border-radius: 8px;
    background: #f23f43;
    color: #fff;
    font-size: 10px;
    font-weight: 700;
    letter-spacing: 0.02em;
  }
  .voice-flag {
    flex: none;
    font-size: 11px;
  }
  @media (max-width: 1100px) {
    .search input {
      width: 140px;
    }
  }
</style>
