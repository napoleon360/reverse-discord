<script lang="ts">
  import { onMount, tick, untrack } from "svelte";
  import { activityLauncher, composerPlace } from "../lib/activityState";
  import type { DmChannel, DmMessage, Id, PollDraft, SendOptions, UploadTarget } from "../lib/api";
  import { openContextMenu, uiIntent } from "../lib/contextMenu";
  import { loadCodeBlockView } from "../lib/codeBlockView";
  import { headerFit } from "../lib/headerFit";
  import { usableEmojis } from "../lib/emoji";
  import { accentColor, compareIds, displayName, formatTime, handleOf } from "../lib/format";
  import { dmScope } from "../lib/interactionTrace";
  import { windowIsActive } from "../lib/notify";
  import { followOfficialBot, officialBot as officialStatus, officialOnline } from "../lib/officialBot";
  import { callSealed } from "../lib/callSeal";
  import { groupModal, reminderModal, whiteboardPanel } from "../lib/panels";
  import { openFullProfile } from "../lib/profileModal";
  import { LOCKED_MESSAGE, UNENCRYPTED_BADGE, lockedOut, secretSendBlock, unencryptedInSecret } from "../lib/secretGate";
  import type { SecretVaultStatus } from "../lib/secretGate";
  import { app, authorBadge, closedDmSearch, editableContent, findUser, hushed, jumpToDmMessage, launcherOf, mentionContext, messageExcerpt, openChannelLink, openProfile, pendingReminder, postPoll, savedKey, editLastMessage, inDmCall, setAttention, settleEditRequest } from "../lib/store";
  import { endCamera, startCamera } from "../lib/voiceSession";
  import { hideEmbeds } from "../lib/messageActions";
  import { dmMentionDirectory } from "../lib/deferredActions";
  import { acknowledgeDm, closeDmPins, dismissCallNotice, dmUnreadCount, fetchDmReactors, loadNewerDmMessages, loadOlderDmMessages, notifyDmTyping, openDmPins, postDirectMessage, refreshDmAttachments, reviseDirectMessage } from "../lib/dmActions";
  import { disconnectVoice, blockFriend, markDmRead, removeDirectMessage, setDmReplyTarget, setReplyPing, showLatestDmMessages, toggleDmPin, toggleDmReaction } from "../lib/sharedActions";
  import type { CallEndReason } from "../lib/store";
  import { pushToast } from "../lib/toasts";
  import { chatDecoration, nameLook, profileLook, shownCosmetics } from "../lib/cosmeticIds";
  import { appearance } from "../lib/appearance";
  import { profileFrozen } from "../lib/profileMotion";
  import { voiceJoining } from "../lib/voiceDock";
  import { joinCall } from "../lib/stageActions";
  import CallBanner from "./CallBanner.svelte";
  import Composer from "./Composer.svelte";
  import IgnoredMessage from "./IgnoredMessage.svelte";
  import PendingMessages from "./PendingMessages.svelte";
  import InboxButton from "./InboxButton.svelte";
  import RichMessage from "./RichMessage.svelte";
  import StreamViewer from "./StreamViewer.svelte";
  import TypingBar from "./TypingBar.svelte";
  import Icon from "./Icon.svelte";
  import OfficialBadge from "./OfficialBadge.svelte";

  type Props = { channel: DmChannel; title: string; subtitle: string };

  const BOTTOM_SLACK = 48;
  const CALL_NOTICES: Record<CallEndReason, string> = {
    left: "L'appel est terminé.",
    unanswered: "Personne n'a répondu à l'appel.",
    declined: "L'appel a été refusé.",
    blocked: "L'appel a été interrompu.",
  };

  let { channel, title, subtitle }: Props = $props();

  type SecretModule = typeof import("../lib/secretDm");

  let secretModule = $state<SecretModule | null>(null);
  let plaintexts = $state<Record<Id, string | null>>({});
  let sealedFiles = $state<Record<Id, import("../lib/e2ee").SecretFile[]>>({});
  let secretInfo = $state<{ status: SecretVaultStatus; changed: Record<Id, boolean> } | null>(null);
  let secretStarting = $state(false);
  const secret = $derived(channel.is_encrypted === true);
  const official = $derived(channel.is_system_dm === true);
  const handle = $derived(channel.is_group || official ? "" : handleOf(channel.recipients.find((user) => user.id !== $app.user?.id)));
  const botPeer = $derived(
    channel.is_group
      ? null
      : (channel.recipients.find((user) => user.id !== $app.user?.id && user.bot === true) ?? null),
  );
  const officialBot = $derived(botPeer?.official === true);
  const personalPlace = $derived(!secret && !official && botPeer === null && channel.saved_notes !== true);
  const officialDown = $derived(
    officialBot &&
      botPeer !== null &&
      $officialStatus.loaded &&
      !$officialStatus.failed &&
      !officialOnline($officialStatus, $app.presences[botPeer.id]),
  );
  let asking = $state<string | null>(null);

  $effect(() => {
    const me = $app.user?.id ?? null;
    if (!officialBot || me === null) {
      return;
    }
    untrack(() => followOfficialBot(me));
  });

  async function askOfficial(command: string): Promise<void> {
    if (asking !== null) {
      return;
    }
    asking = command;
    try {
      const kit = await import("../lib/slashCommands");
      const outcome = await kit.runSlash(dmScope(channel.id), channel.id, command);
      if (outcome.kind === "error" || outcome.kind === "unloaded") {
        pushToast({ title: `${title} n'a pas pu répondre`, body: outcome.message, tone: "info", action: null });
      } else if (outcome.kind === "none") {
        pushToast({ title: "Commande introuvable", body: `${title} ne propose pas ${command} pour le moment.`, tone: "info", action: null });
      }
    } catch {
      pushToast({ title: "Commandes indisponibles hors ligne", body: "Reconnectez-vous puis réessayez.", tone: "info", action: null });
    } finally {
      asking = null;
    }
  }
  const botBlocked = $derived(
    botPeer !== null &&
      $app.relationships.some((entry) => entry.user.id === botPeer.id && entry.kind === "blocked"),
  );
  let blockArmed = $state(false);
  let blocking = $state(false);

  async function blockBot(): Promise<void> {
    if (botPeer === null || blocking) {
      return;
    }
    if (!blockArmed) {
      blockArmed = true;
      return;
    }
    blocking = true;
    await blockFriend(botPeer.id);
    blocking = false;
    blockArmed = false;
  }
  const NOTICE_ACTIONS: Readonly<Record<string, { label: string; section: "devices" | "data" }>> = {
    security: { label: "Appareils et sessions", section: "devices" },
    export: { label: "Confidentialité et données", section: "data" },
  };
  const directPeer = $derived(
    channel.is_group || channel.saved_notes === true
      ? null
      : (channel.recipients.find((user) => user.id !== $app.user?.id)?.id ?? null),
  );

  function shownContent(message: DmMessage): string {
    if (!secret || !message.encrypted) {
      return message.content;
    }
    const opened = plaintexts[message.id];
    if (opened === undefined) {
      return secretInfo !== null && lockedOut(secretInfo.status)
        ? LOCKED_MESSAGE
        : (secretModule?.DECRYPTING ?? "🔒 Déchiffrement…");
    }
    return opened ?? secretModule?.UNREADABLE ?? "🔒 Message illisible.";
  }

  async function sendSecret(content: string, attachmentIds: Id[], options?: SendOptions): Promise<boolean | string> {
    const loaded = secretModule ?? (await import("../lib/secretDm"));
    return loaded.sendSecretMessage(channel, content, options, attachmentIds);
  }

  const secretUploader = $derived(
    secret && secretModule !== null
      ? (file: File, progress: (fraction: number) => void) => secretModule!.startSecretUpload(channel, file, progress)
      : undefined,
  );

  async function startSecret(): Promise<void> {
    if (directPeer === null || secretStarting) {
      return;
    }
    secretStarting = true;
    try {
      const loaded = await import("../lib/secretDm");
      await loaded.startSecretConversation(directPeer);
    } finally {
      secretStarting = false;
    }
  }

  function openBoard(): void {
    whiteboardPanel.set({ channelId: channel.id, dmId: channel.id, guildId: null, title });
  }

  $effect(() => {
    if (!secret || secretModule !== null) {
      return;
    }
    void import("../lib/secretDm").then((loaded) => {
      secretModule = loaded;
    });
  });

  const codeViewTurn = $derived(secret ? `${channel.id} ${$app.gatewayStatus === "online"}` : null);

  $effect(() => {
    if (codeViewTurn !== null) {
      void loadCodeBlockView();
    }
  });

  $effect(() => {
    const loaded = secretModule;
    if (loaded === null) {
      return;
    }
    return loaded.plaintexts.subscribe((value) => {
      plaintexts = value;
    });
  });

  $effect(() => {
    const loaded = secretModule;
    if (loaded === null) {
      return;
    }
    return loaded.secretFiles.subscribe((value) => {
      sealedFiles = value;
    });
  });

  $effect(() => {
    const loaded = secretModule;
    if (loaded === null) {
      return;
    }
    return loaded.secretState.subscribe((value) => {
      secretInfo = { status: value.status, changed: value.changed };
    });
  });

  const secretLock = $derived(
    secret && secretInfo !== null
      ? secretSendBlock(secretInfo.status, secretInfo.changed[channel.id] === true, title)
      : null,
  );

  $effect(() => {
    const loaded = secretModule;
    const listed = [...$app.dmMessages, ...$app.dmPins];
    if (loaded === null || !secret) {
      return;
    }
    void loaded.decryptMessages(channel, listed);
  });

  let viewport = $state<HTMLDivElement | null>(null);
  const empty = $derived($app.dmMessages.length === 0);
  let loadingOlder = $state(false);
  let loadingNewer = $state(false);
  let atBottom = $state(false);
  let bottomTop: number | null = null;
  let positioned = $state(false);
  let windowActive = $state(windowIsActive());
  let lastChannelId: string | null = null;
  let lastMessageId: string | null = null;
  let lastHighlight: string | null = null;

  const selfId = $derived($app.user?.id ?? null);
  const unread = $derived(dmUnreadCount($app, channel.id) > 0);
  const replyTo = $derived($app.dmReplyTo);
  const uploadTarget = $derived<UploadTarget>({ dmId: channel.id });
  const fresh = $derived.by(() => {
    const marker = $app.dmUnreadMarkerId;
    if (marker === null) {
      return [];
    }
    return $app.dmMessages.filter(
      (message) => compareIds(message.id, marker) > 0 && message.author_id !== selfId,
    );
  });
  const firstNewId = $derived($app.dmManualUnreadId ?? fresh[0]?.id ?? null);
  let away = $state(false);
  const activeCall = $derived($app.calls[channel.id] ?? null);
  const paused = $derived($app.voice.suspended === true && $app.voice.channelId === channel.id);
  const inCall = $derived(inDmCall($app, channel.id));
  const sealed = $derived(callSealed($app, channel.id));
  let sealOpen = $state(false);
  const joining = $derived($voiceJoining === channel.id);
  const callBusy = $derived($voiceJoining !== null);
  const notice = $derived(
    $app.callNotice !== null && $app.callNotice.dmId === channel.id && activeCall === null
      ? CALL_NOTICES[$app.callNotice.reason]
      : null,
  );
  let cameraSwitching = $state(false);

  async function videoCall(): Promise<void> {
    if (!inCall) {
      await joinCall(channel.id, true);
      return;
    }
    if (cameraSwitching) {
      return;
    }
    cameraSwitching = true;
    if ($app.cameraOn) {
      await endCamera(true);
    } else {
      await startCamera();
    }
    cameraSwitching = false;
  }

  function replyAuthor(message: DmMessage): string | null {
    return $app.dmMessages.find((entry) => entry.id === message.reply_to)?.author_id ?? null;
  }

  function pingedReply(message: DmMessage): boolean {
    const author = replyAuthor(message);
    return author !== null && (message.mentions ?? []).some((user) => user.id === author);
  }

  function replyPreview(message: DmMessage): { author: string; content: string; badge: string | null } | null {
    const target =
      message.reply_to === null || message.reply_to === undefined
        ? null
        : ($app.dmMessages.find((entry) => entry.id === message.reply_to) ?? null);
    if (target === null) {
      return null;
    }
    return {
      author: displayName(findUser($app, target.author_id), target.author_id),
      content: messageExcerpt($app, target),
      badge: authorBadge($app, target),
    };
  }

  function repliesTo(message: DmMessage): boolean {
    return message.reply_to !== null && message.reply_to !== undefined;
  }

  function measure(): void {
    if (viewport === null) {
      return;
    }
    const remaining = viewport.scrollHeight - viewport.scrollTop - viewport.clientHeight;
    atBottom = remaining < BOTTOM_SLACK;
    away = remaining > viewport.clientHeight;
    if (atBottom) {
      bottomTop = viewport.scrollTop;
    } else if (bottomTop !== null && Math.abs(viewport.scrollTop - bottomTop) > 1) {
      bottomTop = null;
    }
  }

  async function backToPresent(): Promise<void> {
    if ($app.dmNewerAvailable) {
      await showLatestDmMessages();
    }
    await tick();
    scrollToBottom();
  }

  function scrollToBottom(): void {
    if (viewport !== null) {
      viewport.scrollTop = viewport.scrollHeight;
    }
    measure();
  }

  $effect(() => {
    const element = viewport;
    if (element === null) {
      return;
    }
    const growth = new ResizeObserver(() => {
      const held = bottomTop !== null && Math.abs(element.scrollTop - bottomTop) <= 1;
      if (held && positioned && !loadingOlder && !$app.dmNewerAvailable) {
        element.scrollTop = element.scrollHeight;
        measure();
      }
    });
    const observeChildren = (): void => {
      growth.disconnect();
      growth.observe(element);
      for (const child of element.children) {
        growth.observe(child);
      }
    };
    const changes = new MutationObserver(observeChildren);
    observeChildren();
    changes.observe(element, { childList: true });
    return () => {
      changes.disconnect();
      growth.disconnect();
    };
  });

  $effect(() => {
    const list = viewport;
    if (list === null || !empty) {
      return;
    }
    list.tabIndex = 0;
    return () => list.removeAttribute("tabindex");
  });

  async function loadOlder(): Promise<void> {
    if (loadingOlder || viewport === null) {
      return;
    }
    loadingOlder = true;
    const previousHeight = viewport.scrollHeight;
    await loadOlderDmMessages();
    loadingOlder = false;
    requestAnimationFrame(() => {
      if (viewport) {
        viewport.scrollTop += viewport.scrollHeight - previousHeight;
      }
      measure();
    });
  }

  async function loadNewer(): Promise<void> {
    if (loadingNewer) {
      return;
    }
    loadingNewer = true;
    await loadNewerDmMessages();
    await tick();
    loadingNewer = false;
    measure();
  }

  function togglePins(): void {
    if ($app.dmPinsOpen) {
      closeDmPins();
    } else {
      app.update((state) => ({ ...state, dmSearch: closedDmSearch() }));
      void openDmPins();
    }
  }

  let searchQuery = $state("");

  const searchHere = $derived(
    $app.dmSearch.open && ($app.dmSearch.dmId === null || $app.dmSearch.dmId === channel.id),
  );

  function submitSearch(event: SubmitEvent): void {
    event.preventDefault();
    const query = searchQuery.trim();
    if (query === "") {
      return;
    }
    const sort = $app.dmSearch.open ? $app.dmSearch.sort : "relevance";
    void import("../lib/dmSearch").then((loaded) => loaded.runDmSearch(query, sort, channel.id));
  }

  function refreshActivity(): void {
    windowActive = windowIsActive();
  }

  onMount(() => {
    window.addEventListener("focus", refreshActivity);
    window.addEventListener("blur", refreshActivity);
    document.addEventListener("visibilitychange", refreshActivity);
    return () => {
      window.removeEventListener("focus", refreshActivity);
      window.removeEventListener("blur", refreshActivity);
      document.removeEventListener("visibilitychange", refreshActivity);
      setAttention("dm", null, false);
    };
  });

  $effect(() => {
    const channelId = channel.id;
    const count = $app.dmMessages.length;
    const newest = count === 0 ? null : $app.dmMessages[count - 1];
    const highlight = $app.dmHighlightedMessageId;
    const pending = unread;
    const own = selfId;
    if (viewport === null) {
      return;
    }
    if (channelId !== lastChannelId) {
      lastChannelId = channelId;
      lastMessageId = null;
      lastHighlight = null;
      positioned = false;
      atBottom = false;
      bottomTop = null;
    }
    if (highlight !== null && highlight !== lastHighlight) {
      lastHighlight = highlight;
      lastMessageId = newest?.id ?? null;
      positioned = true;
      void tick().then(() => {
        document.getElementById(`message-${highlight}`)?.scrollIntoView({ block: "center" });
        measure();
      });
      return;
    }
    if (highlight === null) {
      lastHighlight = null;
    }
    if (!untrack(() => positioned)) {
      if (newest === null) {
        positioned = !pending;
        void tick().then(measure);
        return;
      }
      positioned = true;
      lastMessageId = newest.id;
      void tick().then(() => {
        const separator = viewport?.querySelector(".separator");
        if (separator) {
          separator.scrollIntoView({ block: "start" });
          measure();
        } else {
          scrollToBottom();
        }
      });
      return;
    }
    const newestId = newest?.id ?? null;
    if (newestId === lastMessageId) {
      return;
    }
    const appended =
      newest !== null && (lastMessageId === null || compareIds(newest.id, lastMessageId) > 0);
    const follow =
      appended &&
      !untrack(() => loadingNewer) &&
      (untrack(() => atBottom) || newest?.author_id === own);
    lastMessageId = newestId;
    void tick().then(follow ? scrollToBottom : measure);
  });

  $effect(() => {
    const channelId = channel.id;
    const attentive = positioned && atBottom && windowActive && !$app.dmNewerAvailable;
    setAttention("dm", channelId, attentive);
    if (attentive && unread) {
      acknowledgeDm();
    }
  });
</script>

{#snippet wholeRow(message: DmMessage, interactive: boolean)}
  {@const author = findUser($app, message.author_id)}
  {@const own = message.author_id === selfId}
  {@const reply = replyPreview(message)}
  {@const fromSystem = author?.system === true || (official && !own)}
  {@const noticeAction = message.system_notice_kind === undefined ? undefined : NOTICE_ACTIONS[message.system_notice_kind]}
  {@const card = official ? message.system_card : undefined}
  {@const sealed = secret && message.encrypted ? (sealedFiles[message.id] ?? []) : []}
  {@const opaque = secret && (message.attachments ?? []).some((file) => file.encrypted === true)}
  {@const transient = message.app?.ephemeral === true}
  {#snippet usedBy()}
    {#await import("./InteractionCaption.svelte") then loaded}
      <loaded.default {message} />
    {:catch}
      <span class="sr-only">Module indisponible hors ligne.</span>
    {/await}
  {/snippet}
  {#snippet noticeButton()}
    {#if message.app !== undefined}
      {#await import("./AppMessageParts.svelte") then loaded}
        <loaded.default message={{ id: message.id, channel_id: message.dm_id, author_id: message.author_id, app: message.app }} />
      {:catch}
        <p class="ui-hint lazy-offline" role="status" data-testid="lazy-offline">Contenu de l'application indisponible hors ligne : reconnectez-vous puis réessayez.</p>
      {/await}
    {/if}
    {#if card !== undefined}
      {#await import("./SystemNoticeCard.svelte") then loaded}
        <loaded.default {card} messageId={message.id} />
      {:catch}
        <span class="sr-only">Module indisponible hors ligne.</span>
      {/await}
    {/if}
    {#if opaque}
      {#await import("./SecretAttachments.svelte") then loaded}
        <loaded.default {channel} messageId={message.id} files={sealed} attachments={message.attachments ?? []} />
      {:catch}
        <p class="ui-hint lazy-offline" role="status" data-testid="lazy-offline">Fichiers chiffrés indisponibles hors ligne : reconnectez-vous puis réessayez.</p>
      {/await}
    {/if}
    {#if noticeAction !== undefined}
      <button
        type="button"
        class="notice-action"
        data-testid="system-notice-action"
        onclick={() => uiIntent.set({ kind: "account", section: noticeAction.section })}
      >
        <Icon name="shield-check" size={14} />{noticeAction.label}
      </button>
    {/if}
  {/snippet}
  <RichMessage
    id={message.id}
    content={shownContent(message)}
    edited={message.edited}
    pinned={message.pinned === true}
    reactions={message.reactions ?? []}
    attachments={opaque ? [] : (message.attachments ?? [])}
    authorId={message.author_id}
    authorName={displayName(author, message.author_id)}
    avatarUrl={author?.avatar_url ?? null}
    decoration={chatDecoration(author?.cosmetics, $profileLook, message.author_id === $app.user?.id, $profileFrozen)}
    nameLook={nameLook(shownCosmetics(author?.cosmetics, $profileLook, message.author_id === $app.user?.id), $appearance.theme, false)}
    tag={shownCosmetics(author?.cosmetics, $profileLook, message.author_id === $app.user?.id)?.tag ?? null}
    reactionEmojis={usableEmojis($app.emojis, $app.guilds, null)}
    accent={accentColor(message.author_id)}
    context={mentionContext($app, message)}
    {reply}
    replyMissing={repliesTo(message) && reply === null}
    highlighted={interactive && message.id === $app.dmHighlightedMessageId}
    replyPinged={reply !== null && pingedReply(message)}
    pinged={!own && reply !== null && pingedReply(message) && replyAuthor(message) === selfId}
    stickers={message.stickers ?? []}
    forwarded={message.forwarded ?? null}
    place={interactive && !secret && !transient ? { dmId: message.dm_id } : null}
    {secret}
    canReact={!official && !transient}
    canReply={interactive && !official && !transient}
    canPin={!official && !transient}
    canEdit={interactive && own && !secret && !official}
    canDelete={interactive && (own || (selfId !== null && launcherOf(message) === selfId)) && !official}
    official={fromSystem}
    officialBot={author?.official === true}
    badge={unencryptedInSecret(message, secret) ? UNENCRYPTED_BADGE : authorBadge($app, message)}
    lead={launcherOf(message) === null ? undefined : usedBy}
    extra={noticeAction === undefined && card === undefined && !opaque && message.app === undefined ? undefined : noticeButton}
    onreact={(emoji, burst) => void toggleDmReaction(message.id, emoji, burst)}
    onreply={() => setDmReplyTarget(message)}
    onpin={() => void toggleDmPin(message.id)}
    onedit={(content) => reviseDirectMessage(message.id, content)}
    ondraft={() => editableContent($app, message)}
    ondelete={() => void removeDirectMessage(message.id)}
    onauthor={(event) => openProfile(message.author_id, event.clientX, event.clientY, undefined, event.currentTarget as Element | null)}
    oncontext={interactive
      ? (event) => openContextMenu(event, { kind: "message", messageId: message.id, dm: true })
      : undefined}
    onauthorcontext={interactive
      ? (event) => openContextMenu(event, { kind: "member", userId: message.author_id })
      : undefined}
    onjumpreply={() => {
      if (message.reply_to) {
        void jumpToDmMessage(message.reply_to);
      }
    }}
    onreactors={(emoji, burst) => fetchDmReactors(message.id, emoji, burst)}
    onrefresh={() => refreshDmAttachments(message.id)}
    onchannel={(channelId) => void openChannelLink(channelId)}
    onmention={(userId, event) => openProfile(userId, event.clientX, event.clientY, undefined, event.target as Element | null)}
    editSignal={interactive && $app.editRequest?.messageId === message.id ? $app.editRequest.nonce : 0}
    poll={message.poll ?? null}
    embeds={message.embeds}
    embedsSuppressed={message.embeds_suppressed === true}
    linkPreviews={$app.showEmbeds}
    onsuppress={interactive && own ? () => void hideEmbeds(message.id) : undefined}
    canVote={interactive}
    onvote={(answerIds: number[]) =>
      import("../lib/collections").then((loaded) =>
        loaded.castVote({ kind: "dm", dmId: message.dm_id }, message.id, answerIds),
      )}
    saved={savedKey($app, message.id, null) !== null}
    savedFiles={(message.attachments ?? [])
      .filter((file) => savedKey($app, message.id, file.id) !== null)
      .map((file) => file.id)}
    onsave={interactive
      ? (attachmentId: string | null) =>
          void import("../lib/collections").then((loaded) =>
            loaded.toggleSaved({ dmId: message.dm_id }, message.id, attachmentId),
          )
      : undefined}
    oneditstart={settleEditRequest}
    silent={message.silent === true}
    expiresAt={message.expires_at ?? null}
    reminderAt={pendingReminder($app, message.id)}
    onremind={interactive
      ? () => reminderModal.set({ kind: "dm", dmId: message.dm_id, messageId: message.id })
      : undefined}
  />
{/snippet}

{#snippet row(message: DmMessage, interactive: boolean)}
  {#if message.author_id !== selfId && hushed($app, message)}
    <IgnoredMessage>{@render wholeRow(message, interactive)}</IgnoredMessage>
  {:else}
    {@render wholeRow(message, interactive)}
  {/if}
{/snippet}

<header
  class="conversation-header ui-glass"
  class:fixed-name={official || officialBot}
  use:headerFit={`${channel.id}|${secret}|${subtitle !== ""}`}
>
  <span class="sigil" class:secret aria-hidden="true"><Icon name={secret ? "lock" : channel.saved_notes ? "notebook" : channel.is_group ? "users" : "at"} size={20} /></span>
  {#if directPeer !== null && !official}
    {@const peer = directPeer}
    <h2>
      <button
        type="button"
        class="peer-name"
        title={`Voir le profil de ${title}`}
        data-testid="dm-header-profile"
        onclick={() => openFullProfile(peer)}
      >
        {title}
      </button>
    </h2>
  {:else}
    <h2>{title}</h2>
  {/if}
  {#if official}
    <OfficialBadge tight />
  {:else if officialBot}
    <OfficialBadge kind="bot" tight />
  {/if}
  {#if secret}
    <span class="secret-tag" data-testid="dm-secret-tag"><Icon name="lock" size={12} />Secrète</span>
  {/if}
  <span class="muted">{subtitle}</span>
  {#if !secret}
  <form class="search search-box" role="search" onsubmit={submitSearch}>
    <input
      type="search"
      bind:value={searchQuery}
      maxlength="256"
      placeholder="Rechercher"
      aria-label={`Rechercher dans la conversation ${title}`}
      aria-keyshortcuts="Control+F"
      data-testid="dm-search-input"
    />
    <button type="submit" title="Rechercher" disabled={searchQuery.trim() === ""}>
      <Icon name="search" size={16} />
      <span class="sr-only">Rechercher</span>
    </button>
  </form>
  {/if}
  {#if channel.is_group}
    <button
      type="button"
      class="icon-button header-button"
      title="Gérer le groupe"
      aria-label={`Gérer le groupe ${title}`}
      data-testid="dm-group-settings"
      onclick={() => groupModal.set(channel.id)}
    >
      <Icon name="settings" size={18} />
    </button>
  {/if}
  {#if directPeer !== null && !secret && !official && botPeer === null}
    <button
      type="button"
      class="icon-button header-button"
      class:pending={secretStarting}
      title="Conversation secrète chiffrée de bout en bout"
      aria-label={`Démarrer une conversation secrète avec ${title}`}
      data-testid="dm-start-secret"
      disabled={secretStarting}
      onclick={() => void startSecret()}
    >
      <Icon name="lock" size={18} />
    </button>
  {/if}
  {#if !secret && !official && botPeer === null}
    <button
      type="button"
      class="icon-button header-button"
      title="Tableau blanc collaboratif"
      aria-label={`Ouvrir le tableau blanc avec ${title}`}
      data-testid="dm-whiteboard"
      onclick={openBoard}
    >
      <Icon name="pencil" size={18} />
    </button>
  {/if}
  {#if channel.saved_notes}
    <span class="notes-hint" data-testid="saved-notes-hint">Visible uniquement par vous, sur tous vos appareils</span>
  {:else if official}
    <span class="notes-hint" data-testid="system-dm-hint">Fil officiel de l'instance, en lecture seule</span>
  {:else if secret}
    <span class="notes-hint">Sans appel : textes et fichiers chiffrés sur votre appareil</span>
  {:else if botPeer !== null}
    {#if officialBot}
      <button
        type="button"
        class="header-button text-button"
        title={`Toutes les commandes de ${title} (/help)`}
        aria-label={`Aide de ${title}`}
        data-testid="official-help"
        disabled={asking !== null}
        onclick={() => void askOfficial("/help")}
      >
        <Icon name="help" size={16} /><span class="text-label">Aide</span>
      </button>
    {/if}
  {:else if inCall}
    <button
      type="button"
      class="icon-button header-button hangup"
      title="Quitter l'appel"
      aria-label="Quitter l'appel"
      data-testid="dm-hangup"
      onclick={disconnectVoice}
    >
      <Icon name="phone-off" size={18} />
    </button>
  {:else}
    <button
      type="button"
      class="icon-button header-button"
      class:pending={joining}
      title={paused
        ? "Appel suspendu : vous reviendrez automatiquement"
        : `${activeCall === null ? "Appeler (voix)" : "Rejoindre l'appel"} · ${sealed ? "chiffré (expérimental)" : "non chiffré"}`}
      aria-label={paused ? "Appel suspendu" : activeCall === null ? `Appeler ${title}` : `Rejoindre l'appel avec ${title}`}
      data-testid="dm-call"
      disabled={callBusy || paused}
      onclick={() => void joinCall(channel.id, false)}
    >
      <Icon name="phone" size={18} />
    </button>
  {/if}
  {#if !channel.saved_notes && !secret && !official && botPeer === null}
  <button
    type="button"
    class="icon-button header-button"
    class:sealed={channel.call_encrypted === true}
    title={`Appels de cette conversation : ${channel.call_encrypted ? "chiffrés (expérimental)" : "non chiffrés"}`}
    aria-label={`Chiffrement des appels avec ${title} : ${channel.call_encrypted ? "chiffrés, expérimental" : "non chiffrés"}`}
    aria-haspopup="dialog"
    data-testid="dm-call-seal"
    onclick={() => (sealOpen = true)}
  >
    <Icon name="shield" size={18} duo={channel.call_encrypted === true} />
  </button>
  <button
    type="button"
    class="icon-button header-button"
    title={inCall ? ($app.cameraOn ? "Couper la caméra" : "Activer la caméra") : "Appel vidéo"}
    aria-label={inCall
      ? $app.cameraOn
        ? "Couper la caméra"
        : "Activer la caméra"
      : `Appel vidéo avec ${title}`}
    aria-pressed={inCall ? $app.cameraOn : undefined}
    data-testid="dm-video-call"
    disabled={callBusy || cameraSwitching}
    onclick={() => void videoCall()}
  >
    <Icon name="camera" size={18} />
  </button>
  {/if}
  <button
    type="button"
    class="icon-button header-button"
    title="Messages épinglés"
    aria-label="Messages épinglés"
    aria-pressed={$app.dmPinsOpen}
    onclick={togglePins}
  >
    <Icon name="pin" size={18} />
  </button>
  <span class="plugin-slot" data-plugin-slot="toolbar"></span>
  <InboxButton />
</header>

{#if sealOpen}
  {#await import("./CallSealDialog.svelte") then loaded}
    <loaded.default dmId={channel.id} onclose={() => (sealOpen = false)} />
  {:catch}
    <p class="ui-alert danger" role="alert">
      Ce choix n'a pas pu être chargé : vérifiez la connexion au serveur.
      <button type="button" class="button-quiet ui-compact" onclick={() => (sealOpen = false)}>Fermer</button>
    </p>
  {/await}
{/if}

{#if inCall}
  <StreamViewer call={channel.id} />
{:else if activeCall !== null && !paused}
  <CallBanner call={activeCall} {title} />
{:else if notice !== null}
  <p class="call-notice" role="status" data-testid="call-notice">
    <Icon name="phone-off" size={14} />
    <span>{notice}</span>
    <button
      type="button"
      class="icon-button dismiss"
      title="Masquer"
      aria-label="Masquer l'avis d'appel"
      onclick={dismissCallNotice}
    >
      <Icon name="close" size={14} />
    </button>
  </p>
{/if}

{#if secret}
  {#await import("./SecretPanel.svelte") then loaded}
    {@const Panel = loaded.default}
    <Panel {channel} {title} />
  {:catch}
    <p class="ui-hint lazy-offline" role="status" data-testid="lazy-offline">Panneau de chiffrement indisponible hors ligne : reconnectez-vous puis réessayez.</p>
  {/await}
{/if}

<div class="body" data-rcord-protected={secret ? "secret" : undefined}>
  <div class="conversation">
    {#if unread || firstNewId !== null}
      <div class="unread-bar" role="status">
        <span class="unread-text">
          <Icon name="arrow-down" size={14} />
          <span>
            {fresh.length > 1
              ? `${fresh.length} nouveaux messages`
              : fresh.length === 1
                ? "1 nouveau message"
                : "Nouveaux messages non lus"}
          </span>
        </span>
        <button type="button" onclick={() => void markDmRead()}>
          <Icon name="check" size={14} />
          <span>Marquer comme lu</span>
        </button>
      </div>
    {/if}

    <div
      class="messages"
      role="log"
      aria-live="polite"
      aria-relevant="additions"
      aria-label={`Messages de la conversation ${title}`}
      bind:this={viewport}
      onscroll={measure}
    >
      {#if $app.dmMessages.length > 0 && !$app.dmHistoryComplete}
        <button type="button" class="button-quiet older" disabled={loadingOlder} onclick={() => void loadOlder()}>
          {loadingOlder ? "Chargement…" : "Charger les messages précédents"}
        </button>
      {/if}
      {#each $app.dmMessages as message (message.id)}
        {#if message.id === firstNewId}
          <div class="separator" role="separator" aria-label="Nouveaux messages">
            <span>NOUVEAUX MESSAGES</span>
          </div>
        {/if}
        {#if message.group_event === "leave"}
          <p class="group-event" data-testid="dm-group-leave" data-message-id={message.id}>
            <Icon name="logout" size={14} />
            <span class="group-event-text"><strong>{message.content}</strong> a quitté le groupe.</span>
            <time class="group-event-time">{formatTime(message.id)}</time>
          </p>
        {:else}
          {@render row(message, true)}
        {/if}
      {:else}
        <div class="start">
          <span class="start-mark" aria-hidden="true"><Icon name={channel.saved_notes ? "notebook" : channel.is_group ? "users" : "at"} size={28} /></span>
          <p class="start-title">{title}</p>
          {#if channel.saved_notes}
            <p class="start-note">Votre bloc-notes privé : textes, liens, blocs de code et fichiers, synchronisés sur tous vos appareils et cherchables.</p>
          {:else if secret}
            <p class="start-note">Conversation secrète avec {title} : chaque message et chaque fichier est chiffré sur votre appareil avant l'envoi ; le serveur ne conserve que des données illisibles, absentes de la recherche.</p>
          {:else}
            <p class="start-note" data-testid="dm-start">C'est le début de votre conversation avec {title}{handle === "" ? "" : ` (${handle})`}.</p>
          {/if}
        </div>
      {/each}
      {#if $app.dmNewerAvailable}
        <div class="newer">
          <button type="button" class="button-quiet" disabled={loadingNewer} onclick={() => void loadNewer()}>
            {loadingNewer ? "Chargement…" : "Charger les messages suivants"}
          </button>
          <button type="button" class="button-primary" onclick={() => void showLatestDmMessages()}>
            Revenir aux messages récents
          </button>
        </div>
      {/if}
      <PendingMessages kind="dm" conversationId={channel.id} />
    </div>
    {#if away || $app.dmNewerAvailable}
      <button type="button" class="present" data-testid="jump-present" onclick={() => void backToPresent()}>
        Revenir au présent<Icon name="arrow-down" size={14} />
      </button>
    {/if}

    <TypingBar conversationId={channel.id} />

    {#if replyTo}
      <div class="replying" role="status">
        <span class="reply-mark" aria-hidden="true"><Icon name="reply" size={14} /></span>
        <span class="reply-text">
          Réponse à
          <strong>{displayName(findUser($app, replyTo.author_id), replyTo.author_id)}</strong>
          <span class="excerpt">{messageExcerpt($app, replyTo, 90)}</span>
        </span>
        {#if replyTo.author_id !== $app.user?.id}
          <button
            type="button"
            class="reply-ping"
            class:on={$app.replyPing}
            aria-pressed={$app.replyPing}
            title={$app.replyPing
              ? "Mention activée : l'auteur sera notifié. Cliquer pour la désactiver."
              : "Mention désactivée : l'auteur ne sera pas notifié. Cliquer pour l'activer."}
            data-testid="reply-ping"
            onclick={() => setReplyPing(!$app.replyPing)}
          >
            @{$app.replyPing ? "ON" : "OFF"}
          </button>
        {/if}
        <button
          type="button"
          class="icon-button dismiss"
          title="Annuler la réponse"
          aria-label="Annuler la réponse"
          onclick={() => setDmReplyTarget(null)}
        >
          <Icon name="close" size={14} />
        </button>
      </div>
    {/if}
    {#if secretLock !== null}
      <p class="official-readonly secret-locked" role="status" data-testid="secret-send-locked">
        <Icon name="lock" size={16} />
        {secretLock}
      </p>
    {/if}
    {#if officialDown}
      <p class="official-readonly official-down" role="status" data-testid="official-bot-offline">
        <Icon name="hourglass" size={16} />
        <span class="bot-opened-text">
          {title} n'est pas joignable pour le moment : ses commandes et ses réponses reprendront dès son retour, sans
          recharger la page.
        </span>
      </p>
    {/if}
    {#if botPeer !== null && !officialBot}
      <div class="official-readonly bot-opened" role="note" data-testid="bot-dm-notice">
        <Icon name="bot" size={16} />
        <span class="bot-opened-text">
          Conversation ouverte par l'application « {displayName(botPeer, botPeer.id)} ». Vous ne pouvez pas lui
          répondre ici.
        </span>
        {#if botBlocked}
          <span class="bot-blocked" data-testid="bot-dm-blocked">Application bloquée</span>
        {:else}
          <button
            type="button"
            class="bot-block"
            class:armed={blockArmed}
            data-testid="bot-dm-block"
            disabled={blocking}
            onclick={() => void blockBot()}
            onblur={() => (blockArmed = false)}
          >
            {blockArmed ? "Confirmer le blocage" : "Bloquer l'application"}
          </button>
        {/if}
      </div>
    {/if}
    {#if official}
      <p class="official-readonly" role="note" data-testid="system-dm-readonly">
        <Icon name="shield-check" size={16} />
        Fil officiel de l'instance : vous ne pouvez pas y répondre. Les alertes de sécurité y arrivent toujours.
      </p>
    {/if}
    <Composer
      disabled={official || secretLock !== null || (botPeer !== null && !officialBot)}
      placeholder={official
        ? "Fil officiel en lecture seule"
        : officialBot
          ? `Écrire à ${title} ou taper « / »`
        : botPeer !== null
          ? "Réponse impossible à une application"
          : secretLock !== null
          ? "Envoi suspendu dans cette conversation secrète"
          : `Envoyer un message à ${title}`}
      label="Message privé"
      commandGuild={officialBot || personalPlace ? dmScope(channel.id) : null}
      commandChannel={officialBot || personalPlace ? channel.id : null}
      directory={dmMentionDirectory($app)}
      {uploadTarget}
      canAttach={!secret || secretUploader !== undefined}
      uploader={secretUploader}
      onsend={secret ? sendSecret : postDirectMessage}
      onpoll={secret ? undefined : (draft: PollDraft) => postPoll({ kind: "dm", dmId: channel.id }, draft)}
      onactivity={channel.saved_notes === true || secret || official || botPeer !== null
        ? undefined
        : () => activityLauncher.set(composerPlace($app, channel.id, null, title))}
      ontyping={notifyDmTyping}
      onedit={secret ? undefined : () => editLastMessage("dm")}
      draftKey={secret ? "" : undefined}
      discreet={secret}
      dropTarget={!official}
      dropPlace={title}
      onsticker={secret || official
        ? undefined
        : (stickerId: string) =>
            import("../lib/chatActions").then(async (kit) => {
              const issue = await kit.sendSticker({ dmId: channel.id }, stickerId);
              if (issue !== null) {
                app.update((state) => ({ ...state, error: issue }));
              }
              return issue === null;
            })}
      onschedule={secret || official || botPeer !== null
        ? undefined
        : (content: string, attachmentIds: string[], options: SendOptions, sendAt: number) =>
            import("../lib/scheduled")
              .then((kit) => kit.scheduleDraft("dm", content, attachmentIds, options, sendAt))
              .catch(() => "Programmation indisponible hors ligne : reconnectez-vous puis réessayez.")}
      schedulePlace={secret || official || botPeer !== null ? null : { id: channel.id, label: title }}
    />
  </div>

  {#if searchHere}
    <div class="drawer ui-glass">
      {#await import("./DmSearchResults.svelte") then loaded}
        {@const Results = loaded.default}
        <Results />
      {:catch}
        <p class="ui-hint lazy-offline" role="status" data-testid="lazy-offline">Recherche indisponible hors ligne : reconnectez-vous puis réessayez.</p>
      {/await}
    </div>
  {:else if $app.dmPinsOpen}
    <aside class="drawer ui-glass" aria-label="Messages épinglés">
      <header>
        <span class="drawer-mark" aria-hidden="true"><Icon name="pin" size={16} /></span>
        <h3>Messages épinglés</h3>
        <button
          type="button"
          class="icon-button close"
          title="Fermer"
          aria-label="Fermer les messages épinglés"
          onclick={closeDmPins}
        >
          <Icon name="close" size={16} />
        </button>
      </header>
      <ul class="results">
        {#each $app.dmPins as message (message.id)}
          <li>
            <div class="result-meta">
              <span class="origin"><Icon name="pin" size={12} />épinglé</span>
              <button type="button" class="jump" onclick={() => void jumpToDmMessage(message.id)}>
                Aller au message
              </button>
            </div>
            {@render row(message, false)}
          </li>
        {:else}
          <li class="empty-pins">Aucun message épinglé dans cette conversation.</li>
        {/each}
      </ul>
    </aside>
  {/if}
</div>

<style>
  .plugin-slot {
    display: contents;
  }
  .conversation-header {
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
  .sigil {
    display: inline-flex;
    flex: none;
    color: var(--text-faint);
  }
  .sigil.secret {
    color: var(--rcord-success, #22c55e);
  }
  .secret-tag {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 4px;
    padding: 1px 8px;
    border-radius: 999px;
    color: color-mix(in srgb, var(--rcord-text-success, #22c55e) 60%, var(--rcord-text-strong));
    background: color-mix(in srgb, var(--rcord-success, #22c55e) 12%, transparent);
    font-size: 0.75rem;
    font-weight: 700;
  }
  h2 {
    min-width: 0;
    margin: 0;
    overflow: hidden;
    color: var(--text-strong);
    font-size: 1rem;
    font-weight: 700;
    letter-spacing: -0.01em;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .conversation-header .search-box {
    min-width: 160px;
  }
  .conversation-header h2 {
    min-width: 4.5rem;
  }
  .conversation-header:global(.narrow) {
    flex-wrap: wrap;
    row-gap: 4px;
    padding-block: 6px;
  }
  .conversation-header:global(.narrow) .muted {
    flex-basis: 0;
  }
  .conversation-header:global(.narrow) .search-box {
    order: 10;
    flex: 1 0 100%;
  }
  .muted {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    color: var(--text-faint);
    font-size: 0.75rem;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .header-button[aria-pressed="true"] {
    background-color: var(--bg-accent-soft);
    color: var(--text-accent);
  }
  .header-button.hangup {
    color: var(--text-danger);
  }
  .header-button.sealed {
    color: var(--text-accent);
  }
  .header-button.pending {
    color: var(--text-accent);
  }
  .text-button {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 6px;
    height: 32px;
    padding: 0 10px;
    border: 1px solid var(--rcord-border-muted);
    border-radius: 4px;
    background-color: transparent;
    color: var(--rcord-text-normal);
    font: inherit;
    font-size: 0.8125rem;
    font-weight: 600;
    white-space: nowrap;
    cursor: pointer;
    transition: background-color 120ms cubic-bezier(0.2, 0, 0, 1);
  }
  .text-button:hover:not(:disabled) {
    background-color: var(--rcord-bg-modifier-hover, var(--bg-selected));
  }
  .text-button:focus-visible {
    outline: 2px solid var(--rcord-focus-ring, var(--rcord-accent));
    outline-offset: 2px;
  }
  .text-button:disabled {
    cursor: progress;
    opacity: 0.6;
  }
  .official-down {
    border-color: var(--rcord-border-muted);
    color: var(--rcord-text-normal);
  }
  .official-readonly {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0 16px 6px;
    padding: 8px 12px;
    border: 1px solid color-mix(in srgb, var(--rcord-brand, #6366f1) 45%, transparent);
    border-radius: var(--rcord-radius-md, 8px);
    background-color: var(--rcord-bg-accent-faint, rgba(99, 102, 241, 0.08));
    color: var(--rcord-text-muted, var(--text-muted));
    font-size: 0.8125rem;
  }
  .bot-opened-text {
    flex: 1;
    min-width: 0;
  }
  .bot-block {
    flex-shrink: 0;
    padding: 4px 10px;
    border: 1px solid var(--text-danger);
    border-radius: var(--rcord-radius-sm, 6px);
    background: transparent;
    color: var(--text-danger);
    font: inherit;
    font-weight: 600;
    cursor: pointer;
    transition: background-color 120ms cubic-bezier(0.2, 0, 0, 1);
  }
  .bot-block:hover,
  .bot-block.armed {
    background-color: var(--bg-danger-soft);
  }
  .bot-block:focus-visible {
    outline: 2px solid var(--rcord-focus-ring);
    outline-offset: 2px;
  }
  .bot-block:disabled {
    opacity: 0.6;
    cursor: default;
  }
  .bot-blocked {
    flex-shrink: 0;
    color: var(--text-muted);
    font-weight: 600;
  }
  @media (max-width: 767px) {
    .bot-opened {
      flex-wrap: wrap;
    }
    .bot-block {
      min-height: 44px;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .bot-block {
      transition: none;
    }
  }
  .notice-action {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    margin-top: 8px;
    padding: 5px 12px;
    border: 0;
    border-radius: var(--rcord-radius-sm, 6px);
    background-image: var(--rcord-brand-gradient, linear-gradient(135deg, #4f46e5, #7c3aed));
    color: #fff;
    font-weight: 600;
    cursor: pointer;
  }
  .notes-hint {
    color: var(--text-faint);
    font-size: 0.75rem;
    white-space: nowrap;
  }
  .peer-name {
    display: block;
    max-width: 100%;
    overflow: hidden;
    padding: 0;
    text-overflow: ellipsis;
    white-space: nowrap;
    border: 0;
    background: transparent;
    color: inherit;
    font: inherit;
    cursor: pointer;
  }
  .peer-name:hover {
    text-decoration: underline;
  }
  .call-notice {
    display: flex;
    flex: none;
    align-items: center;
    gap: 8px;
    margin: 8px 12px 0;
    padding: 4px 6px 4px 12px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    background-color: var(--bg-secondary);
    color: var(--text-muted);
    font-size: 0.8125rem;
  }
  .call-notice span {
    flex: 1;
    min-width: 0;
  }
  .body {
    display: flex;
    flex: 1;
    min-height: 0;
  }
  .conversation {
    position: relative;
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }
  .present {
    position: absolute;
    bottom: 14px;
    left: 50%;
    z-index: 3;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 6px 14px;
    border: 0;
    border-radius: var(--radius-pill);
    background-color: var(--rcord-accent);
    color: var(--text-on-accent);
    font: inherit;
    font-size: 0.8125rem;
    font-weight: 600;
    box-shadow: var(--shadow-md);
    transform: translateX(-50%);
    cursor: pointer;
  }
  .present:hover {
    filter: brightness(1.08);
  }
  .reply-ping {
    flex: none;
    padding: 2px 8px;
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-pill);
    background-color: transparent;
    color: var(--text-faint);
    font: inherit;
    font-size: 0.6875rem;
    font-weight: 700;
    cursor: pointer;
  }
  .reply-ping.on {
    border-color: var(--brand);
    color: var(--text-accent);
  }
  .messages {
    flex: 1;
    min-height: 0;
    padding: 12px 0 10px;
    overflow-y: auto;
  }
  .start {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 6px;
    margin: 12px 20px 14px;
    padding-bottom: 16px;
    border-bottom: 1px solid var(--border-subtle);
  }
  .start-mark {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 3.5rem;
    height: 3.5rem;
    margin-bottom: 4px;
    border-radius: 50%;
    background-color: var(--bg-selected);
    color: var(--text-strong);
  }
  .start-title,
  .start-note {
    margin: 0;
  }
  .start-title {
    color: var(--text-strong);
    font-size: 1.375rem;
    font-weight: 800;
    letter-spacing: -0.02em;
    overflow-wrap: anywhere;
  }
  .start-note {
    color: var(--text-faint);
    font-size: 0.8125rem;
  }
  .unread-bar {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    margin: 8px 12px 0;
    padding: 5px 6px 5px 12px;
    border-radius: var(--radius-lg);
    background-color: var(--accent);
    background-image: var(--accent-gradient);
    color: var(--text-on-accent);
    font-size: 0.8125rem;
    font-weight: 600;
    box-shadow: var(--shadow-sm);
  }
  .unread-text {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }
  .unread-bar button {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 5px;
    padding: 4px 10px;
    border: 1px solid transparent;
    border-radius: var(--radius-md);
    background-color: var(--scrim-soft);
    color: var(--text-on-accent);
    font-size: 0.75rem;
    font-weight: 600;
    cursor: pointer;
  }
  .unread-bar button:hover {
    border-color: var(--border-on-accent);
  }
  .group-event {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    margin: 2px 0;
    padding: 4px 20px 4px 28px;
    color: var(--text-muted);
    font-size: 0.8125rem;
  }
  .group-event :global(svg) {
    flex: none;
    color: var(--text-danger);
  }
  .group-event-text {
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .group-event-text strong {
    color: var(--text-strong);
    font-weight: 600;
  }
  .group-event-time {
    flex: none;
    color: var(--text-faint);
    font-size: 0.6875rem;
    font-variant-numeric: tabular-nums;
  }
  .separator {
    display: flex;
    align-items: center;
    gap: 10px;
    margin: 10px 20px;
    color: var(--text-danger);
    font-size: 0.6875rem;
    font-weight: 700;
    letter-spacing: 0.04em;
  }
  .separator::before,
  .separator::after {
    flex: 1;
    height: 1px;
    background-color: var(--danger-line);
    content: "";
  }
  .separator span {
    padding: 2px 9px;
    border-radius: var(--radius-pill);
    background-color: var(--bg-danger-soft);
  }
  .older {
    display: flex;
    margin: 4px auto 12px;
  }
  .newer {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 8px;
    margin: 10px 16px 4px;
  }
  .replying {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0 16px 6px;
    padding: 4px 6px 4px 10px;
    border: 1px solid var(--border-subtle);
    border-left: 3px solid var(--brand);
    border-radius: var(--radius-md);
    background-color: var(--bg-secondary);
    color: var(--text-muted);
    font-size: 0.75rem;
  }
  .reply-mark {
    display: inline-flex;
    flex: none;
    color: var(--text-accent);
  }
  .reply-text {
    display: flex;
    flex: 1;
    gap: 6px;
    min-width: 0;
  }
  .excerpt {
    overflow: hidden;
    color: var(--text-faint);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .dismiss {
    width: 1.625rem;
    height: 1.625rem;
    border-radius: 50%;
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
  h3 {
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
  .results li.empty-pins {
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
  button:disabled {
    opacity: 0.45;
    cursor: default;
  }
  @media (max-width: 767px) {
    .conversation-header {
      min-height: 0;
      margin: 6px 8px 0;
      padding: 4px 6px 4px 12px;
    }
    .header-button,
    .close,
    .dismiss {
      width: 44px;
      height: 44px;
    }
    .text-button {
      width: 44px;
      padding: 0;
      justify-content: center;
    }
    .text-label {
      position: absolute;
      width: 1px;
      height: 1px;
      overflow: hidden;
      clip: rect(0 0 0 0);
      white-space: nowrap;
    }
    .muted {
      display: none;
    }
    .conversation-header h2 {
      flex: 0 1 auto;
    }
    .conversation-header.fixed-name h2 {
      flex: 0 0 auto;
      max-width: 40%;
    }
    .conversation-header .search-box {
      flex: 1 1 120px;
    }
    .unread-bar,
    .call-notice {
      margin: 6px 8px 0;
    }
    .replying {
      margin-right: 8px;
      margin-left: 8px;
    }
    .start,
    .separator {
      margin-right: 12px;
      margin-left: 12px;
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
    .body {
      position: relative;
    }
  }
</style>
