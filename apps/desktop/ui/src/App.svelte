<script lang="ts">
  import { onMount, tick, untrack } from "svelte";
  import { fade, fly } from "svelte/transition";
  import { focusTrap } from "./lib/a11y";
  import type { ChannelKind, Id, Message, SearchSort } from "./lib/api";
  import type { UserSection } from "./lib/settingsTree";
  import { closeContextMenu, contextMenu, uiIntent } from "./lib/contextMenu";
  import { closeLightbox, lightbox } from "./lib/lightbox";
  import { chatOverlay, closeChatLayer } from "./lib/chatOverlay";
  import { accountSwitcher, fullProfile } from "./lib/profileModal";
  import {
    closePanels,
    eventsModal,
    exportModal,
    groupModal,
    inboxPanel,
    reminderModal,
    screenPicker,
    threadPanel,
    toasts,
    whiteboardPanel,
  } from "./lib/panels";
  import InboxButton from "./components/InboxButton.svelte";
  import { readMemberListHidden, storeMemberListHidden } from "./lib/layoutPrefs";
  import {
    app,
    clearError,
    closeInviteLanding,
    closeOverwriteEditor,
    closePins,
    closeProfile,
    closeSearch,
    dmTitle,
    inviteLanding,
    jumpToMessage,
    loadInstance,
    openChannelLink,
    openOverwriteEditor,
    openPins,
    restoreSession,
    ringingCalls,
    runSearch,
    scopeMuted,
    searchMore,
    showInviteCard,
  } from "./lib/store";
  import { stageOffers, voiceJoining } from "./lib/voiceDock";
  import { echoTimers } from "./lib/echoFeed";
  import ChannelList from "./components/ChannelList.svelte";
  import ConnectionBanner from "./components/ConnectionBanner.svelte";
  import GuildMessage from "./components/GuildMessage.svelte";
  import Icon from "./components/Icon.svelte";
  import MemberList from "./components/MemberList.svelte";
  import MessageInput from "./components/MessageInput.svelte";
  import MessageList from "./components/MessageList.svelte";
  import ServerList from "./components/ServerList.svelte";
  import Shortcuts from "./components/Shortcuts.svelte";
  import TypingBar from "./components/TypingBar.svelte";
  import UserBar from "./components/UserBar.svelte";

  type NotificationTarget = { scope: "guild" | "channel"; id: Id };

  type AccountTab = UserSection;

  type GuildSection = "overview" | "profile";

  type PrivacyView = { serverUrl: string; returnTab: AccountTab | null };

  type ChannelDraft = { parentId: Id | null; kind: ChannelKind };

  const MOBILE_QUERY = "(max-width: 767px)";
  const DM_DRAWER_ID = "dm-drawer";
  const DOCK_GAP = 16;
  const WARM_DELAY_MS = 1200;

  const loadAccount = () => import("./components/AccountSettings.svelte");
  const loadGuildSettings = () => import("./components/GuildSettings.svelte");
  const loadPermissions = () => import("./components/ChannelPermissions.svelte");
  const loadAdmin = () => import("./components/AdminPanel.svelte");
  const loadHome = () => import("./components/DmView.svelte");
  const loadCallBanner = () => import("./components/CallBanner.svelte");
  const loadStage = () => import("./components/StreamViewer.svelte");
  const loadDock = () => import("./components/VoiceDock.svelte");

  let privacy = $state<PrivacyView | null>(null);
  let settingsOpen = $state(false);
  let guildSection = $state<GuildSection>("overview");
  let accountOpen = $state(false);
  let accountTab = $state<AccountTab>("account");
  let adminOpen = $state(false);
  let notificationTarget = $state<NotificationTarget | null>(null);
  let editedChannelId = $state<Id | null>(null);
  let editedFolderId = $state<number | null>(null);
  let topicChannelId = $state<Id | null>(null);
  let query = $state("");
  let sort = $state<SearchSort>("relevance");
  let channelDraft = $state<ChannelDraft | null>(null);
  let inviteOpen = $state(false);
  let botInvite = $state(window.location.pathname.startsWith("/bot-invite/"));
  let mobile = $state(window.matchMedia(MOBILE_QUERY).matches);
  let navOpen = $state(false);
  let membersOpen = $state(false);
  let membersHidden = $state(readMemberListHidden(window.localStorage));
  let navToggle = $state<HTMLButtonElement | null>(null);
  let membersToggle = $state<HTMLButtonElement | null>(null);
  let dockHeight = $state(0);
  let searchAssist = $state(false);

  void restoreSession();

  const homeMode = $derived($app.mode === "home");
  const discoverMode = $derived($app.mode === "discover");
  const signedOut = $derived($app.user === null);
  const serverUrl = $derived($app.baseUrl);
  const voiceActive = $derived(
    $app.voice.connected || $app.voice.mode !== null || $voiceJoining !== null,
  );
  const voiceListed = $derived(
    !homeMode && $app.channels.some((entry) => entry.id === $app.voice.channelId),
  );
  const incomingCall = $derived(
    ringingCalls($app).find((call) => !homeMode || call.dmId !== $app.activeDmId) ?? null,
  );
  const incomingTitle = $derived.by((): string => {
    const conversation =
      incomingCall === null ? undefined : $app.dms.find((entry) => entry.id === incomingCall.dmId);
    return conversation === undefined ? "Conversation privée" : dmTitle($app, conversation);
  });
  const dockSpace = $derived(mobile || signedOut ? "0px" : `${dockHeight + DOCK_GAP}px`);
  const inviteLogin = $derived(signedOut && $inviteLanding?.stage === "login");
  const landingShown = $derived($inviteLanding !== null && !inviteLogin);

  $effect(() => {
    if (signedOut) {
      closeLightbox();
      accountOpen = false;
      adminOpen = false;
      navOpen = false;
      membersOpen = false;
      notificationTarget = null;
      channelDraft = null;
      inviteOpen = false;
      editedChannelId = null;
      topicChannelId = null;
      closeContextMenu();
      closePanels();
    }
  });

  $effect(() => {
    const view = $threadPanel;
    if (view !== null && (homeMode || view.channelId !== $app.activeChannelId)) {
      threadPanel.set(null);
    }
  });

  $effect(() => {
    const intent = $uiIntent;
    if (intent === null) {
      return;
    }
    uiIntent.set(null);
    topicChannelId = null;
    if (intent.kind === "invite") {
      inviteOpen = true;
    } else if (intent.kind === "guild-settings") {
      openGuildSettings(intent.section);
    } else if (intent.kind === "notifications") {
      notificationTarget = { scope: intent.scope, id: intent.id };
    } else if (intent.kind === "folder-settings") {
      editedFolderId = intent.folderId;
    } else if (intent.kind === "account") {
      openAccount(intent.section);
    } else {
      editedChannelId = intent.channelId;
    }
  });

  $effect(() => {
    if (signedOut) {
      void loadInstance(serverUrl);
    }
  });

  const warmAdmin = $derived(!signedOut && $app.isInstanceAdmin);

  $effect(() => {
    if (signedOut) {
      return;
    }
    const admin = warmAdmin;
    const timer = setTimeout(() => {
      const pending: Promise<unknown>[] = [
        loadAccount(),
        loadGuildSettings(),
        loadPermissions(),
        loadHome(),
      ];
      if (admin) {
        pending.push(loadAdmin());
      }
      void Promise.allSettled(pending);
    }, WARM_DELAY_MS);
    return () => clearTimeout(timer);
  });

  const channel = $derived(
    $app.channels.find((entry) => entry.id === $app.activeChannelId) ?? null,
  );
  const stageWanted = $derived(
    $app.voice.connected || $app.watching.length > 0 || stageOffers($app).length > 0,
  );
  const activeGuild = $derived(
    homeMode ? null : ($app.guilds.find((entry) => entry.id === $app.activeGuildId) ?? null),
  );
  const mobileTitle = $derived(
    homeMode
      ? "Accueil"
      : discoverMode
        ? "Découvrir"
        : channel
          ? `# ${channel.name}`
          : (activeGuild?.name ?? "rcord"),
  );

  $effect(() => {
    if (discoverMode && mobile) {
      untrack(closeDrawers);
    }
  });
  const drawerOpen = $derived(mobile && (navOpen || membersOpen));
  const conferenceId = $derived(
    $app.channels.some((entry) => entry.stage === true && entry.id === $app.voice.channelId)
      ? $app.voice.channelId
      : null,
  );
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

  function openGuildSettings(section: GuildSection): void {
    guildSection = section;
    settingsOpen = true;
  }

  function openPrivacy(serverUrl: string): void {
    privacy = { serverUrl, returnTab: null };
  }

  function openAccountPrivacy(): void {
    accountOpen = false;
    privacy = { serverUrl: $app.baseUrl, returnTab: "data" };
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

  onMount(() => {
    const arm = (): void => {
      void import("./lib/touchGestures").then((gestures) =>
        gestures.attachGestures({
          drawerOpen: () => mobile && navOpen,
          open: () => {
            if (mobile && !navOpen) {
              toggleNav();
            }
          },
          close: () => {
            if (mobile && navOpen) {
              closeDrawers();
            }
          },
        }),
      );
    };
    window.addEventListener("touchstart", arm, { once: true, passive: true });
    return () => window.removeEventListener("touchstart", arm);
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

  function channelName(channelId: Id): string {
    return $app.channels.find((entry) => entry.id === channelId)?.name ?? "salon inconnu";
  }

  function submitSearch(event: SubmitEvent): void {
    event.preventDefault();
    if (query.trim() !== "") {
      threadPanel.set(null);
      void runSearch(query, sort, {}, undefined);
    }
  }

  function toggleThreads(): void {
    if (channel === null) {
      return;
    }
    if ($threadPanel !== null) {
      threadPanel.set(null);
    } else {
      closeSearch();
      closePins();
      threadPanel.set({ channelId: channel.id, threadId: null, starterId: null });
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

  function jumpToHit(message: Message): void {
    if (message.thread_id === undefined) {
      void jumpToMessage(message.channel_id, message.id);
      return;
    }
    const target = { channelId: message.channel_id, threadId: message.thread_id, starterId: null };
    closeSearch();
    void openChannelLink(message.channel_id).then(() => threadPanel.set(target));
  }

  function toggleMemberList(): void {
    membersHidden = !membersHidden;
    storeMemberListHidden(window.localStorage, membersHidden);
  }

  function togglePins(): void {
    if ($app.pinsOpen) {
      closePins();
    } else {
      closeSearch();
      threadPanel.set(null);
      void openPins();
    }
  }
</script>

{#snippet plainSearch()}
  <form class="search" role="search" onsubmit={submitSearch}>
    <input
      type="search"
      bind:value={query}
      maxlength="256"
      placeholder="Rechercher dans le serveur"
      aria-label="Rechercher dans les messages du serveur"
      aria-keyshortcuts="Control+F"
      disabled={$app.activeGuildId === null}
      onfocus={() => (searchAssist = true)}
    />
    {#if query === ""}
      <kbd class="shortcut" aria-hidden="true">Ctrl F</kbd>
    {/if}
    <button
      type="submit"
      title="Rechercher"
      disabled={query.trim() === "" || $app.activeGuildId === null}
    >
      <Icon name="search" size={16} />
      <span class="sr-only">Rechercher</span>
    </button>
  </form>
{/snippet}

{#snippet dock()}
  {#if voiceActive}
    {#await loadDock() then loaded}
      {@const VoiceDock = loaded.default}
      <VoiceDock roster={!voiceListed} onvoicesettings={() => openAccount("voice")} />
    {/await}
  {/if}
  <UserBar onaccount={() => openAccount("account")} onvoicesettings={() => openAccount("voice")} />
{/snippet}

{#snippet loadFailure(dismiss: () => void)}
  <p class="load-failure" role="alert">
    <Icon name="alert" size={16} />
    <span>Cette fenêtre n'a pas pu être chargée : vérifiez la connexion au serveur, puis réessayez.</span>
    <button type="button" class="button-quiet ui-compact" onclick={dismiss}>Fermer</button>
  </p>
{/snippet}

<svelte:window onkeydown={onWindowKey} />

<main class="shell" class:home={homeMode} class:signed-out={signedOut} style:--dock-space={dockSpace}>
  {#if signedOut}
    {#if inviteLogin}
      <p class="invite-notice ui-glass" role="status" data-testid="invite-login-notice">
        <Icon name="user-plus" size={16} />
        <span>Connectez-vous ou créez un compte pour rejoindre le serveur.</span>
        <button type="button" class="button-quiet ui-compact" onclick={showInviteCard}>
          Revenir à l'invitation
        </button>
      </p>
    {/if}
    {#if !landingShown}
      {#await import("./components/LoginScreen.svelte") then loaded}
        {@const LoginScreen = loaded.default}
        <LoginScreen onprivacy={openPrivacy} />
      {:catch}
        {@render loadFailure(() => window.location.reload())}
      {/await}
    {/if}
  {:else}
    <header class="mobile-bar">
      <button
        type="button"
        class="icon-button drawer-toggle"
        aria-label="Ouvrir la navigation"
        aria-expanded={navOpen}
        aria-controls={homeMode ? `nav-drawer ${DM_DRAWER_ID}` : "nav-drawer"}
        data-testid="nav-drawer-toggle"
        bind:this={navToggle}
        onclick={toggleNav}
      >
        <Icon name="menu" size={22} />
      </button>
      <p class="mobile-title">{mobileTitle}</p>
      <button
        type="button"
        class="icon-button drawer-toggle"
        aria-label={homeMode ? "Afficher le panneau du compte" : "Afficher les membres"}
        aria-expanded={membersOpen}
        aria-controls="members-drawer"
        data-testid="members-drawer-toggle"
        bind:this={membersToggle}
        onclick={toggleMembers}
      >
        <Icon name={homeMode ? "user" : "users"} size={22} />
      </button>
    </header>

    {#if mobile && !membersOpen && $app.error}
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
      {#if !homeMode && !discoverMode}
        <ChannelList
          onsettings={openGuildSettings}
          onpermissions={(channelId) => void openOverwriteEditor(channelId)}
          onnavigate={onNavigate}
          onnotifications={openGuildNotifications}
          onprivacy={() => openAccount("privacy")}
          oncreate={(parentId, kind) => (channelDraft = { parentId, kind })}
          oninvite={() => (inviteOpen = true)}
        />
      {/if}
    </div>

    {#if !mobile}
      <div class="dock ui-glass" bind:clientHeight={dockHeight}>
        {@render dock()}
      </div>
    {/if}

    {#if homeMode}
      <div class="stage" in:fade={{ duration: 150 }}>
        {#await loadHome() then view}
          <view.default drawerId={DM_DRAWER_ID} drawerOpen={mobile && navOpen} onnavigate={onNavigate} />
        {:catch}
          {@render loadFailure(() => window.location.reload())}
        {/await}
      </div>
    {:else if discoverMode}
      <div class="stage discover-stage" in:fade={{ duration: 150 }}>
        {#await import("./components/DiscoverView.svelte") then view}
          <view.default />
        {/await}
      </div>
    {:else}
      <div class="stage guild" in:fade={{ duration: 150 }}>
        <section class="chat">
          <header class="chat-header ui-glass">
            <h2>
              {#if channel}
                <span class="sigil" aria-hidden="true"><Icon name="hash" size={20} /></span><span class="sr-only"
                  >{"# "}</span
                >{channel.name}
              {:else}
                Aucun salon
              {/if}
            </h2>
            {#if channel?.topic}
              <button
                type="button"
                class="topic"
                title="Lire le sujet en entier"
                aria-label={`Sujet du salon : ${channel.topic}`}
                data-testid="channel-topic"
                onclick={() => (topicChannelId = channel.id)}
              >
                {channel.topic}
              </button>
            {/if}
            {#if searchAssist}
              {#await import("./components/SearchBar.svelte")}
                {@render plainSearch()}
              {:then loaded}
                {@const SearchBar = loaded.default}
                <SearchBar initial={query} {sort} disabled={$app.activeGuildId === null} />
              {:catch}
                {@render plainSearch()}
              {/await}
            {:else}
              {@render plainSearch()}
            {/if}
            <button
              type="button"
              class="icon-button header-button"
              title="Fils de discussion"
              aria-label="Fils de discussion"
              aria-pressed={$threadPanel !== null}
              data-testid="open-threads"
              disabled={channel === null}
              onclick={toggleThreads}
            >
              <Icon name="thread" size={18} />
            </button>
            <button
              type="button"
              class="icon-button header-button"
              title="Messages épinglés"
              aria-label="Messages épinglés"
              aria-pressed={$app.pinsOpen}
              disabled={channel === null}
              onclick={togglePins}
            >
              <Icon name="pin" size={18} />
            </button>
            <button
              type="button"
              class="icon-button header-button"
              title="Tableau blanc"
              aria-label="Tableau blanc collaboratif"
              data-testid="open-whiteboard"
              disabled={channel === null}
              onclick={() =>
                channel !== null &&
                whiteboardPanel.set({ channelId: channel.id, dmId: null, guildId: channel.guild_id, title: `#${channel.name}` })}
            >
              <Icon name="pencil" size={18} />
            </button>
            <button
              type="button"
              class="icon-button header-button member-toggle"
              title={membersHidden ? "Afficher la liste des membres" : "Masquer la liste des membres"}
              aria-label={membersHidden ? "Afficher la liste des membres" : "Masquer la liste des membres"}
              aria-pressed={!membersHidden}
              aria-controls="members-drawer"
              data-testid="toggle-member-list"
              onclick={toggleMemberList}
            >
              <Icon name="users" size={18} />
            </button>
            <button
              type="button"
              class="icon-button header-button"
              class:muted={channelMuted}
              title="Notifications du salon"
              aria-label={channel === null
                ? "Notifications du salon"
                : `Notifications du salon ${channel.name}${channelMuted ? ", en sourdine" : ""}`}
              data-testid="open-channel-notifications"
              disabled={channel === null}
              onclick={openChannelNotifications}
            >
              <Icon name={channelMuted ? "bell-off" : "bell"} size={18} />
            </button>
            <InboxButton />
          </header>

          {#if stageWanted}
            {#await loadStage() then loaded}
              {@const StreamViewer = loaded.default}
              <StreamViewer />
            {/await}
          {/if}

          {#if conferenceId !== null}
            {#await import("./components/StageView.svelte") then loaded}
              {@const StageView = loaded.default}
              {#key conferenceId}
                <StageView channelId={conferenceId} />
              {/key}
            {/await}
          {/if}

          <div class="chat-body">
            <div class="conversation">
              {#if channel?.kind === "forum"}
                {#await import("./components/ForumView.svelte") then loaded}
                  {@const ForumView = loaded.default}
                  {#key channel.id}
                    <ForumView channelId={channel.id} />
                  {/key}
                {:catch}
                  <p class="ui-alert danger" role="alert">Le forum n'a pas pu être chargé.</p>
                {/await}
              {:else}
                <MessageList />
                <TypingBar conversationId={$app.activeChannelId} />
                <MessageInput />
              {/if}
            </div>

            {#if $threadPanel !== null}
              {#await import("./components/ThreadPanel.svelte") then loaded}
                {@const ThreadPanel = loaded.default}
                {#if $threadPanel !== null}
                  <ThreadPanel view={$threadPanel} />
                {/if}
              {:catch}
                {@render loadFailure(() => threadPanel.set(null))}
              {/await}
            {:else if $app.search.open}
              <aside class="drawer ui-glass" aria-label="Résultats de recherche" transition:fly={{ x: 24, duration: 160 }}>
                <header>
                  <span class="drawer-mark" aria-hidden="true"><Icon name="search" size={16} /></span>
                  <h3>
                    {$app.search.loading && $app.search.hits.length === 0
                      ? "Recherche…"
                      : `${$app.search.total} résultat${$app.search.total > 1 ? "s" : ""}`}
                  </h3>
                  <button
                    type="button"
                    class="icon-button close"
                    title="Fermer"
                    aria-label="Fermer la recherche"
                    onclick={dismissSearch}
                  >
                    <Icon name="close" size={16} />
                  </button>
                </header>
                <p class="query" data-testid="search-summary">
                  {$app.search.label ?? `« ${$app.search.query} »`}
                </p>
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
                        <span class="origin"><Icon name="hash" size={12} />{channelName(hit.message.channel_id)}</span>
                        <button
                          type="button"
                          class="jump"
                          onclick={() => jumpToHit(hit.message)}
                        >
                          {hit.message.thread_id === undefined ? "Aller au message" : "Ouvrir le fil"}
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
                    class="button-quiet more"
                    disabled={$app.search.loading}
                    onclick={() => void searchMore()}
                  >
                    {$app.search.loading ? "Chargement…" : "Afficher plus de résultats"}
                  </button>
                {/if}
              </aside>
            {:else if $app.pinsOpen}
              <aside class="drawer ui-glass" aria-label="Messages épinglés" transition:fly={{ x: 24, duration: 160 }}>
                <header>
                  <span class="drawer-mark" aria-hidden="true"><Icon name="pin" size={16} /></span>
                  <h3>Messages épinglés</h3>
                  <button
                    type="button"
                    class="icon-button close"
                    title="Fermer"
                    aria-label="Fermer les messages épinglés"
                    onclick={closePins}
                  >
                    <Icon name="close" size={16} />
                  </button>
                </header>
                <ul class="results">
                  {#each $app.pins as message (message.id)}
                    <li>
                      <div class="result-meta">
                        <span class="origin"><Icon name="pin" size={12} />{channelName(message.channel_id)}</span>
                        <button
                          type="button"
                          class="jump"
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
      class:collapsed={membersHidden && !mobile && !homeMode}
      data-hidden={membersHidden && !mobile && !homeMode ? "true" : "false"}
      id="members-drawer"
      data-testid="members-drawer"
      aria-label={homeMode ? "Panneau du compte" : mobile ? "Membres et compte" : "Membres"}
      use:focusTrap={{ active: mobile && membersOpen, restore: () => membersToggle }}
    >
      {#if !homeMode}
        <div class="roster">
          <MemberList />
        </div>
      {/if}
      {#if mobile}
        <div class="dock docked">
          {@render dock()}
        </div>
      {/if}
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
  {/if}
</main>

{#if $fullProfile !== null || $accountSwitcher}
  {#await import("./components/ProfileLayer.svelte") then layer}
    <layer.default />
  {/await}
{/if}

{#if $app.profileCard}
  {#key $app.profileCard.userId}
    {#await import("./components/UserPopover.svelte") then loaded}
      {@const UserPopover = loaded.default}
      {#if $app.profileCard}
        <UserPopover
          userId={$app.profileCard.userId}
          x={$app.profileCard.x}
          y={$app.profileCard.y}
          onclose={closeProfile}
        />
      {/if}
    {/await}
  {/key}
{/if}

{#if settingsOpen && !homeMode && $app.activeGuildId !== null}
  {#await loadGuildSettings() then view}
    <view.default initialSection={guildSection} onclose={() => (settingsOpen = false)} />
  {:catch}
    {@render loadFailure(() => (settingsOpen = false))}
  {/await}
{/if}

{#if $app.overwriteEditor !== null && !homeMode && $app.activeGuildId !== null}
  {#await loadPermissions() then view}
    {#key $app.overwriteEditor?.channelId}
      <view.default onclose={closeOverwriteEditor} />
    {/key}
  {:catch}
    {@render loadFailure(closeOverwriteEditor)}
  {/await}
{/if}

{#if channelDraft !== null && !homeMode && $app.activeGuildId !== null}
  {#await import("./components/ChannelCreate.svelte") then loaded}
    {@const ChannelCreate = loaded.default}
    {#if channelDraft !== null}
      <ChannelCreate
        parentId={channelDraft.parentId}
        initialKind={channelDraft.kind}
        onclose={() => (channelDraft = null)}
      />
    {/if}
  {/await}
{/if}

{#if inviteOpen && activeGuild !== null}
  {#await import("./components/InviteModal.svelte") then loaded}
    {@const InviteModal = loaded.default}
    {#if inviteOpen && activeGuild !== null}
      {#key activeGuild.id}
        <InviteModal
          guildId={activeGuild.id}
          guildName={activeGuild.name}
          onclose={() => (inviteOpen = false)}
        />
      {/key}
    {/if}
  {:catch}
    {@render loadFailure(() => (inviteOpen = false))}
  {/await}
{/if}

{#if $lightbox !== null || $chatOverlay !== null}
  {#await import("./components/ChatLayer.svelte") then loaded}
    <loaded.default />
  {:catch}
    {@render loadFailure(closeChatLayer)}
  {/await}
{/if}

{#if botInvite && !signedOut}
  {#await import("./components/BotInvite.svelte") then loaded}
    <loaded.default onclose={() => (botInvite = false)} />
  {/await}
{/if}

{#if landingShown}
  {#await import("./components/InviteLanding.svelte") then loaded}
    {@const InviteLanding = loaded.default}
    {#if landingShown}
      <InviteLanding />
    {/if}
  {:catch}
    {@render loadFailure(closeInviteLanding)}
  {/await}
{/if}

{#if accountOpen && $app.user !== null}
  {#await loadAccount() then view}
    <view.default
      initialTab={accountTab}
      onclose={() => (accountOpen = false)}
      onprivacy={openAccountPrivacy}
      onadmin={() => (adminOpen = true)}
    />
  {:catch}
    {@render loadFailure(() => (accountOpen = false))}
  {/await}
{/if}

{#if privacy !== null}
  {#await import("./components/PrivacyNotice.svelte") then loaded}
    {@const PrivacyNotice = loaded.default}
    {#if privacy !== null}
      <PrivacyNotice
        serverUrl={privacy.serverUrl}
        signedIn={$app.user !== null}
        onclose={closePrivacy}
        onexport={() => leavePrivacyFor("data")}
        ondelete={() => leavePrivacyFor("account")}
      />
    {/if}
  {/await}
{/if}

{#if notificationTarget !== null && notificationName !== null && !homeMode}
  {#await import("./components/NotificationSettings.svelte") then loaded}
    {@const NotificationSettings = loaded.default}
    {#if notificationTarget !== null && notificationName !== null}
      <NotificationSettings
        scope={notificationTarget.scope}
        scopeId={notificationTarget.id}
        name={notificationName}
        onclose={() => (notificationTarget = null)}
      />
    {/if}
  {:catch}
    {@render loadFailure(() => (notificationTarget = null))}
  {/await}
{/if}

{#if editedFolderId !== null}
  {#await import("./components/FolderSettings.svelte") then loaded}
    {@const FolderSettings = loaded.default}
    {#if editedFolderId !== null}
      <FolderSettings folderId={editedFolderId} onclose={() => (editedFolderId = null)} />
    {/if}
  {:catch}
    {@render loadFailure(() => (editedFolderId = null))}
  {/await}
{/if}

{#if editedChannelId !== null && !homeMode}
  {#await import("./components/ChannelEdit.svelte") then loaded}
    {@const ChannelEdit = loaded.default}
    {#if editedChannelId !== null}
      {#key editedChannelId}
        <ChannelEdit channelId={editedChannelId} onclose={() => (editedChannelId = null)} />
      {/key}
    {/if}
  {:catch}
    {@render loadFailure(() => (editedChannelId = null))}
  {/await}
{/if}

{#if topicChannelId !== null && !homeMode}
  {#await import("./components/ChannelTopic.svelte") then loaded}
    {@const ChannelTopic = loaded.default}
    {#if topicChannelId !== null}
      <ChannelTopic channelId={topicChannelId} onclose={() => (topicChannelId = null)} />
    {/if}
  {:catch}
    {@render loadFailure(() => (topicChannelId = null))}
  {/await}
{/if}

{#if $eventsModal !== null && !homeMode}
  {#await import("./components/GuildEvents.svelte") then loaded}
    {@const GuildEvents = loaded.default}
    {#if $eventsModal !== null}
      {#key $eventsModal.guildId}
        <GuildEvents view={$eventsModal} onclose={() => eventsModal.set(null)} />
      {/key}
    {/if}
  {:catch}
    {@render loadFailure(() => eventsModal.set(null))}
  {/await}
{/if}

{#if $screenPicker !== null}
  {#await import("./components/ScreenPickerModal.svelte") then loaded}
    {@const ScreenPickerModal = loaded.default}
    {#if $screenPicker !== null}
      <ScreenPickerModal mode={$screenPicker} onclose={() => screenPicker.set(null)} />
    {/if}
  {:catch}
    {@render loadFailure(() => screenPicker.set(null))}
  {/await}
{/if}

{#if $inboxPanel !== null}
  {#await import("./components/InboxPanel.svelte") then loaded}
    {@const InboxPanel = loaded.default}
    {#if $inboxPanel !== null}
      <InboxPanel tab={$inboxPanel} />
    {/if}
  {:catch}
    {@render loadFailure(() => inboxPanel.set(null))}
  {/await}
{/if}

{#if $reminderModal !== null}
  {#await import("./components/ReminderModal.svelte") then loaded}
    {@const ReminderModal = loaded.default}
    {#if $reminderModal !== null}
      {#key $reminderModal}
        <ReminderModal target={$reminderModal} onclose={() => reminderModal.set(null)} />
      {/key}
    {/if}
  {:catch}
    {@render loadFailure(() => reminderModal.set(null))}
  {/await}
{/if}

{#if $exportModal !== null}
  {#await import("./components/ExportModal.svelte") then loaded}
    {#if $exportModal !== null}
      {#key $exportModal}
        <loaded.default target={$exportModal} onclose={() => exportModal.set(null)} />
      {/key}
    {/if}
  {:catch}
    {@render loadFailure(() => exportModal.set(null))}
  {/await}
{/if}

{#if $whiteboardPanel !== null}
  {#await import("./components/WhiteboardRoom.svelte") then loaded}
    {#if $whiteboardPanel !== null}
      {#key $whiteboardPanel.channelId}
        <loaded.default target={$whiteboardPanel} />
      {/key}
    {/if}
  {:catch}
    {@render loadFailure(() => whiteboardPanel.set(null))}
  {/await}
{/if}

{#if $toasts.length > 0}
  {#await import("./components/ToastStack.svelte") then loaded}
    <loaded.default />
  {/await}
{/if}

{#if $groupModal !== null && homeMode}
  {#await import("./components/GroupSettings.svelte") then loaded}
    {@const GroupSettings = loaded.default}
    {#if $groupModal !== null}
      {#key $groupModal}
        <GroupSettings dmId={$groupModal} onclose={() => groupModal.set(null)} />
      {/key}
    {/if}
  {:catch}
    {@render loadFailure(() => groupModal.set(null))}
  {/await}
{/if}

{#if $contextMenu !== null}
  {#await import("./components/ContextMenu.svelte") then loaded}
    {@const ContextMenu = loaded.default}
    {#if $contextMenu !== null}
      {#key $contextMenu}
        <ContextMenu view={$contextMenu} />
      {/key}
    {/if}
  {/await}
{/if}

{#if incomingCall !== null && $app.user !== null}
  {#await loadCallBanner() then loaded}
    {@const CallBanner = loaded.default}
    {#key incomingCall.dmId}
      <CallBanner call={incomingCall} title={incomingTitle} floating />
    {/key}
  {/await}
{/if}


<ConnectionBanner />
<Shortcuts />

{#if $app.user !== null && $app.settings.ui.onboarding_completed === false}
  {#await import("./components/OnboardingTour.svelte") then tour}
    <tour.default />
  {/await}
{/if}

{#if $echoTimers.length > 0}
  {#await import("./components/EchoTimers.svelte") then timers}
    <timers.default />
  {/await}
{/if}

{#if adminOpen && $app.user !== null && $app.isInstanceAdmin}
  {#await loadAdmin() then view}
    <view.default
      onclose={() => (adminOpen = false)}
      onsecurity={() => {
        adminOpen = false;
        openAccount("account");
      }}
    />
  {:catch}
    {@render loadFailure(() => (adminOpen = false))}
  {/await}
{/if}

{#if $app.reportTarget !== null && !homeMode}
  {#await import("./components/ReportDialog.svelte") then loaded}
    {@const ReportDialog = loaded.default}
    <ReportDialog />
  {/await}
{/if}

<style>
  .load-failure {
    position: fixed;
    right: 16px;
    bottom: 16px;
    z-index: 40;
    display: flex;
    align-items: center;
    gap: 10px;
    max-width: min(420px, calc(100vw - 32px));
    margin: 0;
    padding: 10px 12px;
    border: 1px solid var(--danger-line);
    border-radius: var(--radius-lg);
    background-color: var(--bg-danger-soft);
    color: var(--text-strong);
    font-size: 0.8125rem;
    box-shadow: var(--shadow-lg);
  }
  .invite-notice {
    position: fixed;
    top: 12px;
    left: 50%;
    z-index: 6;
    display: flex;
    align-items: center;
    gap: 10px;
    box-sizing: border-box;
    max-width: calc(100vw - 24px);
    margin: 0;
    padding: 8px 10px 8px 14px;
    border-radius: var(--radius-lg);
    color: var(--text-strong);
    font-size: 0.8125rem;
    box-shadow: var(--shadow-md);
    transform: translateX(-50%);
  }
  .shell {
    position: relative;
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto;
    height: 100vh;
    background-color: var(--surface-rail);
  }
  .shell.signed-out {
    display: block;
  }
  .mobile-bar,
  .mobile-error,
  .scrim {
    display: none;
  }
  .nav {
    display: grid;
    grid-template-columns: var(--rail-width) var(--sidebar-width);
    min-height: 0;
    height: 100vh;
  }
  .shell.home .nav {
    grid-template-columns: var(--rail-width);
  }
  .dock {
    position: absolute;
    bottom: 8px;
    left: calc(var(--rail-width) + 8px);
    z-index: 4;
    display: flex;
    flex-direction: column;
    box-sizing: border-box;
    width: calc(var(--sidebar-width) - 16px);
    max-height: calc(100vh - 16px);
    overflow-y: auto;
    border-radius: var(--radius-lg);
    box-shadow: var(--shadow-md);
  }
  .dock :global(.voice) {
    border-bottom: 1px solid var(--border-subtle);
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
  .stage.discover-stage {
    display: flex;
    border-left: 1px solid var(--border-subtle);
  }
  .chat {
    position: relative;
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    border-left: 1px solid var(--border-subtle);
    border-right: 1px solid var(--border-subtle);
    background-color: var(--bg-primary);
  }
  .chat-header {
    position: relative;
    z-index: 3;
    display: flex;
    flex: none;
    align-items: center;
    gap: 8px;
    box-sizing: border-box;
    min-height: var(--header-height);
    margin: 8px 12px 0;
    padding: 0 8px 0 14px;
    border-radius: var(--radius-lg);
    box-shadow: var(--shadow-md);
  }
  .topic {
    flex: 0 1 auto;
    min-width: 0;
    max-width: 40%;
    padding: 2px 8px;
    overflow: hidden;
    border: 0;
    border-left: 1px solid var(--border-muted);
    background-color: transparent;
    color: var(--text-muted);
    font-size: 0.8125rem;
    text-align: left;
    text-overflow: ellipsis;
    white-space: nowrap;
    cursor: pointer;
  }
  .topic:hover,
  .topic:focus-visible {
    color: var(--text-strong);
  }
  .chat-header h2 {
    position: relative;
    flex: 1;
    min-width: 120px;
    margin: 0;
    overflow: hidden;
    color: var(--text-strong);
    font-size: 1rem;
    font-weight: 700;
    letter-spacing: -0.01em;
    line-height: 1.5;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .sigil {
    display: inline-flex;
    margin-right: 6px;
    color: var(--text-faint);
    vertical-align: -0.25em;
  }
  .search {
    display: flex;
    flex: none;
    align-items: center;
    gap: 4px;
    box-sizing: border-box;
    width: 288px;
    height: 2.125rem;
    padding: 0 3px 0 10px;
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-md);
    background-color: var(--surface-inset);
    transition:
      border-color var(--transition),
      box-shadow var(--transition);
  }
  .search:hover {
    border-color: var(--border-strong);
  }
  .search:focus-within {
    border-color: var(--brand);
    box-shadow: 0 0 0 3px var(--glow-brand);
  }
  .search input {
    flex: 1;
    min-width: 0;
    height: 100%;
    padding: 0;
    border: 0;
    outline: none;
    background-color: transparent;
    color: var(--text-strong);
  }
  .shortcut {
    flex: none;
    padding: 1px 6px;
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-xs);
    background-color: var(--bg-hover);
    color: var(--text-faint);
    font-family: var(--font-sans);
    font-size: 0.6875rem;
    font-weight: 600;
    line-height: 1.4;
    white-space: nowrap;
    pointer-events: none;
  }
  .search button {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    position: relative;
    width: 1.75rem;
    height: 1.75rem;
    padding: 0;
    border: 0;
    border-radius: var(--radius-sm);
    background-color: transparent;
    color: var(--text-muted);
    cursor: pointer;
    transition:
      background-color var(--transition),
      color var(--transition);
  }
  .search button:hover:not(:disabled) {
    background-color: var(--bg-selected);
    color: var(--text-strong);
  }
  .header-button[aria-pressed="true"] {
    background-color: var(--bg-accent-soft);
    color: var(--text-accent);
  }
  .header-button.muted {
    color: var(--text-warning);
  }
  .chat button:disabled {
    opacity: 0.45;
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
    gap: 10px;
    box-sizing: border-box;
    width: min(380px, 45%);
    min-height: 0;
    margin: 8px 12px 12px 0;
    padding: 12px 0;
    overflow-y: auto;
    border-radius: var(--radius-lg);
    box-shadow: var(--shadow-md);
  }
  .drawer header {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 12px;
  }
  .drawer-mark {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 1.75rem;
    height: 1.75rem;
    border-radius: var(--radius-md);
    background-color: var(--bg-accent-soft);
    color: var(--text-accent);
  }
  .drawer h3 {
    flex: 1;
    min-width: 0;
    margin: 0;
    color: var(--text-strong);
    font-size: 0.875rem;
    font-weight: 700;
  }
  .close {
    width: 1.75rem;
    height: 1.75rem;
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
    gap: 2px;
    margin: 0 12px;
    padding: 3px;
    border-radius: var(--radius-md);
    background-color: var(--surface-inset);
  }
  .sort button {
    flex: 1;
    padding: 5px 10px;
    border: 0;
    border-radius: var(--radius-sm);
    background-color: transparent;
    color: var(--text-muted);
    font-size: 0.75rem;
    font-weight: 600;
    cursor: pointer;
    transition:
      background-color var(--transition),
      color var(--transition);
  }
  .sort button:hover {
    color: var(--text-strong);
  }
  .sort button.active {
    background-color: var(--bg-selected-strong);
    color: var(--text-strong);
    box-shadow: var(--shadow-sm);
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
    overflow: hidden;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    background-color: var(--bg-primary);
    transition: border-color var(--transition);
  }
  .results li:hover {
    border-color: var(--border-strong);
  }
  .results li.empty {
    padding: 16px 12px;
    border-color: transparent;
    background-color: transparent;
    color: var(--text-faint);
    font-size: 0.8125rem;
    text-align: center;
  }
  .result-meta {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 6px 8px 0 12px;
    color: var(--text-faint);
    font-size: 0.6875rem;
    font-weight: 600;
  }
  .origin {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .jump {
    flex: none;
    padding: 3px 9px;
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-pill);
    background-color: var(--bg-hover);
    color: var(--text-normal);
    font-size: 0.6875rem;
    font-weight: 600;
    cursor: pointer;
    transition:
      border-color var(--transition),
      color var(--transition);
  }
  .jump:hover {
    border-color: var(--brand);
    color: var(--text-strong);
  }
  .more {
    flex: none;
    margin: 0 12px;
  }
  .side {
    display: flex;
    flex-direction: column;
    box-sizing: border-box;
    width: var(--members-width);
    min-height: 0;
    height: 100vh;
    background-color: var(--surface-sidebar);
  }
  .shell.home .side {
    display: none;
  }
  .side.collapsed {
    display: none;
  }
  .roster {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
  }
  @media (max-width: 1180px) {
    .search {
      width: 200px;
    }
  }
  @media (max-width: 767px) {
    .shell {
      grid-template-columns: minmax(0, 1fr);
      grid-template-rows: auto auto minmax(0, 1fr);
      height: 100vh;
      height: 100dvh;
    }
    .mobile-bar {
      display: flex;
      grid-row: 1;
      align-items: center;
      gap: 8px;
      padding: 4px 8px;
      border-bottom: 1px solid var(--border-subtle);
      background-color: var(--surface-sidebar);
    }
    .mobile-title {
      flex: 1;
      min-width: 0;
      margin: 0;
      overflow: hidden;
      font-size: 1rem;
      font-weight: 700;
      text-overflow: ellipsis;
      white-space: nowrap;
    }
    .drawer-toggle {
      width: 44px;
      height: 44px;
      color: var(--text-strong);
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
      z-index: 20;
      height: auto;
      visibility: hidden;
      transition:
        transform 0.18s var(--ease),
        visibility 0s linear 0.18s;
    }
    .nav {
      left: 0;
      width: min(calc(var(--rail-width) + var(--sidebar-width)), calc(100vw - 48px));
      grid-template-columns: var(--rail-width) minmax(0, 1fr);
      transform: translateX(-100%);
    }
    .shell.home .nav {
      width: var(--rail-width);
    }
    .side,
    .shell.home .side {
      right: 0;
      display: flex;
      width: min(320px, calc(100vw - 48px));
      transform: translateX(100%);
    }
    .nav.open,
    .side.open {
      visibility: visible;
      transform: none;
      box-shadow: 0 0 24px var(--shadow-high);
      transition: transform 0.18s var(--ease);
    }
    .dock.docked {
      position: static;
      flex: none;
      width: auto;
      max-height: 70%;
      margin-top: auto;
      border-top: 1px solid var(--border-subtle);
      border-radius: 0;
      background-color: var(--surface-raised);
      box-shadow: none;
    }
    .scrim {
      position: fixed;
      inset: 0;
      z-index: 15;
      display: block;
      width: 100%;
      height: 100%;
      padding: 0;
      border: 0;
      background: var(--overlay);
      cursor: default;
    }
    .chat {
      border-left: 0;
      border-right: 0;
    }
    .chat-header {
      gap: 4px;
      min-height: 0;
      margin: 6px 8px 0;
      padding: 4px 6px;
    }
    .member-toggle {
      display: none;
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
      width: auto;
      min-width: 0;
      height: 44px;
    }
    .shortcut {
      display: none;
    }
    .header-button {
      width: 44px;
      height: 44px;
    }
    .chat-body {
      position: relative;
      overflow: hidden;
    }
    .drawer {
      position: absolute;
      inset: 0;
      z-index: 5;
      width: auto;
      margin: 0;
      border-radius: 0;
      background-color: var(--surface-raised);
    }
  }
</style>
