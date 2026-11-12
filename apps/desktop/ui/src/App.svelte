<script lang="ts">
  import { onMount, tick } from "svelte";
  import { fade, fly } from "svelte/transition";
  import { focusTrap } from "./lib/a11y";
  import type { Id, SearchSort } from "./lib/api";
  import { accentColor, avatarSource, displayName, initials } from "./lib/format";
  import {
    app,
    clearError,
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
    scopeMuted,
    searchMore,
  } from "./lib/store";
  import AccountSettings from "./components/AccountSettings.svelte";
  import AdminPanel from "./components/AdminPanel.svelte";
  import ChannelList from "./components/ChannelList.svelte";
  import ChannelPermissions from "./components/ChannelPermissions.svelte";
  import ConnectionBanner from "./components/ConnectionBanner.svelte";
  import DmView from "./components/DmView.svelte";
  import GuildMessage from "./components/GuildMessage.svelte";
  import GuildSettings from "./components/GuildSettings.svelte";
  import MemberList from "./components/MemberList.svelte";
  import MessageInput from "./components/MessageInput.svelte";
  import MessageList from "./components/MessageList.svelte";
  import NotificationSettings from "./components/NotificationSettings.svelte";
  import PrivacyNotice from "./components/PrivacyNotice.svelte";
  import ReportDialog from "./components/ReportDialog.svelte";
  import RoleManager from "./components/RoleManager.svelte";
  import ScreenShare from "./components/ScreenShare.svelte";
  import StreamViewer from "./components/StreamViewer.svelte";
  import ServerList from "./components/ServerList.svelte";
  import Settings from "./components/Settings.svelte";
  import Shortcuts from "./components/Shortcuts.svelte";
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

  type NotificationTarget = { scope: "guild" | "channel"; id: Id };

  type AccountTab = "account" | "security" | "appearance" | "notifications" | "voice";

  type PrivacyView = { serverUrl: string; returnTab: AccountTab | null };

  let privacy = $state<PrivacyView | null>(null);
  let rolesOpen = $state(false);
  let settingsOpen = $state(false);
  let accountOpen = $state(false);
  let accountTab = $state<AccountTab>("account");
  let adminOpen = $state(false);
  let notificationTarget = $state<NotificationTarget | null>(null);
  let query = $state("");
  let sort = $state<SearchSort>("relevance");
  let mobile = $state(false);
  let navOpen = $state(false);
  let membersOpen = $state(false);
  let navToggle = $state<HTMLButtonElement | null>(null);
  let membersToggle = $state<HTMLButtonElement | null>(null);

  const MOBILE_QUERY = "(max-width: 767px)";
  const DM_DRAWER_ID = "dm-drawer";

  const homeMode = $derived($app.mode === "home");
  const signedOut = $derived($app.user === null);

  $effect(() => {
    if (signedOut) {
      accountOpen = false;
      adminOpen = false;
      navOpen = false;
      membersOpen = false;
      notificationTarget = null;
    }
  });
  const channel = $derived(
    $app.channels.find((entry) => entry.id === $app.activeChannelId) ?? null,
  );
  const activeGuild = $derived(
    homeMode ? null : ($app.guilds.find((entry) => entry.id === $app.activeGuildId) ?? null),
  );
  const mobileTitle = $derived(
    homeMode ? "Accueil" : channel ? `# ${channel.name}` : (activeGuild?.name ?? "rcord"),
  );
  const drawerOpen = $derived(mobile && (navOpen || membersOpen));
  const channelMuted = $derived(channel !== null && scopeMuted($app, "channel", channel.id));
  const notificationName = $derived.by((): string | null => {
    const target = notificationTarget;
    if (target === null) {
      return null;
    }
    if (target.scope === "guild") {
      return $app.guilds.find((entry) => entry.id === target.id)?.name ?? null;
    }
    return $app.channels.find((entry) => entry.id === target.id)?.name ?? null;
  });

  function openAccount(tab: AccountTab): void {
    accountTab = tab;
    accountOpen = true;
  }

  function openPrivacy(serverUrl: string): void {
    privacy = { serverUrl, returnTab: null };
  }

  function openAccountPrivacy(): void {
    accountOpen = false;
    privacy = { serverUrl: $app.baseUrl, returnTab: "security" };
  }

  function closePrivacy(): void {
    const returnTab = privacy?.returnTab ?? null;
    privacy = null;
    if (returnTab !== null && $app.user !== null) {
      openAccount(returnTab);
    }
  }

  function leavePrivacyFor(tab: AccountTab): void {
    privacy = null;
    if ($app.user !== null) {
      openAccount(tab);
    }
  }

  function openGuildNotifications(): void {
    if ($app.activeGuildId !== null) {
      notificationTarget = { scope: "guild", id: $app.activeGuildId };
    }
  }

  function openChannelNotifications(): void {
    if (channel !== null) {
      notificationTarget = { scope: "channel", id: channel.id };
    }
  }

  onMount(() => {
    const media = window.matchMedia(MOBILE_QUERY);
    const sync = (): void => {
      mobile = media.matches;
      if (!mobile) {
        navOpen = false;
        membersOpen = false;
      }
    };
    sync();
    media.addEventListener("change", sync);
    return () => media.removeEventListener("change", sync);
  });

  function dmDrawer(): HTMLElement[] {
    const element = homeMode ? document.getElementById(DM_DRAWER_ID) : null;
    return element === null ? [] : [element];
  }

  function toggleNav(): void {
    membersOpen = false;
    navOpen = !navOpen;
  }

  function toggleMembers(): void {
    navOpen = false;
    membersOpen = !membersOpen;
  }

  function closeDrawers(): void {
    const toggle = navOpen ? navToggle : membersOpen ? membersToggle : null;
    navOpen = false;
    membersOpen = false;
    if (toggle !== null) {
      void tick().then(() => toggle.focus());
    }
  }

  function onWindowKey(event: KeyboardEvent): void {
    if (event.key !== "Escape" || !drawerOpen) {
      return;
    }
    if (document.querySelector('[aria-modal="true"]') !== null) {
      return;
    }
    closeDrawers();
  }

  function onNavigate(): void {
    if (mobile && navOpen) {
      closeDrawers();
    }
  }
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
              <span class="live">EN DIRECT</span>
            {/if}
            {#if member.video}
              <span class="live camera">CAMÉRA</span>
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

<svelte:window onkeydown={onWindowKey} />

<main class="shell" class:home={homeMode} class:signed-out={signedOut}>
  {#if !signedOut}
    <header class="mobile-bar">
      <button
        type="button"
        class="drawer-toggle"
        aria-label="Ouvrir la navigation"
        aria-expanded={navOpen}
        aria-controls={homeMode ? `nav-drawer ${DM_DRAWER_ID}` : "nav-drawer"}
        data-testid="nav-drawer-toggle"
        bind:this={navToggle}
        onclick={toggleNav}
      >
        ☰
      </button>
      <p class="mobile-title">{mobileTitle}</p>
      <button
        type="button"
        class="drawer-toggle"
        aria-label={homeMode ? "Afficher le panneau du compte" : "Afficher les membres"}
        aria-expanded={membersOpen}
        aria-controls="members-drawer"
        data-testid="members-drawer-toggle"
        bind:this={membersToggle}
        onclick={toggleMembers}
      >
        👥
      </button>
    </header>
  {/if}

  {#if mobile && !membersOpen && $app.user !== null && $app.error}
    <p class="mobile-error" role="alert" data-testid="app-error-banner">
      <span>{$app.error}</span>
      <button type="button" onclick={clearError}>Fermer</button>
    </p>
  {/if}

  <div
    class="nav"
    class:open={navOpen}
    id="nav-drawer"
    data-testid="nav-drawer"
    use:focusTrap={{ active: mobile && navOpen, restore: () => navToggle, extra: dmDrawer }}
  >
    <ServerList />
    {#if !homeMode}
      <ChannelList
        participants={voiceParticipants}
        onroles={() => (rolesOpen = true)}
        onsettings={() => (settingsOpen = true)}
        onpermissions={(channelId) => void openOverwriteEditor(channelId)}
        onnavigate={onNavigate}
        onnotifications={openGuildNotifications}
      />
    {/if}
  </div>

  {#if homeMode}
    <div class="stage" in:fade={{ duration: 160 }}>
      <DmView drawerId={DM_DRAWER_ID} drawerOpen={mobile && navOpen} onnavigate={onNavigate} />
    </div>
  {:else}
    <div class="stage guild" in:fade={{ duration: 160 }}>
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
          <button
            type="button"
            class="header-button"
            title="Notifications du salon"
            aria-label={channel === null
              ? "Notifications du salon"
              : `Notifications du salon ${channel.name}${channelMuted ? ", en sourdine" : ""}`}
            data-testid="open-channel-notifications"
            disabled={channel === null}
            onclick={openChannelNotifications}
          >
            {channelMuted ? "🔕" : "🔔"}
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

  <aside
    class="side"
    class:open={membersOpen}
    id="members-drawer"
    data-testid="members-drawer"
    aria-label={homeMode ? "Panneau du compte" : "Membres et compte"}
    use:focusTrap={{ active: mobile && membersOpen, restore: () => membersToggle }}
  >
    {#if !homeMode}
      <MemberList />
    {/if}
    <VoicePanel onvoicesettings={() => openAccount("voice")} />
    <ScreenShare />
    <Settings
      onaccount={() => openAccount("account")}
      onadmin={() => (adminOpen = true)}
      onprivacy={openPrivacy}
    />
  </aside>

  {#if drawerOpen}
    <button
      type="button"
      class="scrim"
      tabindex="-1"
      aria-label="Fermer le panneau"
      data-testid="drawer-scrim"
      onclick={closeDrawers}
      transition:fade={{ duration: 120 }}
    ></button>
  {/if}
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
  <AccountSettings
    initialTab={accountTab}
    onclose={() => (accountOpen = false)}
    onprivacy={openAccountPrivacy}
  />
{/if}

{#if privacy !== null}
  <PrivacyNotice
    serverUrl={privacy.serverUrl}
    signedIn={$app.user !== null}
    onclose={closePrivacy}
    onexport={() => leavePrivacyFor("security")}
    ondelete={() => leavePrivacyFor("account")}
  />
{/if}

{#if notificationTarget !== null && notificationName !== null && !homeMode}
  <NotificationSettings
    scope={notificationTarget.scope}
    scopeId={notificationTarget.id}
    name={notificationName}
    onclose={() => (notificationTarget = null)}
  />
{/if}

<ConnectionBanner />
<Shortcuts />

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
    background: var(--bg-tertiary);
    color: var(--text-strong);
  }
  :global(#app) {
    height: 100%;
  }
  .shell {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) 240px;
    height: 100vh;
  }
  .mobile-bar,
  .mobile-error,
  .scrim {
    display: none;
  }
  .nav {
    display: grid;
    grid-template-columns: 72px 240px;
    min-height: 0;
    height: 100vh;
  }
  .shell.home .nav {
    grid-template-columns: 72px;
  }
  .stage {
    min-width: 0;
    min-height: 0;
    height: 100vh;
  }
  .stage.guild {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
  }
  .chat {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    border-left: 1px solid var(--border-subtle);
    border-right: 1px solid var(--border-subtle);
    background: var(--bg-primary);
  }
  .chat-header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
    padding: 8px 16px;
    border-bottom: 1px solid var(--border-subtle);
  }
  .chat-header h2 {
    flex: 1;
    min-width: 120px;
    margin: 0;
    overflow: hidden;
    font-size: 1rem;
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
    background: var(--bg-tertiary);
    color: var(--text-strong);
  }
  .search button,
  .header-button,
  .more,
  .result-meta button {
    padding: 6px 10px;
    border: 0;
    border-radius: 6px;
    background: var(--button-secondary-bg);
    color: var(--text-on-accent);
    font-size: 0.8125rem;
    cursor: pointer;
  }
  .header-button[aria-pressed="true"] {
    background: var(--accent);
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
    border-left: 1px solid var(--border-subtle);
    background: var(--bg-secondary);
  }
  .drawer header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0 12px;
  }
  .drawer h3 {
    margin: 0;
    font-size: 0.875rem;
  }
  .close {
    width: 24px;
    height: 24px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: var(--button-secondary-bg);
    color: var(--text-on-accent);
    cursor: pointer;
  }
  .query {
    margin: 0;
    padding: 0 12px;
    overflow: hidden;
    color: var(--text-muted);
    font-size: 0.75rem;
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
    background: var(--bg-tertiary);
    color: var(--text-muted);
    font-size: 0.75rem;
    cursor: pointer;
  }
  .sort button.active {
    background: var(--accent);
    color: var(--text-on-accent);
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
    background: var(--bg-primary);
  }
  .results li.empty {
    padding: 12px;
    background: transparent;
    color: var(--text-faint);
    font-size: 0.8125rem;
  }
  .result-meta {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 6px 10px 0;
    color: var(--text-faint);
    font-size: 0.6875rem;
  }
  .result-meta button {
    padding: 2px 8px;
    font-size: 0.6875rem;
  }
  .more {
    margin: 0 12px;
  }
  .side {
    min-height: 0;
    overflow-y: auto;
    background: var(--bg-secondary);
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
    color: var(--text-faint);
    font-size: 0.8125rem;
    text-align: left;
    cursor: pointer;
  }
  .voice-member:hover {
    background: var(--bg-hover);
    color: var(--text-normal);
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
    color: var(--text-on-accent);
    font-size: 0.5625rem;
    font-weight: 600;
    box-shadow: 0 0 0 2px transparent;
    transition: box-shadow 0.12s ease;
  }
  .voice-avatar.speaking {
    box-shadow: 0 0 0 2px var(--status-online);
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
    color: var(--text-strong);
  }
  .live.camera {
    background: var(--accent);
  }
  .live {
    flex: none;
    padding: 0 5px;
    border-radius: 8px;
    background: var(--danger);
    color: var(--text-on-accent);
    font-size: 0.625rem;
    font-weight: 700;
    letter-spacing: 0.02em;
  }
  .voice-flag {
    flex: none;
    font-size: 0.6875rem;
  }
  @media (max-width: 1100px) {
    .search input {
      width: 140px;
    }
  }
  @media (max-width: 767px) {
    .shell {
      grid-template-columns: minmax(0, 1fr);
      grid-template-rows: auto auto minmax(0, 1fr);
      height: 100vh;
      height: 100dvh;
    }
    .shell.signed-out {
      grid-template-rows: minmax(0, 1fr);
    }
    .mobile-bar {
      display: flex;
      grid-row: 1;
      align-items: center;
      gap: 8px;
      padding: 4px 8px;
      border-bottom: 1px solid var(--border-subtle);
      background: var(--bg-secondary);
    }
    .mobile-title {
      flex: 1;
      min-width: 0;
      margin: 0;
      overflow: hidden;
      font-size: 1rem;
      font-weight: 600;
      text-overflow: ellipsis;
      white-space: nowrap;
    }
    .drawer-toggle {
      flex: none;
      width: 44px;
      height: 44px;
      padding: 0;
      border: 0;
      border-radius: 8px;
      background: transparent;
      color: var(--text-strong);
      font-size: 1.25rem;
      cursor: pointer;
    }
    .drawer-toggle:hover,
    .drawer-toggle[aria-expanded="true"] {
      background: var(--bg-hover);
    }
    .mobile-error {
      display: flex;
      grid-row: 2;
      align-items: center;
      justify-content: space-between;
      gap: 8px;
      margin: 0;
      padding: 6px 12px;
      background: var(--bg-danger-soft);
      color: var(--text-strong);
      font-size: 0.8125rem;
    }
    .mobile-error button {
      flex: none;
      padding: 0 12px;
      border: 0;
      border-radius: 6px;
      background: transparent;
      color: inherit;
      text-decoration: underline;
      cursor: pointer;
    }
    .stage {
      grid-row: 3;
      height: auto;
    }
    .nav,
    .side {
      position: fixed;
      top: 0;
      bottom: 0;
      z-index: 40;
      height: auto;
      visibility: hidden;
      transition:
        transform 0.2s ease,
        visibility 0s linear 0.2s;
    }
    .nav {
      left: 0;
      width: min(312px, calc(100vw - 48px));
      grid-template-columns: 72px minmax(0, 1fr);
      transform: translateX(-100%);
    }
    .shell.home .nav {
      width: 72px;
    }
    .side {
      right: 0;
      width: min(300px, calc(100vw - 48px));
      transform: translateX(100%);
    }
    .nav.open,
    .side.open {
      visibility: visible;
      transform: none;
      box-shadow: 0 0 24px var(--shadow-high);
      transition: transform 0.2s ease;
    }
    .shell.signed-out .nav,
    .shell.signed-out .stage {
      display: none;
    }
    .shell.signed-out .side {
      position: static;
      grid-row: 1;
      width: auto;
      visibility: visible;
      transform: none;
      transition: none;
    }
    .scrim {
      position: fixed;
      inset: 0;
      z-index: 35;
      display: block;
      width: 100%;
      height: 100%;
      padding: 0;
      border: 0;
      background: var(--overlay);
      cursor: default;
    }
    .chat-header {
      flex-wrap: nowrap;
      gap: 6px;
      padding: 6px 8px;
    }
    .chat-header h2 {
      position: absolute;
      width: 1px;
      height: 1px;
      overflow: hidden;
      clip-path: inset(50%);
      white-space: nowrap;
    }
    .search {
      flex: 1;
      min-width: 0;
    }
    .search input {
      flex: 1;
      width: auto;
      min-width: 0;
    }
    .chat-body {
      position: relative;
    }
    .drawer {
      position: absolute;
      inset: 0;
      z-index: 5;
      width: auto;
    }
  }
</style>
