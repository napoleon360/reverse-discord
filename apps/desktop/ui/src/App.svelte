<script lang="ts">
  import { onMount, tick, untrack } from "svelte";
  import { focusTrap } from "./lib/a11y";
  import { takeAccountLink } from "./lib/accountLink";
  import type { Id, Message, SearchSort } from "./lib/api";
  import type { AccountTab, ChannelDraft, GuildSection, NotificationTarget, PrivacyView } from "./lib/appModals";
  import { again, at } from "./lib/loadTurns";
  import type { LoadTurns } from "./lib/loadTurns";
  import { closeContextMenu, contextMenu, menuFailure, uiIntent } from "./lib/contextMenu";
  import { closeLightbox, lightbox } from "./lib/lightbox";
  import { chatOverlay } from "./lib/chatOverlay";
  import { accountSwitcher, fullProfile } from "./lib/profileModal";
  import { tagCard } from "./lib/tagCard";
  import {
    closePanels,
    eventsModal,
    exportModal,
    groupModal,
    inactiveGroupsOpen,
    chatStacked,
    inboxPanel,
    onboardingPanel,
    reminderModal,
    screenPicker,
    threadPanel,
    topicsPanel,
    toasts,
    whiteboardPanel,
    voiceTools,
  } from "./lib/panels";
  import { activityLauncher, activityStage, chessReview } from "./lib/activityState";
  import { scheduledLoad, scheduledMessages, scheduledPanel } from "./lib/scheduledState";
  import { readMemberListHidden, storeMemberListHidden } from "./lib/layoutPrefs";
  import { missedAnchor, summarizedChannel } from "./lib/summaryRules";
  import {
    app,
    clearError,
    closeInviteLanding,
    closeOverwriteEditor,
    closePins,
    closeSearch,
    dmTitle,
    inviteLanding,
    jumpToMessage,
    liveTransfers,
    loadInstance,
    openChannelLink,
    openOverwriteEditor,
    openPins,
    rememberPlace,
    restoreSession,
    ringingCalls,
    scopeMuted,
    showInviteCard,
  } from "./lib/store";
  import { stageFocus, stageOffers, stageView, voiceAsking, voiceJoining } from "./lib/voiceDock";
  import { clipEditor } from "./lib/clipState";
  import { shownKeys } from "./lib/modKeys";
  import { nativeDialog } from "./lib/nativeDialog";
  import { followOfficialBot, forgetOfficialBot } from "./lib/officialBot";
  import ChannelHeader from "./components/ChannelHeader.svelte";
  import ChannelList from "./components/ChannelList.svelte";
  import ConnectionBanner from "./components/ConnectionBanner.svelte";
  import GuildMessage from "./components/GuildMessage.svelte";
  import Icon from "./components/StartIcon.svelte";
  import MessageInput from "./components/MessageInput.svelte";
  import MessageList from "./components/MessageList.svelte";
  import { gated } from "./lib/safety";
  import ServerList from "./components/ServerList.svelte";
  import TypingBar from "./components/TypingBar.svelte";
  import UserBar from "./components/UserBar.svelte";

  const MOBILE_QUERY = "(max-width: 767px)";
  const COMPACT_QUERY = "(min-width: 768px) and (max-width: 1100px)";
  const STACK_WIDTH = 700;
  const DM_DRAWER_ID = "dm-drawer";
  const DOCK_GAP = 16;
  const WARM_DELAY_MS = 1200;

  const loadModals = () => import("./components/AppModals.svelte");
  const loadShortcuts = () => import("./components/Shortcuts.svelte");
  const loadAdmin = () => import("./components/AdminPanel.svelte");
  const loadHome = () => import("./components/DmView.svelte");
  const loadLayers = () => import("./components/GlobalLayers.svelte");
  const loadThread = () => import("./components/ThreadPanel.svelte");
  const loadRoster = () => import("./components/MemberList.svelte");
  const loadTopics = () => import("./components/TopicsPanel.svelte");
  const loadReview = () => import("./components/activities/review/ChessReview.svelte");
  const loadLanding = () => import("./components/InviteLanding.svelte");
  const loadCallBanner = () => import("./components/CallBanner.svelte");
  const loadStage = () => import("./components/StreamViewer.svelte");
  const loadDock = () => import("./components/VoiceDock.svelte");
  const loadDrawers = () => import("./components/ChatDrawers.svelte");
  const loadSeal = () => import("./components/CallSeal.svelte");
  const loadMini = () => import("./components/StreamMiniPlayer.svelte");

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
  let followChannelId = $state<Id | null>(null);
  let screeningOpen = $state(false);
  let drawersWanted = $state(false);
  let query = $state("");
  let sort = $state<SearchSort>("relevance");
  let channelDraft = $state<ChannelDraft | null>(null);
  let inviteOpen = $state(false);
  let botInvite = $state(window.location.pathname.startsWith("/bot-invite/"));
  let signInRequest = $state(/^\/oauth2\/authorize\/?$/.test(window.location.pathname));
  let accountLink = $state(takeAccountLink(window.location, window.history));
  let mobile = $state(window.matchMedia(MOBILE_QUERY).matches);
  let compact = $state(window.matchMedia(COMPACT_QUERY).matches);
  let chatWidth = $state(0);
  let navOpen = $state(false);
  let membersOpen = $state(false);
  let membersHidden = $state(readMemberListHidden(window.localStorage));
  let navToggle = $state<HTMLButtonElement | null>(null);
  let membersToggle = $state<HTMLButtonElement | null>(null);
  let dockHeight = $state(0);
  let searchAssist = $state(false);
  const turns = $state<LoadTurns>({});

  void restoreSession();

  const homeMode = $derived($app.mode === "home");
  const discoverMode = $derived($app.mode === "discover");
  const signedOut = $derived($app.user === null);
  const serverUrl = $derived($app.baseUrl);
  const sealing = $derived(
    $app.channels.some((channel) => channel.voice_encrypted === true) || $app.dms.some((dm) => dm.call_encrypted === true),
  );

  let sealTries = $state(0);

  $effect(() => {
    if (sealing && sealTries >= 0) {
      void import("./lib/sealWatch")
        .then((loaded) => loaded.watchSeals())
        .catch(() => setTimeout(() => (sealTries += 1), 15_000));
    }
  });

  const voiceActive = $derived(
    $app.voice.connected || $app.voice.mode !== null || ($voiceJoining !== null && !$voiceAsking),
  );
  const voicePaused = $derived($app.voice.suspended === true);
  const loadPause = () => import("./components/VoicePause.svelte");

  $effect(() => {
    if (voiceActive) {
      void loadPause().catch(() => undefined);
    }
  });
  const pauseText = $derived(
    voicePaused ? "Vocal suspendu : vous reviendrez automatiquement." : "",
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
  const miniShown = $derived(!voicePaused && stageView($app, $stageFocus) === "mini");
  const dockSpace = $derived(mobile || signedOut ? "0px" : `${dockHeight + DOCK_GAP}px`);
  const inviteLogin = $derived(signedOut && $inviteLanding?.stage === "login");
  const layersWanted = $derived(
    $fullProfile !== null ||
      $tagCard !== null ||
      $accountSwitcher ||
      $app.profileCard !== null ||
      $lightbox !== null ||
      $chatOverlay !== null ||
      $eventsModal !== null ||
      $screenPicker !== null ||
      $inboxPanel !== null ||
      $scheduledPanel !== null ||
      $reminderModal !== null ||
      $exportModal !== null ||
      $voiceTools !== null ||
      $whiteboardPanel !== null ||
      $activityStage !== null ||
      $activityLauncher !== null ||
      $toasts.length > 0 ||
      $groupModal !== null ||
      $inactiveGroupsOpen ||
      $contextMenu !== null ||
      $nativeDialog !== null ||
      $clipEditor !== null ||
      $app.reportTarget !== null,
  );
  const layersNeeded = $derived(
    layersWanted || $liveTransfers > 0 || ($app.user !== null && $app.settings.ui.onboarding_completed === false),
  );
  const landingShown = $derived($inviteLanding !== null && !inviteLogin);

  $effect(() => {
    rememberPlace($app);
  });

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
      followChannelId = null;
      screeningOpen = false;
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
    const view = $topicsPanel;
    if (view !== null && (homeMode || view.channelId !== $app.activeChannelId || $app.search.open || $app.pinsOpen || $threadPanel !== null)) {
      topicsPanel.set(null);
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
        loadModals().then((modals) => modals.warmScreens()),
        loadShortcuts(),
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
          ? channel.kind === "text"
            ? `# ${channel.name}`
            : channel.name
          : (activeGuild?.name ?? "rcord"),
  );

  $effect(() => {
    if (discoverMode && mobile) {
      untrack(closeDrawers);
    }
  });
  const membersLayered = $derived(compact && !homeMode && !discoverMode);
  const drawerOpen = $derived((mobile && (navOpen || membersOpen)) || (membersLayered && membersOpen));
  const stacked = $derived(!mobile && chatWidth > 0 && chatWidth < STACK_WIDTH);

  $effect(() => {
    chatStacked.set(stacked);
  });

  $effect(() => {
    if (!membersLayered && !mobile) {
      untrack(() => {
        membersOpen = false;
      });
    }
  });
  const conferenceId = $derived(
    $app.channels.some((entry) => entry.stage === true && entry.id === $app.voice.channelId)
      ? $app.voice.channelId
      : null,
  );
  const adult = $derived(gated(channel, $app.safety));
  const channelMuted = $derived(channel !== null && scopeMuted($app, "channel", channel.id));
  const screeningPending = $derived(
    !homeMode && $app.activeGuildId !== null && $app.screeningPending.includes($app.activeGuildId),
  );

  $effect(() => {
    if ($app.search.open || $app.pinsOpen) {
      drawersWanted = true;
    }
  });
  const missedTopicsAnchor = $derived(
    missedAnchor(summarizedChannel(channel, $app.guilds), $app.settings.ui.missed_digest !== false, $app.unreadMarkerId),
  );
  const modalsAsked = $derived(
    settingsOpen ||
      accountOpen ||
      privacy !== null ||
      notificationTarget !== null ||
      editedFolderId !== null ||
      editedChannelId !== null ||
      channelDraft !== null ||
      inviteOpen ||
      topicChannelId !== null ||
      screeningOpen ||
      followChannelId !== null ||
      $app.overwriteEditor !== null,
  );
  const modalsWanted = $derived(modalsAsked || $app.rolePreview !== null || $onboardingPanel !== null);

  function closeModals(): void {
    settingsOpen = false;
    accountOpen = false;
    privacy = null;
    notificationTarget = null;
    editedFolderId = null;
    editedChannelId = null;
    channelDraft = null;
    inviteOpen = false;
    topicChannelId = null;
    screeningOpen = false;
    followChannelId = null;
    closeOverwriteEditor();
  }

  function dropLayers(): void {
    closeContextMenu();
    closeLightbox();
    for (const layer of [fullProfile, tagCard, chatOverlay, eventsModal, screenPicker, inboxPanel, scheduledPanel, reminderModal]) {
      layer.set(null);
    }
    for (const layer of [exportModal, voiceTools, whiteboardPanel, activityStage, activityLauncher, groupModal, nativeDialog, clipEditor]) {
      layer.set(null);
    }
    accountSwitcher.set(false);
    inactiveGroupsOpen.set(false);
    toasts.set([]);
    app.update((state) => ({ ...state, profileCard: null, reportTarget: null }));
  }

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

  const signedInId = $derived($app.user?.id ?? null);
  const gatewayOnline = $derived($app.gatewayStatus === "online");

  $effect(() => {
    const userId = signedInId;
    if (userId === null) {
      forgetOfficialBot();
      nativeDialog.set(null);
      return;
    }
    if (gatewayOnline) {
      followOfficialBot(userId);
    }
  });

  $effect(() => {
    if (signedInId === null) {
      activityStage.set(null);
      activityLauncher.set(null);
    } else {
      void import("./lib/activities").then((kit) => kit.followActivities()).catch(() => undefined);
    }
  });

  $effect(() => {
    if (signedInId !== null) {
      void import("./lib/natives").then((kit) => kit.purgeLegacyStorage(localStorage)).catch(() => undefined);
    }
  });

  $effect(() => {
    if (signedInId === null) {
      scheduledPanel.set(null);
      scheduledMessages.set([]);
      scheduledLoad.set("idle");
      return;
    }
    void import("./lib/scheduled")
      .then((kit) => kit.bootScheduled(() => scheduledPanel.set({ placeId: null })))
      .catch(() => scheduledLoad.set("error"));
  });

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
    const media = window.matchMedia(COMPACT_QUERY);
    const sync = (): void => {
      compact = media.matches;
      membersOpen = false;
    };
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

  function membersOrigin(): HTMLElement | null {
    return membersLayered ? document.querySelector<HTMLElement>('[data-testid="toggle-member-list"]') : membersToggle;
  }

  function closeDrawers(): void {
    const toggle = navOpen ? navToggle : membersOpen ? membersOrigin() : null;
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

  function searchWith(step: (kit: typeof import("./lib/messageActions")) => Promise<void>): void {
    void import("./lib/messageActions")
      .then(step)
      .catch(() => app.update((state) => ({ ...state, error: "La recherche est indisponible hors ligne : reconnectez-vous puis réessayez." })));
  }

  function submitSearch(event: SubmitEvent): void {
    event.preventDefault();
    if (query.trim() !== "") {
      threadPanel.set(null);
      searchWith((kit) => kit.runSearch(query, sort, {}, undefined));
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
      searchWith((kit) => kit.runSearch($app.search.query, next));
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
      topicsPanel.set(null);
      void openPins();
    }
  }

  function toggleTopics(): void {
    if ($topicsPanel !== null) {
      topicsPanel.set(null);
    } else if (channel !== null) {
      closeSearch();
      closePins();
      threadPanel.set(null);
      topicsPanel.set({ channelId: channel.id, after: null });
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
      <kbd class="shortcut" aria-hidden="true">{shownKeys("Ctrl F")}</kbd>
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

{#snippet headerSearch()}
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
{/snippet}

{#snippet pause(banner: boolean)}
  {#await loadPause() then loaded}
    <loaded.default {banner} />
  {:catch}
    <p class="ui-hint" data-testid="voice-pause">{pauseText}</p>
  {/await}
{/snippet}

{#snippet dock()}
  {#if voicePaused}
    {@render pause(false)}
  {:else if voiceActive}
    {#if miniShown && !mobile}
      {#await loadMini() then loaded}
        <loaded.default />
      {:catch}<span class="sr-only">Module indisponible hors ligne.</span>{/await}
    {/if}
    {#await loadSeal() then loaded}
      <loaded.default />
    {:catch}<span class="sr-only">Module indisponible hors ligne.</span>{/await}
    {#await at(turns.dock, loadDock) then loaded}
      {@const VoiceDock = loaded.default}
      <VoiceDock roster={!voiceListed} onvoicesettings={() => openAccount("voice")} />
    {:catch}
      {@render loadFailure(null, again(turns, "dock"))}
    {/await}
  {/if}
  <UserBar onaccount={() => openAccount("account")} onvoicesettings={() => openAccount("voice")} onfamily={() => openAccount("family")} />
{/snippet}

{#snippet loadFailure(dismiss: (() => void) | null, retry: (() => void) | null = null)}
  <p class="load-failure" role="alert">
    <Icon name="alert" size={16} />
    <span>Ce contenu n'a pas pu être chargé : vérifiez la connexion au serveur, puis réessayez.</span>
    {#if retry !== null}
      <button type="button" class="button-quiet ui-compact" data-testid="load-retry" onclick={retry}>Réessayer</button>
    {/if}
    {#if dismiss !== null}
      <button type="button" class="button-quiet ui-compact" onclick={dismiss}>Fermer</button>
    {/if}
  </p>
{/snippet}

{#snippet publicNote()}
  <p class="public-note" data-testid="public-note-plain">Public sur le web : tout le monde peut lire ce que vous écrivez ici.</p>
{/snippet}

<svelte:window onkeydown={onWindowKey} />

<main class="shell" class:home={homeMode} class:discover={discoverMode} class:signed-out={signedOut} style:--dock-space={dockSpace}>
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
        {@render loadFailure(null, () => window.location.reload())}
      {/await}
    {/if}
  {:else}
    <h1 class="sr-only">{mobileTitle}</h1>
    <p class="sr-only" role="status" data-testid="voice-pause-status">{pauseText}</p>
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

    <div class="mobile-notes">
      {#if mobile && voicePaused && !navOpen}
        <div class="mobile-pause">{@render pause(true)}</div>
      {/if}
      {#if mobile && !membersOpen && $app.error}
        <p class="mobile-error" role="alert" data-testid="app-error-banner">
          <span>{$app.error}</span>
          <button type="button" onclick={clearError}>Fermer</button>
        </p>
      {/if}
    </div>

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
      {:else if discoverMode}
        {#await import("./components/DiscoverSidebar.svelte") then loaded}
          <loaded.default onnavigate={onNavigate} />
        {:catch}<span class="sr-only">Module indisponible hors ligne.</span>{/await}
      {/if}
    </div>

    {#if !mobile}
      <div class="dock ui-glass" bind:clientHeight={dockHeight}>
        {@render dock()}
      </div>
    {/if}

    {#if homeMode}
      <div class="stage">
        {#await at(turns.home, loadHome) then view}
          <view.default drawerId={DM_DRAWER_ID} drawerOpen={mobile && navOpen} onnavigate={onNavigate} />
        {:catch}
          {@render loadFailure(null, again(turns, "home"))}
        {/await}
      </div>
    {:else if discoverMode}
      <div class="stage discover-stage">
        {#await import("./components/DiscoverView.svelte") then view}
          <view.default />
        {:catch}
          <p class="ui-hint lazy-offline" role="status" data-testid="lazy-offline">Découvrir est indisponible hors ligne : reconnectez-vous puis réessayez.</p>
        {/await}
      </div>
    {:else}
      <div class="stage guild">
        <section class="chat" bind:clientWidth={chatWidth}>
          <ChannelHeader
            {channel}
            membersHidden={membersLayered ? !membersOpen : membersHidden}
            {channelMuted}
            search={headerSearch}
            ontopic={(channelId) => (topicChannelId = channelId)}
            onthreads={toggleThreads}
            onpins={togglePins}
            ontopics={toggleTopics}
            onmembers={membersLayered ? toggleMembers : toggleMemberList}
            onnotifications={openChannelNotifications}
            onfollow={(channelId) => (followChannelId = channelId)}
          />

          {#if stageWanted}
            {#await loadStage() then loaded}
              {@const StreamViewer = loaded.default}
              <StreamViewer />
            {:catch}
              <p class="ui-hint lazy-offline" role="status" data-testid="lazy-offline">La scène est indisponible hors ligne : reconnectez-vous puis réessayez.</p>
            {/await}
          {/if}

          {#if conferenceId !== null}
            {#await import("./components/StageView.svelte") then loaded}
              {@const StageView = loaded.default}
              {#key conferenceId}
                <StageView channelId={conferenceId} />
              {/key}
            {:catch}
              <p class="ui-hint lazy-offline" role="status" data-testid="lazy-offline">La scène est indisponible hors ligne : reconnectez-vous puis réessayez.</p>
            {/await}
          {/if}

          <div class="chat-body" class:stacked>
            <div class="conversation">
              {#if channel?.default_spoiler === true}
                <p class="spoiler-note" role="note" data-testid="spoiler-banner">
                  <Icon name="eye-off" size={14} />Salon spoiler : les messages sont masqués par défaut
                </p>
              {/if}
              {#if channel !== null && (adult || channel.kind === "media" || channel.kind === "forum")}
                {#await adult ? import("./components/AgeGate.svelte") : channel.kind === "media" ? import("./components/MediaGalleryView.svelte") : import("./components/ForumView.svelte") then loaded}
                  {@const Posts = loaded.default}
                  {#key channel.id}
                    <Posts channelId={channel.id} />
                  {/key}
                {:catch}
                  <p class="ui-alert danger" role="alert">Ce salon n'a pas pu être chargé : reconnectez-vous puis réessayez.</p>
                {/await}
              {:else}
                {#if missedTopicsAnchor !== null && channel !== null}
                  {#await import("./components/MissedTopics.svelte") then loaded}
                    {#key `${channel.id}:${missedTopicsAnchor}`}
                      <loaded.default channelId={channel.id} after={missedTopicsAnchor} />
                    {/key}
                  {:catch}
                    <span class="sr-only">Module indisponible hors ligne.</span>
                  {/await}
                {/if}
                <MessageList />
                <TypingBar conversationId={$app.activeChannelId} />
                {#if screeningPending}
                  <div class="screening-bar" role="status" data-testid="screening-banner">
                    <Icon name="shield-check" size={18} />
                    <span>Lisez et acceptez le règlement du serveur pour écrire, réagir et rejoindre les salons vocaux.</span>
                    <button
                      type="button"
                      class="button-primary ui-compact"
                      data-testid="screening-open"
                      onclick={() => (screeningOpen = true)}
                    >
                      Lire le règlement
                    </button>
                  </div>
                {/if}
                {#if channel?.public_web}
                  {#await import("./components/PublicMark.svelte")}
                    {@render publicNote()}
                  {:then loaded}
                    <loaded.default {channel} />
                  {:catch}
                    {@render publicNote()}
                  {/await}
                {/if}
                <MessageInput />
              {/if}
            </div>

            {#if $threadPanel !== null}
              {#await at(turns.thread, loadThread) then loaded}
                {@const ThreadPanel = loaded.default}
                {#if $threadPanel !== null}
                  <ThreadPanel view={$threadPanel} />
                {/if}
              {:catch}
                {@render loadFailure(() => threadPanel.set(null), again(turns, "thread"))}
              {/await}
            {:else if $topicsPanel !== null}
              {#await at(turns.topics, loadTopics) then loaded}
                {@const TopicsPanel = loaded.default}
                {#if $topicsPanel !== null}
                  <TopicsPanel view={$topicsPanel} />
                {/if}
              {:catch}
                {@render loadFailure(() => topicsPanel.set(null), again(turns, "topics"))}
              {/await}
            {:else if drawersWanted}
              {#await at(turns.drawers, loadDrawers) then loaded}
                <loaded.default onjump={jumpToHit} ondismiss={dismissSearch} onsort={changeSort} />
              {:catch}
                {@render loadFailure(() => (drawersWanted = false), again(turns, "drawers"))}
              {/await}
            {/if}
          </div>
        </section>
      </div>
    {/if}

    <aside
      class="side"
      class:open={membersOpen}
      class:collapsed={membersHidden && !mobile && !membersLayered && !homeMode}
      data-hidden={membersHidden && !mobile && !membersLayered && !homeMode ? "true" : "false"}
      id="members-drawer"
      data-testid="members-drawer"
      aria-label={homeMode ? "Panneau du compte" : mobile ? "Membres et compte" : "Membres"}
      use:focusTrap={{ active: (mobile || membersLayered) && membersOpen, restore: membersOrigin }}
    >
      {#if !homeMode && !discoverMode}
        <div class="roster">
          {#await at(turns.roster, loadRoster) then loaded}
            <loaded.default />
          {:catch}
            {@render loadFailure(null, again(turns, "roster"))}
          {/await}
        </div>
      {/if}
      {#if mobile}
        <div class="dock docked">
          {@render dock()}
        </div>
      {/if}
    </aside>

    {#if mobile && miniShown}
      <div class="mini-float" data-testid="stream-mini-float">
        {#await loadMini() then loaded}
          <loaded.default />
        {:catch}<span class="sr-only">Module indisponible hors ligne.</span>{/await}
      </div>
    {/if}

    {#if drawerOpen}
      <button
        type="button"
        class="scrim"
        tabindex="-1"
        aria-label="Fermer le panneau"
        data-testid="drawer-scrim"
        onclick={closeDrawers}
      ></button>
    {/if}
  {/if}
</main>

{#if modalsWanted}
  {#await at(turns.modals, loadModals) then modals}
    <modals.default
      failure={loadFailure}
      onadmin={() => (adminOpen = true)}
      bind:settingsOpen
      {guildSection}
      bind:accountOpen
      bind:accountTab
      bind:privacy
      bind:notificationTarget
      bind:editedFolderId
      bind:editedChannelId
      bind:channelDraft
      bind:inviteOpen
      bind:topicChannelId
      bind:screeningOpen
      bind:followChannelId
    />
  {:catch}
    {#if modalsAsked}
      {@render loadFailure(closeModals, again(turns, "modals"))}
    {:else}
      <span class="sr-only">Module indisponible hors ligne.</span>
    {/if}
  {/await}
{/if}

{#if $chessReview !== null && !signedOut}
  {#await at(turns.review, loadReview) then loaded}
    {#if $chessReview !== null}
      <loaded.default target={$chessReview} onclose={() => chessReview.set(null)} />
    {/if}
  {:catch}
    {@render loadFailure(() => chessReview.set(null), again(turns, "review"))}
  {/await}
{/if}

{#if accountLink !== null}
  {#await import("./components/AccountLinkDialog.svelte") then loaded}
    {#if accountLink !== null}
      <loaded.default link={accountLink} onclose={() => (accountLink = null)} />
    {/if}
  {:catch}
    <p class="ui-hint lazy-offline" role="status" data-testid="lazy-offline">Lien de compte indisponible hors ligne : reconnectez-vous puis rouvrez le lien.</p>
  {/await}
{/if}

{#if botInvite && !signedOut}
  {#await import("./components/BotInvite.svelte") then loaded}
    <loaded.default onclose={() => (botInvite = false)} />
  {:catch}
    <p class="ui-hint lazy-offline" role="status" data-testid="lazy-offline">Installation du robot indisponible hors ligne : reconnectez-vous puis réessayez.</p>
  {/await}
{/if}

{#if signInRequest && !signedOut}
  {#await import("./components/OAuth2AuthorizeView.svelte") then loaded}
    <loaded.default onclose={() => (signInRequest = false)} />
  {:catch}
    <p class="ui-hint lazy-offline" role="status" data-testid="lazy-offline">Demande de connexion indisponible hors ligne : reconnectez-vous puis réessayez.</p>
  {/await}
{/if}

{#if landingShown}
  {#await at(turns.landing, loadLanding) then loaded}
    {@const InviteLanding = loaded.default}
    {#if landingShown}
      <InviteLanding />
    {/if}
  {:catch}
    {@render loadFailure(closeInviteLanding, again(turns, "landing"))}
  {/await}
{/if}


{#if incomingCall !== null && $app.user !== null}
  {#await at(turns.call, loadCallBanner) then loaded}
    {@const CallBanner = loaded.default}
    {#key incomingCall.dmId}
      <CallBanner call={incomingCall} title={incomingTitle} floating />
    {/key}
  {:catch}
    {@render loadFailure(null, again(turns, "call"))}
  {/await}
{/if}

<ConnectionBanner />
{#if $app.voice.encrypted}
  {#await import("./components/CallSealAlert.svelte") then loaded}
    <loaded.default />
  {:catch}
    <span class="sr-only">Module indisponible hors ligne.</span>
  {/await}
{/if}
{#await loadShortcuts() then shortcuts}
  <shortcuts.default />
{:catch}
  <span class="sr-only">Raccourcis clavier indisponibles hors ligne : rechargez la page après la reconnexion.</span>
{/await}

{#if adminOpen && $app.user !== null && $app.isInstanceAdmin}
  {#await at(turns.admin, loadAdmin) then view}
    <view.default
      onclose={() => (adminOpen = false)}
      onsecurity={() => {
        adminOpen = false;
        openAccount("account");
      }}
    />
  {:catch}
    {@render loadFailure(() => (adminOpen = false), again(turns, "admin"))}
  {/await}
{/if}

{#if layersNeeded}
  {#await at(turns.layers, loadLayers) then layers}
    <layers.default />
  {:catch}
    {#if layersWanted}
      {@render loadFailure(dropLayers, again(turns, "layers"))}
    {:else}
      <span class="sr-only">Module indisponible hors ligne.</span>
    {/if}
  {/await}
{/if}

{#if $menuFailure !== null}
  {@render loadFailure(closeContextMenu, $menuFailure)}
{/if}

<style>
  .load-failure {
    position: fixed;
    right: 16px;
    bottom: 16px;
    z-index: calc(var(--z-modal) + 10);
    display: flex;
    align-items: center;
    gap: 10px;
    box-sizing: border-box;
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
  .public-note {
    margin: 0;
    padding: 4px 16px;
    color: var(--rcord-text-warning);
    font-size: 0.75rem;
    font-weight: 600;
  }
  .load-failure button {
    flex-shrink: 0;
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
  .mobile-notes,
  .scrim {
    display: none;
  }
  .scrim {
    position: fixed;
    inset: 0;
    z-index: 15;
    width: 100%;
    height: 100%;
    padding: 0;
    border: 0;
    background: var(--overlay);
    cursor: default;
    animation: stage-in 120ms var(--ease) both;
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
    animation: stage-in 150ms var(--ease) both;
  }
  @keyframes stage-in {
    from {
      opacity: 0;
    }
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
  .spoiler-note {
    display: flex;
    gap: 6px;
    align-items: center;
    margin: 0;
    padding: 6px 16px;
    border-bottom: 1px solid var(--border-subtle);
    color: var(--text-muted);
    font-size: 0.8125rem;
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
  .shell.home .side,
  .shell.discover .side {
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
  .chat-body.stacked {
    position: relative;
    overflow: hidden;
  }
  .chat-body.stacked > :global(aside) {
    position: absolute;
    inset: 0;
    z-index: 5;
    width: auto;
    margin: 0;
    border-radius: 0;
    background-color: var(--surface-raised);
  }
  @media (max-width: 1180px) {
    .search {
      width: 200px;
    }
  }
  @media (min-width: 768px) and (max-width: 1100px) {
    .side {
      position: fixed;
      top: 0;
      right: 0;
      bottom: 0;
      z-index: 20;
      height: auto;
      visibility: hidden;
      transform: translateX(100%);
      transition:
        transform 0.18s var(--ease),
        visibility 0s linear 0.18s;
    }
    .side.open {
      visibility: visible;
      transform: none;
      box-shadow: 0 0 24px var(--shadow-high);
      transition: transform 0.18s var(--ease);
    }
    .scrim {
      display: block;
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
      align-items: center;
      justify-content: space-between;
      gap: 8px;
      margin: 0;
      padding: 6px 12px;
      background: var(--bg-danger-soft);
      color: var(--text-strong);
      font-size: 0.8125rem;
    }
    .mobile-notes {
      display: block;
      grid-row: 2;
      min-width: 0;
    }
    .mobile-pause {
      padding: 8px 12px;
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
    .shell.home .side,
    .shell.discover .side {
      right: 0;
      display: flex;
      width: min(320px, calc(100vw - 48px));
      transform: translateX(100%);
    }
    .nav.open,
    .shell .side.open {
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
      display: block;
    }
    .chat {
      border-left: 0;
      border-right: 0;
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
    .chat-body {
      position: relative;
      overflow: hidden;
    }
    .mini-float {
      position: fixed;
      top: 60px;
      right: 8px;
      z-index: 12;
      width: min(15rem, 60vw);
    }
  }
</style>
