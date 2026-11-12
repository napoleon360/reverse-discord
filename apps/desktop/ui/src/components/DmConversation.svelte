<script lang="ts">
  import { onMount, tick, untrack } from "svelte";
  import type { DmChannel, DmMessage, UploadTarget } from "../lib/api";
  import { accentColor, compareIds, displayName } from "../lib/format";
  import { windowIsActive } from "../lib/notify";
  import {
    acknowledgeDm,
    app,
    closeDmPins,
    dmMentionDirectory,
    dmUnreadCount,
    editableContent,
    fetchDmReactors,
    findUser,
    jumpToDmMessage,
    loadNewerDmMessages,
    loadOlderDmMessages,
    markDmRead,
    mentionContext,
    messageExcerpt,
    notifyDmTyping,
    openChannelLink,
    openDmPins,
    openProfile,
    postDirectMessage,
    refreshDmAttachments,
    removeDirectMessage,
    reviseDirectMessage,
    editLastMessage,
    setAttention,
    setDmReplyTarget,
    settleEditRequest,
    showLatestDmMessages,
    toggleDmPin,
    toggleDmReaction,
  } from "../lib/store";
  import Composer from "./Composer.svelte";
  import PendingMessages from "./PendingMessages.svelte";
  import RichMessage from "./RichMessage.svelte";
  import TypingBar from "./TypingBar.svelte";

  type Props = { channel: DmChannel; title: string; subtitle: string };

  const BOTTOM_SLACK = 48;

  let { channel, title, subtitle }: Props = $props();

  let viewport = $state<HTMLDivElement | undefined>(undefined);
  let loadingOlder = $state(false);
  let loadingNewer = $state(false);
  let atBottom = $state(false);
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
  const firstNewId = $derived(fresh[0]?.id ?? null);

  function replyPreview(message: DmMessage): { author: string; content: string } | null {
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
    };
  }

  function repliesTo(message: DmMessage): boolean {
    return message.reply_to !== null && message.reply_to !== undefined;
  }

  function measure(): void {
    if (viewport === undefined) {
      return;
    }
    const remaining = viewport.scrollHeight - viewport.scrollTop - viewport.clientHeight;
    atBottom = remaining < BOTTOM_SLACK;
  }

  function scrollToBottom(): void {
    if (viewport !== undefined) {
      viewport.scrollTop = viewport.scrollHeight;
    }
    measure();
  }

  async function loadOlder(): Promise<void> {
    if (loadingOlder || viewport === undefined) {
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
      void openDmPins();
    }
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
    if (viewport === undefined) {
      return;
    }
    if (channelId !== lastChannelId) {
      lastChannelId = channelId;
      lastMessageId = null;
      lastHighlight = null;
      positioned = false;
      atBottom = false;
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

{#snippet row(message: DmMessage, interactive: boolean)}
  {@const author = findUser($app, message.author_id)}
  {@const own = message.author_id === selfId}
  {@const reply = replyPreview(message)}
  <RichMessage
    id={message.id}
    content={message.content}
    edited={message.edited}
    pinned={message.pinned === true}
    reactions={message.reactions ?? []}
    attachments={message.attachments ?? []}
    authorName={displayName(author, message.author_id)}
    avatarUrl={author?.avatar_url ?? null}
    accent={accentColor(message.author_id)}
    context={mentionContext($app, message)}
    {reply}
    replyMissing={repliesTo(message) && reply === null}
    highlighted={interactive && message.id === $app.dmHighlightedMessageId}
    canReact
    canReply={interactive}
    canPin
    canEdit={interactive && own}
    canDelete={interactive && own}
    onreact={(emoji) => void toggleDmReaction(message.id, emoji)}
    onreply={() => setDmReplyTarget(message)}
    onpin={() => void toggleDmPin(message.id)}
    onedit={(content) => reviseDirectMessage(message.id, content)}
    ondraft={() => editableContent($app, message)}
    ondelete={() => void removeDirectMessage(message.id)}
    onauthor={(event) => openProfile(message.author_id, event.clientX, event.clientY)}
    onjumpreply={() => {
      if (message.reply_to) {
        void jumpToDmMessage(message.reply_to);
      }
    }}
    onreactors={(emoji) => fetchDmReactors(message.id, emoji)}
    onrefresh={() => refreshDmAttachments(message.id)}
    onchannel={(channelId) => void openChannelLink(channelId)}
    onmention={(userId, event) => openProfile(userId, event.clientX, event.clientY)}
    editSignal={interactive && $app.editRequest?.messageId === message.id ? $app.editRequest.nonce : 0}
    oneditstart={settleEditRequest}
  />
{/snippet}

<header class="conversation-header">
  <h2>{channel.is_group ? "👪" : "@"} {title}</h2>
  <span class="muted">{subtitle}</span>
  <button
    type="button"
    class="header-button"
    aria-pressed={$app.dmPinsOpen}
    onclick={togglePins}
  >
    📌 Épinglés
  </button>
</header>

<div class="body">
  <div class="conversation">
    {#if unread || firstNewId !== null}
      <div class="unread-bar" role="status">
        <span>
          {fresh.length > 1
            ? `${fresh.length} nouveaux messages`
            : fresh.length === 1
              ? "1 nouveau message"
              : "Nouveaux messages non lus"}
        </span>
        <button type="button" onclick={() => void markDmRead()}>Marquer comme lu</button>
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
        <button type="button" class="older" disabled={loadingOlder} onclick={() => void loadOlder()}>
          {loadingOlder ? "Chargement…" : "Charger les messages précédents"}
        </button>
      {/if}
      {#each $app.dmMessages as message (message.id)}
        {#if message.id === firstNewId}
          <div class="separator" role="separator" aria-label="Nouveaux messages">
            <span>Nouveaux messages</span>
          </div>
        {/if}
        {@render row(message, true)}
      {:else}
        <p class="muted empty">C'est le début de votre conversation avec {title}.</p>
      {/each}
      {#if $app.dmNewerAvailable}
        <div class="newer">
          <button type="button" disabled={loadingNewer} onclick={() => void loadNewer()}>
            {loadingNewer ? "Chargement…" : "Charger les messages suivants"}
          </button>
          <button type="button" class="secondary" onclick={() => void showLatestDmMessages()}>
            Revenir aux messages récents
          </button>
        </div>
      {/if}
      <PendingMessages kind="dm" conversationId={channel.id} />
    </div>

    <TypingBar conversationId={channel.id} />

    {#if replyTo}
      <div class="replying" role="status">
        <span class="reply-text">
          Réponse à
          <strong>{displayName(findUser($app, replyTo.author_id), replyTo.author_id)}</strong>
          <span class="excerpt">{messageExcerpt($app, replyTo, 90)}</span>
        </span>
        <button
          type="button"
          aria-label="Annuler la réponse"
          onclick={() => setDmReplyTarget(null)}
        >
          ✕
        </button>
      </div>
    {/if}
    <Composer
      placeholder={`Envoyer un message à ${title}`}
      label="Message privé"
      directory={dmMentionDirectory($app)}
      {uploadTarget}
      canAttach
      onsend={postDirectMessage}
      ontyping={notifyDmTyping}
      onedit={() => editLastMessage("dm")}
    />
  </div>

  {#if $app.dmPinsOpen}
    <aside class="drawer" aria-label="Messages épinglés">
      <header>
        <h3>Messages épinglés</h3>
        <button
          type="button"
          class="close"
          aria-label="Fermer les messages épinglés"
          onclick={closeDmPins}
        >
          ✕
        </button>
      </header>
      <ul class="results">
        {#each $app.dmPins as message (message.id)}
          <li>
            <div class="result-meta">
              <span>📌 épinglé</span>
              <button type="button" onclick={() => void jumpToDmMessage(message.id)}>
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
  .conversation-header {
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
  h3 {
    margin: 0;
    font-size: 0.875rem;
  }
  .muted {
    flex: 1;
    color: var(--text-faint);
    font-size: 0.75rem;
  }
  .header-button,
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
  .body {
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
  .messages {
    flex: 1;
    min-height: 0;
    padding: 16px 0;
    overflow-y: auto;
  }
  .empty {
    margin: 0;
    padding: 12px 16px;
    font-size: 0.8125rem;
  }
  .unread-bar {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 4px 16px;
    background: var(--accent);
    color: var(--text-on-accent);
    font-size: 0.8125rem;
  }
  .unread-bar button {
    padding: 2px 10px;
    border: 0;
    border-radius: 4px;
    background: var(--scrim-soft);
    color: var(--text-on-accent);
    font-size: 0.75rem;
    cursor: pointer;
  }
  .separator {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 8px 16px;
    color: var(--text-danger);
    font-size: 0.75rem;
    font-weight: 600;
  }
  .separator::before,
  .separator::after {
    flex: 1;
    height: 1px;
    background: var(--danger-line);
    content: "";
  }
  .older,
  .newer button {
    padding: 6px 12px;
    border: 0;
    border-radius: 6px;
    background: var(--button-secondary-bg);
    color: var(--text-on-accent);
    cursor: pointer;
  }
  .older {
    display: block;
    margin: 0 auto 8px;
  }
  .newer {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 8px;
    margin: 8px 16px 0;
  }
  .newer button.secondary {
    background: var(--button-muted-bg);
  }
  button:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .replying {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    margin: 0 16px;
    padding: 6px 12px;
    border-radius: 8px 8px 0 0;
    background: var(--bg-secondary);
    color: var(--text-muted);
    font-size: 0.75rem;
  }
  .reply-text {
    display: flex;
    gap: 6px;
    min-width: 0;
  }
  .excerpt {
    overflow: hidden;
    color: var(--text-faint);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .replying button,
  .close {
    flex: none;
    width: 22px;
    height: 22px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: var(--button-secondary-bg);
    color: var(--text-on-accent);
    font-size: 0.6875rem;
    cursor: pointer;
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
  .results li.empty-pins {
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
</style>
