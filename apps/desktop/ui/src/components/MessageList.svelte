<script lang="ts">
  import { onMount, tick, untrack } from "svelte";
  import { trapDepth } from "../lib/a11y";
  import { BULK_DELETE_MAX, BULK_DELETE_MIN } from "../lib/api";
  import { echoFeed } from "../lib/echoFeed";
  import { compareIds } from "../lib/format";
  import { windowIsActive } from "../lib/notify";
  import { LATEST, WINDOW_LEAD, WINDOW_MAX, around, earlier, frozen, later, spanOf } from "../lib/messageWindow";
  import type { Frame } from "../lib/messageWindow";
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
  import GuildMessage from "./GuildMessage.svelte";
  import Icon from "./Icon.svelte";
  import PendingMessages from "./PendingMessages.svelte";

  const BOTTOM_SLACK = 48;
  const SEPARATOR_GAP = 12;
  const WINDOW_EDGE = 600;
  const OVERLAYS = '[aria-modal="true"]';

  let viewport = $state<HTMLDivElement | undefined>(undefined);
  let loadingOlder = $state(false);
  let loadingNewer = $state(false);
  let atBottom = $state(false);
  let positioned = $state(false);
  let windowActive = $state(windowIsActive());
  let lastChannelId: string | null = null;
  let lastMessageId: string | null = null;
  let lastHighlight: string | null = null;
  let frame = $state<Frame>(LATEST);
  let reframing = false;
  let bottomTop: number | null = null;

  const ids = $derived($app.messages.map((message) => message.id));
  const span = $derived(spanOf(ids, frame));
  const shown = $derived($app.messages.slice(span.start, span.end));
  const atStart = $derived(span.start === 0);
  const atEnd = $derived(span.end === $app.messages.length);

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
  const firstNewId = $derived($app.manualUnreadId ?? fresh[0]?.id ?? null);
  let away = $state(false);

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
    away = remaining > viewport.clientHeight;
    if (atBottom) {
      bottomTop = viewport.scrollTop;
    } else if (bottomTop !== null && Math.abs(viewport.scrollTop - bottomTop) > 1) {
      bottomTop = null;
    }
  }

  async function backToPresent(): Promise<void> {
    if ($app.newerAvailable) {
      await showLatestMessages();
    }
    frame = LATEST;
    await tick();
    scrollToBottom();
  }

  function revealSeparator(separator: HTMLElement): void {
    if (viewport === undefined) {
      return;
    }
    const origin = viewport.getBoundingClientRect().top - viewport.scrollTop;
    const offset = separator.getBoundingClientRect().top - origin;
    const welcomed = viewport.querySelector(".start") !== null;
    viewport.scrollTop =
      welcomed && offset < viewport.clientHeight / 2 ? 0 : Math.max(0, offset - SEPARATOR_GAP);
    measure();
  }

  function scrollToBottom(): void {
    if (viewport !== undefined) {
      viewport.scrollTop = viewport.scrollHeight;
    }
    measure();
  }

  const echoCount = $derived(channel === null ? 0 : ($echoFeed[`channel:${channel.id}`] ?? []).length);
  let echoSeen = 0;

  $effect(() => {
    const count = echoCount;
    if (count > echoSeen) {
      void tick().then(() => setTimeout(scrollToBottom, 0));
    }
    echoSeen = count;
  });

  function pivotMessage(container: HTMLElement): HTMLElement | null {
    const top = container.getBoundingClientRect().top;
    for (const node of container.querySelectorAll<HTMLElement>('[id^="message-"]')) {
      if (node.getBoundingClientRect().bottom > top) {
        return node;
      }
    }
    return null;
  }

  async function keepPivot(change: () => Promise<void> | void): Promise<void> {
    if (viewport === undefined) {
      await change();
      return;
    }
    reframing = true;
    const pivot = pivotMessage(viewport);
    const before = pivot?.getBoundingClientRect().top ?? null;
    await change();
    await tick();
    if (viewport && pivot !== null && before !== null && pivot.isConnected) {
      viewport.scrollTop += pivot.getBoundingClientRect().top - before;
    }
    reframing = false;
    measure();
  }

  function reframe(next: Frame): Promise<void> {
    return keepPivot(() => {
      frame = next;
    });
  }

  function onScroll(): void {
    measure();
    if (reframing || viewport === undefined || ids.length <= WINDOW_MAX) {
      return;
    }
    if (!atBottom && frame.kind === "latest") {
      frame = frozen(ids, span);
    }
    if (viewport.scrollTop < WINDOW_EDGE && span.start > 0) {
      void reframe(earlier(ids, span));
      return;
    }
    const remaining = viewport.scrollHeight - viewport.scrollTop - viewport.clientHeight;
    if (remaining < WINDOW_EDGE && span.end < ids.length) {
      void reframe(later(ids, span));
    }
  }

  async function loadOlder(): Promise<void> {
    if (loadingOlder || viewport === undefined) {
      return;
    }
    loadingOlder = true;
    await keepPivot(async () => {
      await loadOlderMessages();
      frame = earlier(ids, spanOf(ids, frame));
    });
    loadingOlder = false;
  }

  async function loadNewer(): Promise<void> {
    if (loadingNewer) {
      return;
    }
    loadingNewer = true;
    await keepPivot(async () => {
      await loadNewerMessages();
      frame = later(ids, spanOf(ids, frame));
    });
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
    const element = viewport;
    if (element === undefined) {
      return;
    }
    const growth = new ResizeObserver(() => {
      const held = bottomTop !== null && Math.abs(element.scrollTop - bottomTop) <= 1;
      if (held && positioned && !reframing && frame.kind === "latest") {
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
      bottomTop = null;
      frame = LATEST;
    }
    if (highlight !== null && highlight !== lastHighlight) {
      lastHighlight = highlight;
      lastMessageId = newest?.id ?? null;
      positioned = true;
      const target = untrack(() => ids).indexOf(highlight);
      frame = target < 0 ? LATEST : around(untrack(() => ids), target);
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
      const marker = untrack(() => firstNewId);
      const markerIndex = marker === null ? -1 : untrack(() => ids).indexOf(marker);
      frame =
        markerIndex >= 0 && markerIndex < count - WINDOW_MAX
          ? around(untrack(() => ids), markerIndex, WINDOW_LEAD)
          : LATEST;
      void tick().then(() => {
        const separator = viewport?.querySelector<HTMLElement>(".separator");
        if (separator) {
          revealSeparator(separator);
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
    if (follow) {
      frame = LATEST;
    }
    lastMessageId = newestId;
    void tick().then(follow ? scrollToBottom : measure);
  });

  $effect(() => {
    if (ids.length <= WINDOW_MAX && untrack(() => frame).kind !== "latest") {
      frame = LATEST;
    }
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
          class="button-danger"
          data-testid="selection-delete"
          disabled={chosen.length < BULK_DELETE_MIN}
          onclick={requestBulkDelete}
        >
          Supprimer la sélection
        </button>
        <button type="button" class="button-quiet" data-testid="selection-cancel" onclick={leaveSelection}>
          Annuler
        </button>
      </div>
    </div>
  {/if}

  {#if channel && (unread || firstNewId !== null)}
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
      <button type="button" onclick={() => void markChannelRead()}>
        <Icon name="check" size={14} />
        <span>Marquer comme lu</span>
      </button>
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
    onscroll={onScroll}
  >
    {#if channel}
      {#if $app.messages.length > 0 && atStart && !$app.historyComplete}
        <button type="button" class="button-quiet older" disabled={loadingOlder} onclick={() => void loadOlder()}>
          {loadingOlder ? "Chargement…" : "Charger les messages précédents"}
        </button>
      {:else if $app.messages.length > 0 && atStart}
        <div class="start">
          <span class="start-mark" aria-hidden="true"><Icon name="hash" size={28} /></span>
          <p class="start-title">Bienvenue dans #{channel.name}</p>
          <p class="start-note">Début du salon #{channel.name} : aucun message plus ancien.</p>
        </div>
      {/if}
      {#each shown as message (message.id)}
        {#if message.id === firstNewId}
          <div class="separator" role="separator" aria-label="Nouveaux messages">
            <span>NOUVEAUX MESSAGES</span>
          </div>
        {/if}
        <GuildMessage {message} highlighted={message.id === $app.highlightedMessageId} />
      {:else}
        <p class="empty">Aucun message pour l'instant.</p>
      {/each}
      {#if $app.newerAvailable && atEnd}
        <div class="newer">
          <button type="button" class="button-quiet" disabled={loadingNewer} onclick={() => void loadNewer()}>
            {loadingNewer ? "Chargement…" : "Charger les messages suivants"}
          </button>
          <button type="button" class="button-primary" onclick={() => void showLatestMessages()}>
            Revenir aux messages récents
          </button>
        </div>
      {/if}
      {#if atEnd}
        <PendingMessages kind="channel" conversationId={channel.id} />
        {#if echoCount > 0}
          {#await import("./EchoFeed.svelte") then loaded}
            <loaded.default conversationKey={`channel:${channel.id}`} />
          {:catch}
            <span class="sr-only">Module indisponible hors ligne.</span>
          {/await}
        {/if}
      {/if}
    {:else}
      <p class="empty">Sélectionnez un salon textuel.</p>
    {/if}
  </div>
  {#if channel && positioned && (away || $app.newerAvailable)}
    <button type="button" class="present" data-testid="jump-present" onclick={() => void backToPresent()}>
      Revenir au présent<Icon name="arrow-down" size={14} />
    </button>
  {/if}
</div>

{#if confirming && selecting && channel}
  {#await import("./BulkDeleteDialog.svelte") then loaded}
    <loaded.default
      channelId={channel.id}
      channelName={channel.name}
      messageIds={chosen}
      ondone={leaveSelection}
      oncancel={() => (confirming = false)}
    />
  {:catch}
    <span class="sr-only">Module indisponible hors ligne.</span>
  {/await}
{/if}

<style>
  .list {
    position: relative;
    display: flex;
    flex: 1;
    flex-direction: column;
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
  .messages {
    flex: 1;
    min-height: 0;
    padding: 12px 0 10px;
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
    justify-content: center;
    gap: 5px;
    padding: 4px 10px;
    border: 1px solid transparent;
    border-radius: var(--radius-md);
    background-color: var(--scrim-soft);
    color: var(--text-on-accent);
    font-size: 0.75rem;
    font-weight: 600;
    cursor: pointer;
    transition: border-color var(--transition);
  }
  .unread-bar button:hover {
    border-color: var(--border-on-accent);
  }
  .selection-bar {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px 12px;
    margin: 8px 12px 0;
    padding: 10px 12px 10px 14px;
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-lg);
    background-color: var(--surface-raised);
    color: var(--text-strong);
    font-size: 0.8125rem;
    box-shadow: var(--shadow-md);
  }
  .selection-status {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 2px;
    min-width: 160px;
  }
  .selection-count {
    font-weight: 700;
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
  .empty {
    margin: 0;
    padding: 28px 20px;
    color: var(--text-faint);
    font-size: 0.875rem;
    text-align: center;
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
  @media (max-width: 767px) {
    .unread-bar,
    .selection-bar {
      margin: 6px 8px 0;
    }
    .start,
    .separator {
      margin-right: 12px;
      margin-left: 12px;
    }
  }
</style>
