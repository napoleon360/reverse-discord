<script lang="ts">
  import { onMount, tick, untrack } from "svelte";
  import { compareIds } from "../lib/format";
  import { windowIsActive } from "../lib/notify";
  import {
    acknowledgeChannel,
    app,
    isUnread,
    loadNewerMessages,
    loadOlderMessages,
    markChannelRead,
    setAttention,
    showLatestMessages,
  } from "../lib/store";
  import GuildMessage from "./GuildMessage.svelte";
  import PendingMessages from "./PendingMessages.svelte";

  const BOTTOM_SLACK = 48;

  let viewport = $state<HTMLDivElement | undefined>(undefined);
  let loadingOlder = $state(false);
  let loadingNewer = $state(false);
  let atBottom = $state(false);
  let positioned = $state(false);
  let windowActive = $state(windowIsActive());
  let lastChannelId: string | null = null;
  let lastMessageId: string | null = null;
  let lastHighlight: string | null = null;

  const channel = $derived(
    $app.channels.find((entry) => entry.id === $app.activeChannelId) ?? null,
  );
  const unread = $derived(
    $app.activeChannelId !== null && isUnread($app.readStates[$app.activeChannelId]),
  );
  const fresh = $derived.by(() => {
    const marker = $app.unreadMarkerId;
    const selfId = $app.user?.id;
    if (marker === null) {
      return [];
    }
    return $app.messages.filter(
      (message) => compareIds(message.id, marker) > 0 && message.author_id !== selfId,
    );
  });
  const firstNewId = $derived(fresh[0]?.id ?? null);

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
    await loadOlderMessages();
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
    await loadNewerMessages();
    await tick();
    loadingNewer = false;
    measure();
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
      setAttention("channel", null, false);
    };
  });

  $effect(() => {
    const channelId = $app.activeChannelId;
    const count = $app.messages.length;
    const newest = count === 0 ? null : $app.messages[count - 1];
    const highlight = $app.highlightedMessageId;
    const selfId = $app.user?.id;
    const pending = unread;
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
      (untrack(() => atBottom) || newest?.author_id === selfId);
    lastMessageId = newestId;
    void tick().then(follow ? scrollToBottom : measure);
  });

  $effect(() => {
    const channelId = $app.activeChannelId;
    const attentive =
      channelId !== null && positioned && atBottom && windowActive && !$app.newerAvailable;
    setAttention("channel", channelId, attentive);
    if (attentive && unread) {
      acknowledgeChannel();
    }
  });
</script>

<div class="list">
  {#if channel && (unread || firstNewId !== null)}
    <div class="unread-bar" role="status">
      <span>
        {fresh.length > 1
          ? `${fresh.length} nouveaux messages`
          : fresh.length === 1
            ? "1 nouveau message"
            : "Nouveaux messages non lus"}
      </span>
      <button type="button" onclick={() => void markChannelRead()}>Marquer comme lu</button>
    </div>
  {/if}

  <div
    class="messages"
    role="log"
    aria-live="polite"
    aria-relevant="additions"
    aria-label={channel ? `Messages du salon ${channel.name}` : "Messages"}
    bind:this={viewport}
    onscroll={measure}
  >
    {#if channel}
      {#if $app.messages.length > 0 && !$app.historyComplete}
        <button type="button" class="older" disabled={loadingOlder} onclick={() => void loadOlder()}>
          {loadingOlder ? "Chargement…" : "Charger les messages précédents"}
        </button>
      {:else if $app.messages.length > 0}
        <p class="start">Début du salon #{channel.name}</p>
      {/if}
      {#each $app.messages as message (message.id)}
        {#if message.id === firstNewId}
          <div class="separator" role="separator" aria-label="Nouveaux messages">
            <span>Nouveaux messages</span>
          </div>
        {/if}
        <GuildMessage {message} highlighted={message.id === $app.highlightedMessageId} />
      {:else}
        <p class="empty">Aucun message pour l'instant.</p>
      {/each}
      {#if $app.newerAvailable}
        <div class="newer">
          <button type="button" disabled={loadingNewer} onclick={() => void loadNewer()}>
            {loadingNewer ? "Chargement…" : "Charger les messages suivants"}
          </button>
          <button type="button" class="secondary" onclick={() => void showLatestMessages()}>
            Revenir aux messages récents
          </button>
        </div>
      {/if}
      <PendingMessages kind="channel" conversationId={channel.id} />
    {:else}
      <p class="empty">Sélectionnez un salon textuel.</p>
    {/if}
  </div>
</div>

<style>
  .list {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
  }
  .messages {
    flex: 1;
    min-height: 0;
    padding: 16px 0;
    overflow-y: auto;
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
  .empty,
  .start {
    margin: 0;
    padding: 8px 16px;
    color: var(--text-faint);
  }
  .start {
    font-size: 0.75rem;
    text-align: center;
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
  .older:disabled,
  .newer button:disabled {
    opacity: 0.5;
    cursor: default;
  }
</style>
