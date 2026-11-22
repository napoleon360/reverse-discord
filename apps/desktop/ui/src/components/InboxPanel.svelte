<script lang="ts">
  import { untrack } from "svelte";
  import { focusTrap } from "../lib/a11y";
  import type { DmMessage, Id, Message } from "../lib/api";
  import { compareIds, displayName, formatTime } from "../lib/format";
  import { inboxPanel } from "../lib/panels";
  import type { InboxTab } from "../lib/panels";
  import { deleteReminder, listMentions, listRecent } from "../lib/reminders";
  import type { InboxMention, MentionReason } from "../lib/reminders";
  import { sortReminders, whenLabel } from "../lib/reminderTimes";
  import { badgeLabel, unseenReminders } from "../lib/signature";
  import {
    app,
    attempt,
    dmTitle,
    findUser,
    isUnread,
    jumpToReminder,
    lookupUser,
    markConversationRead,
    markRemindersSeen,
    messageExcerpt,
    reminderSummary,
    revealDmMessage,
    revealMessage,
  } from "../lib/store";
  import type { AppState } from "../lib/store";
  import Icon from "./Icon.svelte";

  type Props = { tab: InboxTab };

  let { tab }: Props = $props();

  type UnreadEntry = {
    kind: "channel" | "dm";
    id: Id;
    guildId: Id | null;
    title: string;
    place: string;
    count: number;
    lastMessageId: Id | null;
    lastReadId: Id | null;
  };

  type Recent = Array<Message | DmMessage>;

  const TABS: ReadonlyArray<{ id: InboxTab; label: string }> = [
    { id: "unread", label: "Non-lus" },
    { id: "mentions", label: "Mentions" },
    { id: "reminders", label: "Rappels" },
  ];
  const UNREAD_LIMIT = 30;
  const PREVIEW_LIMIT = 10;
  const PREVIEW_SHOWN = 3;
  const REASONS: Readonly<Record<MentionReason, string>> = {
    user: "@vous",
    role: "@rôle",
    everyone: "@everyone",
    close_friend: "Ami proche",
  };

  let previews = $state<Record<Id, Recent>>({});
  const pendingPreviews = new Set<Id>();
  const lookedUp = new Set<Id>();
  let mentions = $state<InboxMention[]>([]);
  let nextBefore = $state<Id | null>(null);
  let mentionsLoaded = $state(false);
  let mentionsBusy = $state(false);
  let mentionsError = $state<string | null>(null);

  const unread = $derived(unreadEntries($app));
  const mentionTotal = $derived(
    Object.entries($app.readStates).reduce(
      (total, [id, mark]) => total + ($app.dms.some((dm) => dm.id === id) ? 0 : mark.mentionCount),
      0,
    ),
  );
  const reminders = $derived(sortReminders($app.reminders));
  const unseen = $derived(unseenReminders($app.reminders, $app.remindersSeenAt));

  function unreadEntries(state: AppState): UnreadEntry[] {
    const guildNames = new Map(state.guilds.map((guild) => [guild.id, guild.name]));
    const listed: UnreadEntry[] = [];
    for (const channel of state.channelIndex) {
      const mark = state.readStates[channel.id];
      if (mark !== undefined && isUnread(mark)) {
        listed.push({
          kind: "channel",
          id: channel.id,
          guildId: channel.guild_id,
          title: `#${channel.name}`,
          place: guildNames.get(channel.guild_id) ?? "Serveur",
          count: mark.mentionCount,
          lastMessageId: mark.lastMessageId,
          lastReadId: mark.lastReadId,
        });
      }
    }
    for (const channel of state.dms) {
      const mark = state.readStates[channel.id];
      if (mark !== undefined && (mark.unreadCount > 0 || isUnread(mark))) {
        listed.push({
          kind: "dm",
          id: channel.id,
          guildId: null,
          title: dmTitle(state, channel),
          place: channel.is_group ? "Groupe" : "Message privé",
          count: mark.unreadCount,
          lastMessageId: mark.lastMessageId,
          lastReadId: mark.lastReadId,
        });
      }
    }
    return listed
      .sort((left, right) => compareIds(right.lastMessageId ?? "0", left.lastMessageId ?? "0"))
      .slice(0, UNREAD_LIMIT);
  }

  function fresh(entry: UnreadEntry): Recent {
    const loaded = previews[entry.id] ?? [];
    return loaded
      .filter((message) => entry.lastReadId === null || compareIds(message.id, entry.lastReadId) > 0)
      .slice(-PREVIEW_SHOWN);
  }

  function author(id: Id): string {
    return displayName(findUser($app, id), id);
  }

  function close(): void {
    inboxPanel.set(null);
  }

  function choose(next: InboxTab): void {
    inboxPanel.set(next);
  }

  async function loadPreviews(entries: UnreadEntry[]): Promise<void> {
    for (const entry of entries.slice(0, PREVIEW_LIMIT)) {
      if (previews[entry.id] !== undefined || pendingPreviews.has(entry.id)) {
        continue;
      }
      pendingPreviews.add(entry.id);
      const outcome = await attempt(() => listRecent(entry.kind, entry.id));
      pendingPreviews.delete(entry.id);
      previews = { ...previews, [entry.id]: outcome.ok ? outcome.value : [] };
    }
  }

  async function loadMentions(more: boolean): Promise<void> {
    if (mentionsBusy) {
      return;
    }
    mentionsBusy = true;
    mentionsError = null;
    const outcome = await attempt(() => listMentions(more ? nextBefore : null));
    mentionsBusy = false;
    mentionsLoaded = true;
    if (!outcome.ok) {
      mentionsError = outcome.error;
      return;
    }
    const known = new Set(more ? mentions.map((entry) => entry.message.id) : []);
    const added = outcome.value.mentions.filter((entry) => !known.has(entry.message.id));
    mentions = more ? [...mentions, ...added] : added;
    nextBefore = outcome.value.next_before ?? null;
  }

  const previewKey = $derived(
    unread
      .slice(0, PREVIEW_LIMIT)
      .map((entry) => entry.id)
      .join(","),
  );

  $effect(() => {
    if (tab === "unread" && previewKey !== "") {
      untrack(() => void loadPreviews(unread));
    }
  });

  $effect(() => {
    if (tab === "mentions") {
      untrack(() => {
        if (!mentionsLoaded) {
          void loadMentions(false);
        }
      });
    }
  });

  $effect(() => {
    if (tab === "reminders" && unseen > 0) {
      untrack(() => markRemindersSeen());
    }
  });

  $effect(() => {
    const authors = new Set<Id>();
    for (const entry of mentions) {
      authors.add(entry.message.author_id);
    }
    for (const reminder of $app.reminders) {
      if (reminder.preview !== undefined) {
        authors.add(reminder.preview.author_id);
      }
    }
    untrack(() => {
      for (const id of authors) {
        if (!lookedUp.has(id) && findUser($app, id) === null) {
          lookedUp.add(id);
          lookupUser(id);
        }
      }
    });
  });

  function openUnread(entry: UnreadEntry): void {
    close();
    if (entry.lastMessageId === null) {
      return;
    }
    if (entry.kind === "channel") {
      void revealMessage(entry.guildId, entry.id, entry.lastMessageId);
    } else {
      void revealDmMessage(entry.id, entry.lastMessageId);
    }
  }

  function openMention(entry: InboxMention): void {
    close();
    if (entry.kind === "channel") {
      void revealMessage(entry.guild_id, entry.message.channel_id, entry.message.id);
    } else {
      void revealDmMessage(entry.message.dm_id, entry.message.id);
    }
  }

  function mentionPlace(entry: InboxMention): string {
    if (entry.kind === "dm") {
      const channel = $app.dms.find((dm) => dm.id === entry.message.dm_id);
      return channel === undefined ? "Message privé" : dmTitle($app, channel);
    }
    const guild = $app.guilds.find((item) => item.id === entry.guild_id);
    const channel = $app.channelIndex.find((item) => item.id === entry.message.channel_id);
    return `${channel === undefined ? "#salon" : `#${channel.name}`} · ${guild?.name ?? "Serveur"}`;
  }

  function reminderPlace(reminder: (typeof $app.reminders)[number]): string {
    if (reminder.dm_id !== undefined) {
      const channel = $app.dms.find((dm) => dm.id === reminder.dm_id);
      return channel === undefined ? "Message privé" : dmTitle($app, channel);
    }
    const channel = $app.channelIndex.find((item) => item.id === reminder.channel_id);
    return channel === undefined ? "#salon" : `#${channel.name}`;
  }

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      event.stopPropagation();
      close();
    }
  }
</script>

<svelte:window onkeydown={onKey} />

<button type="button" class="veil" aria-label="Fermer la boîte de réception" onclick={close}></button>
<div
  class="inbox ui-glass"
  role="dialog"
  aria-modal="false"
  aria-labelledby="inbox-title"
  data-testid="inbox-panel"
  use:focusTrap
>
  <header>
    <span class="mark" aria-hidden="true"><Icon name="inbox" size={18} /></span>
    <h2 id="inbox-title">Boîte de réception</h2>
    <button type="button" class="icon-button" title="Fermer" aria-label="Fermer" onclick={close}>
      <Icon name="close" size={16} />
    </button>
  </header>
  <div class="ui-tabs" role="tablist" aria-label="Contenu de la boîte de réception">
    {#each TABS as entry (entry.id)}
      {@const count = entry.id === "unread" ? unread.length : entry.id === "mentions" ? mentionTotal : unseen}
      <button
        type="button"
        role="tab"
        class="ui-tab"
        aria-selected={tab === entry.id}
        data-testid={`inbox-tab-${entry.id}`}
        onclick={() => choose(entry.id)}
      >
        {entry.label}
        {#if count > 0}
          <span class="ui-badge accent">{badgeLabel(count)}</span>
        {/if}
      </button>
    {/each}
  </div>

  <div class="list" role="tabpanel" aria-label={TABS.find((entry) => entry.id === tab)?.label}>
    {#if tab === "unread"}
      {#if unread.length === 0}
        <p class="ui-empty" data-testid="inbox-empty">Vous êtes à jour : aucun message non lu.</p>
      {:else}
        <ul>
          {#each unread as entry (entry.id)}
            {@const recent = fresh(entry)}
            <li class="item" data-testid="inbox-unread-item" data-conversation={entry.id}>
              <div class="row">
                <button type="button" class="jump" onclick={() => openUnread(entry)}>
                  <Icon name={entry.kind === "dm" ? "at" : "hash"} size={14} />
                  <span class="title">{entry.title}</span>
                  <span class="place">{entry.place}</span>
                  {#if entry.count > 0}
                    <span class="ui-badge live">{badgeLabel(entry.count)}</span>
                  {/if}
                </button>
                <button
                  type="button"
                  class="button-quiet small"
                  data-testid="inbox-mark-read"
                  onclick={() => void markConversationRead(entry.kind, entry.id)}
                >
                  Marquer lu
                </button>
              </div>
              {#each recent as message (message.id)}
                <button type="button" class="preview" onclick={() => openUnread(entry)}>
                  <span class="who">{author(message.author_id)}</span>
                  <span class="what">{messageExcerpt($app, message, 140)}</span>
                  <time>{formatTime(message.id)}</time>
                </button>
              {/each}
            </li>
          {/each}
        </ul>
      {/if}
    {:else if tab === "mentions"}
      {#if mentionsError !== null}
        <p class="ui-alert" role="alert">{mentionsError}</p>
      {/if}
      {#if mentionsLoaded && mentions.length === 0 && mentionsError === null}
        <p class="ui-empty" data-testid="inbox-empty">Aucune mention pour le moment.</p>
      {/if}
      <ul>
        {#each mentions as entry (entry.message.id)}
          <li class="item">
            <button
              type="button"
              class="mention"
              data-testid="inbox-mention-item"
              data-message={entry.message.id}
              onclick={() => openMention(entry)}
            >
              <span class="meta">
                <span class="who">{author(entry.message.author_id)}</span>
                {#if entry.close_friend === true || entry.reason === "close_friend"}
                  <span class="ui-badge warning" title="Ami proche"><Icon name="star" size={10} />Ami proche</span>
                {/if}
                {#if entry.reason !== "close_friend"}
                  <span class="ui-badge">{REASONS[entry.reason]}</span>
                {/if}
                {#if entry.message.silent === true}
                  <span class="quiet"><Icon name="bell-off" size={10} />Silencieux</span>
                {/if}
                <time>{formatTime(entry.message.id)}</time>
              </span>
              <span class="place">{mentionPlace(entry)}</span>
              <span class="what">{messageExcerpt($app, entry.message, 180)}</span>
            </button>
          </li>
        {/each}
      </ul>
      {#if nextBefore !== null}
        <button
          type="button"
          class="button-quiet more"
          disabled={mentionsBusy}
          onclick={() => void loadMentions(true)}
        >
          Charger plus
        </button>
      {:else if mentionsBusy}
        <p class="ui-hint">Chargement…</p>
      {/if}
    {:else}
      {#if reminders.length === 0}
        <p class="ui-empty" data-testid="inbox-empty">
          Aucun rappel. Faites un clic droit sur un message puis « Me rappeler ».
        </p>
      {:else}
        <ul>
          {#each reminders as reminder (reminder.id)}
            <li class="item reminder" class:fired={reminder.fired} data-testid="inbox-reminder-item" data-reminder={reminder.id}>
              <div class="row">
                <span class="when">
                  <Icon name="clock" size={14} />
                  {reminder.fired ? "Déclenché" : "Prévu"} {whenLabel(reminder.remind_at, Date.now())}
                </span>
                <span class="place">{reminderPlace(reminder)}</span>
              </div>
              <p class="what">{reminderSummary($app, reminder)}</p>
              <div class="actions">
                <button
                  type="button"
                  class="button-quiet small"
                  data-testid="inbox-reminder-jump"
                  onclick={() => {
                    close();
                    void jumpToReminder(reminder);
                  }}
                >
                  Aller au message
                </button>
                <button
                  type="button"
                  class="button-quiet small danger"
                  data-testid="inbox-reminder-delete"
                  onclick={() => void deleteReminder(reminder.id)}
                >
                  Supprimer
                </button>
              </div>
            </li>
          {/each}
        </ul>
      {/if}
    {/if}
  </div>
</div>

<style>
  .veil {
    position: fixed;
    inset: 0;
    z-index: 60;
    border: 0;
    background: transparent;
    cursor: default;
  }
  .inbox {
    position: fixed;
    top: 56px;
    right: 16px;
    z-index: 61;
    display: flex;
    flex-direction: column;
    width: min(440px, calc(100vw - 24px));
    max-height: min(640px, calc(100vh - 80px));
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-lg);
    box-shadow: var(--shadow-lg, 0 16px 40px rgba(0, 0, 0, 0.35));
    overflow: hidden;
  }
  header {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 12px 14px 4px;
  }
  header h2 {
    flex: 1;
    margin: 0;
    color: var(--text-strong);
    font-size: 1rem;
  }
  .mark {
    display: inline-flex;
    color: var(--text-accent);
  }
  .list {
    flex: 1;
    min-height: 0;
    padding: 6px 8px 10px;
    overflow-y: auto;
  }
  ul {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .item {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 8px;
    border-radius: var(--radius-md);
    background-color: var(--surface-inset);
  }
  .row {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .jump,
  .preview,
  .mention {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    padding: 4px;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--text-normal);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .jump {
    flex: 1;
  }
  .jump:hover,
  .preview:hover,
  .mention:hover {
    background-color: var(--bg-hover);
  }
  .mention {
    flex-direction: column;
    align-items: stretch;
  }
  .meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }
  .title,
  .who {
    color: var(--text-strong);
    font-weight: 600;
  }
  .place,
  time {
    color: var(--text-faint);
    font-size: 0.75rem;
  }
  .what {
    margin: 0;
    color: var(--text-muted);
    font-size: 0.8125rem;
    overflow-wrap: anywhere;
  }
  .preview {
    padding-left: 24px;
  }
  .preview .what {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .quiet {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    color: var(--text-faint);
    font-size: 0.6875rem;
  }
  .when {
    display: inline-flex;
    flex: 1;
    align-items: center;
    gap: 5px;
    color: var(--text-strong);
    font-size: 0.8125rem;
    font-weight: 600;
  }
  .reminder.fired .when {
    color: var(--text-accent);
  }
  .actions {
    display: flex;
    gap: 6px;
  }
  .small {
    padding: 3px 8px;
    font-size: 0.75rem;
  }
  .danger {
    color: var(--text-danger);
  }
  .more {
    width: 100%;
    margin-top: 8px;
  }
</style>
