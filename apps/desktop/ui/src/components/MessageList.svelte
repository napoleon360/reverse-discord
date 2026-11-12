<script lang="ts">
  import { onMount, tick, untrack } from "svelte";
  import { trapDepth } from "../lib/a11y";
  import { BULK_DELETE_MAX, BULK_DELETE_MIN } from "../lib/api";
  import { compareIds } from "../lib/format";
  import { windowIsActive } from "../lib/notify";
  import { MANAGE_MESSAGES, grants } from "../lib/permissions";
  import { endSelection, retainSelected, selection } from "../lib/selection";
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
  import BulkDeleteDialog from "./BulkDeleteDialog.svelte";
  import GuildMessage from "./GuildMessage.svelte";
  import PendingMessages from "./PendingMessages.svelte";

  const BOTTOM_SLACK = 48;
  const OVERLAYS = '[aria-modal="true"], #server-panel';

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

  let confirming = $state(false);

  const canModerate = $derived(
    channel !== null && grants($app.channelPermissions, MANAGE_MESSAGES),
  );
  const selecting = $derived(
    channel !== null && canModerate && $selection.channelId === channel.id,
  );
  const chosen = $derived.by((): string[] => {
    if (!selecting) {
      return [];
    }
    const picked = new Set($selection.ids);
    return $app.messages.filter((message) => picked.has(message.id)).map((message) => message.id);
  });
  const selectionFull = $derived(chosen.length >= BULK_DELETE_MAX);
  const selectionLabel = $derived(
    chosen.length === 0
      ? "Aucun message sélectionné"
      : chosen.length === 1
        ? "1 message sélectionné"
        : `${chosen.length} messages sélectionnés`,
  );

  $effect(() => {
    const selectedChannel = $selection.channelId;
    if (selectedChannel === null) {
      confirming = false;
      return;
    }
    if (channel === null || selectedChannel !== channel.id || !canModerate) {
      endSelection();
      return;
    }
    const present = new Set($app.messages.map((message) => message.id));
    untrack(() => retainSelected(present));
  });

  function onSelectionKey(event: KeyboardEvent): void {
    if (event.key !== "Escape" || !selecting || event.defaultPrevented || event.isComposing) {
      return;
    }
    if (trapDepth() > 0 || document.querySelector(OVERLAYS) !== null) {
      return;
    }
    event.preventDefault();
    leaveSelection();
  }

  function leaveSelection(): void {
    confirming = false;
    endSelection();
    viewport?.focus({ preventScroll: true });
  }

  function requestBulkDelete(): void {
    if (chosen.length >= BULK_DELETE_MIN) {
      confirming = true;
    }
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
      endSelection();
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

<svelte:document onkeydown={onSelectionKey} />

<div class="list">
  {#if selecting && channel}
    <div
      class="selection-bar"
      role="region"
      aria-label="Sélection de messages"
      data-testid="selection-bar"
    >
      <div class="selection-status" role="status">
        <span class="selection-count" data-testid="selection-count">{selectionLabel}</span>
        {#if selectionFull}
          <span class="selection-note" data-testid="selection-limit">
            Limite atteinte : {BULK_DELETE_MAX} messages au plus par suppression. Supprimez cette
            sélection avant d'en choisir d'autres.
          </span>
        {:else if chosen.length < BULK_DELETE_MIN}
          <span class="selection-note" data-testid="selection-hint">
            Cochez au moins {BULK_DELETE_MIN} messages ({BULK_DELETE_MAX} au plus). Échap pour quitter.
          </span>
        {/if}
      </div>
      <div class="selection-actions">
        <button
          type="button"
          class="danger"
          data-testid="selection-delete"
          disabled={chosen.length < BULK_DELETE_MIN}
          onclick={requestBulkDelete}
        >
          Supprimer la sélection
        </button>
        <button type="button" class="secondary" data-testid="selection-cancel" onclick={leaveSelection}>
          Annuler
        </button>
      </div>
    </div>
  {/if}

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
    tabindex="-1"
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

{#if confirming && selecting && channel}
  <BulkDeleteDialog
    channelId={channel.id}
    channelName={channel.name}
    messageIds={chosen}
    ondone={leaveSelection}
    oncancel={() => (confirming = false)}
  />
{/if}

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
  .messages:focus-visible {
    outline-offset: -2px;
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
  .selection-bar {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px 12px;
    padding: 8px 16px;
    border-bottom: 1px solid var(--border-subtle);
    background: var(--bg-secondary);
    color: var(--text-strong);
    font-size: 0.8125rem;
  }
  .selection-status {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 2px;
    min-width: 160px;
  }
  .selection-count {
    font-weight: 600;
  }
  .selection-note {
    color: var(--text-muted);
    font-size: 0.75rem;
  }
  .selection-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .selection-actions button {
    padding: 6px 12px;
    border: 0;
    border-radius: 6px;
    color: var(--text-on-accent);
    cursor: pointer;
  }
  .selection-actions button.danger {
    background: var(--danger);
  }
  .selection-actions button.secondary {
    background: var(--button-secondary-bg);
  }
  .selection-actions button:disabled {
    opacity: 0.5;
    cursor: default;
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
