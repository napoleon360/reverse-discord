<script lang="ts">
  import { untrack } from "svelte";
  import { focusTrap } from "../lib/a11y";
  import type { Bookmark, DmMessage, Id, Message } from "../lib/apiAll";
  import { listBookmarks } from "../lib/apiAll";
  import { escapeLayer } from "../lib/escapeStack";
  import { compareIds, displayName, formatTime } from "../lib/format";
  import { acknowledgeInbox, loadUnread } from "../lib/inboxApi";
  import { inboxPanel } from "../lib/panels";
  import type { InboxTab } from "../lib/panels";
  import { deleteReminder, listMentions, listRecent } from "../lib/reminders";
  import type { InboxMention, MentionReason } from "../lib/reminders";
  import { sortReminders, whenLabel } from "../lib/reminderTimes";
  import { badgeLabel, unseenReminders } from "../lib/signature";
  import { pushToast } from "../lib/toasts";
  import { app, authorBadge, dmTitle, findUser, isUnread, jumpToReminder, lookupUser, messageExcerpt, reminderSummary, revealDmMessage, revealMessage, scopeMuted } from "../lib/store";
  import { attempt } from "../lib/lateActions";
  import { markRemindersSeen } from "../lib/accountActions";
  import { scheduledMessages, scheduledPanel, waiting } from "../lib/scheduledState";
  import type { AppState } from "../lib/store";
  import Icon from "./Icon.svelte";
  import ScheduledFailures from "./ScheduledFailures.svelte";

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
    muted: boolean;
  };

  type Recent = Array<Message | DmMessage>;

  const TABS: ReadonlyArray<{ id: InboxTab; label: string }> = [
    { id: "unread", label: "Non lus" },
    { id: "mentions", label: "Mentions" },
    { id: "saved", label: "Signets" },
  ];
  const UNREAD_LIMIT = 30;
  const PREVIEW_LIMIT = 10;
  const PREVIEW_SHOWN = 3;
  const BOOKMARK_PAGE = 30;
  const CONFIRM_MS = 2_500;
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
  let onlyHere = $state(false);
  let mentionsScope = $state<Id | null>(null);
  let serverMuted = $state<ReadonlySet<Id>>(new Set());
  let unreadLoaded = $state(false);
  let acking = $state(false);
  let bookmarks = $state<Bookmark[]>([]);
  let bookmarksLoaded = $state(false);
  let bookmarksBusy = $state(false);
  let bookmarksComplete = $state(false);

  const hereGuildId = $derived($app.mode === "guild" ? $app.activeGuildId : null);
  const hereName = $derived($app.guilds.find((guild) => guild.id === hereGuildId)?.name ?? null);
  const unread = $derived(unreadEntries($app, serverMuted));
  const mentionTotal = $derived(
    Object.entries($app.readStates).reduce(
      (total, [id, mark]) => total + ($app.dms.some((dm) => dm.id === id) ? 0 : mark.mentionCount),
      0,
    ),
  );
  const reminders = $derived(sortReminders($app.reminders));
  const scheduleFailures = $derived($scheduledMessages.filter((entry) => entry.status === "failed"));
  const pendingSchedules = $derived($scheduledMessages.filter(waiting).length);
  const unseen = $derived(unseenReminders($app.reminders, $app.remindersSeenAt));
  const bookmarkSignature = $derived($app.bookmarkKeys.map((key) => key.id).join(","));

  function unreadEntries(state: AppState, muted: ReadonlySet<Id>): UnreadEntry[] {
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
          muted:
            muted.has(channel.id) ||
            scopeMuted(state, "channel", channel.id) ||
            scopeMuted(state, "guild", channel.guild_id),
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
          muted: muted.has(channel.id) || scopeMuted(state, "dm", channel.id),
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

  function confirmed(title: string, body: string): void {
    pushToast({ title, body, tone: "info", action: null }, CONFIRM_MS);
  }

  async function loadServerUnread(): Promise<void> {
    const outcome = await attempt(() => loadUnread());
    unreadLoaded = true;
    if (outcome.ok) {
      serverMuted = new Set(
        outcome.value.entries.filter((entry) => entry.muted === true).map((entry) => entry.channel_id),
      );
    }
  }

  function failed(error: string): void {
    app.update((state) => ({ ...state, error }));
  }

  async function markOne(entry: UnreadEntry): Promise<void> {
    if (acking) {
      return;
    }
    acking = true;
    const body = entry.kind === "channel" ? { channel_ids: [entry.id] } : { dm_ids: [entry.id] };
    const outcome = await attempt(() => acknowledgeInbox(body));
    acking = false;
    if (outcome.ok) {
      confirmed("Marqué comme lu", entry.title);
    } else {
      failed(outcome.error);
    }
  }

  async function markAll(): Promise<void> {
    if (acking || unread.length === 0) {
      return;
    }
    acking = true;
    const outcome = await attempt(() => acknowledgeInbox({ all: true }));
    acking = false;
    if (outcome.ok) {
      confirmed("Tout est lu", outcome.value === 1 ? "1 conversation marquée comme lue" : `${outcome.value} conversations marquées comme lues`);
    } else {
      failed(outcome.error);
    }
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
    const scope = onlyHere ? hereGuildId : null;
    mentionsBusy = true;
    mentionsError = null;
    const outcome = await attempt(() => listMentions(more ? nextBefore : null, scope));
    mentionsBusy = false;
    mentionsLoaded = true;
    mentionsScope = scope;
    if (!outcome.ok) {
      mentionsError = outcome.error;
      return;
    }
    const known = new Set(more ? mentions.map((entry) => entry.message.id) : []);
    const added = outcome.value.mentions.filter((entry) => !known.has(entry.message.id));
    mentions = more ? [...mentions, ...added] : added;
    nextBefore = outcome.value.next_before ?? null;
  }

  async function loadBookmarks(more: boolean): Promise<void> {
    if (bookmarksBusy) {
      return;
    }
    bookmarksBusy = true;
    const before = more && bookmarks.length > 0 ? bookmarks[bookmarks.length - 1].id : null;
    const outcome = await attempt(() => listBookmarks(before, BOOKMARK_PAGE));
    bookmarksBusy = false;
    bookmarksLoaded = true;
    if (!outcome.ok) {
      return;
    }
    bookmarksComplete = outcome.value.length < BOOKMARK_PAGE;
    const known = new Set(more ? bookmarks.map((entry) => entry.id) : []);
    const added = outcome.value.filter((entry) => !known.has(entry.id));
    bookmarks = more ? [...bookmarks, ...added] : added;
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
    if (tab === "unread") {
      untrack(() => {
        if (!unreadLoaded) {
          void loadServerUnread();
        }
      });
    }
  });

  $effect(() => {
    const wanted = onlyHere ? hereGuildId : null;
    if (tab === "mentions") {
      untrack(() => {
        if (!mentionsLoaded || mentionsScope !== wanted) {
          nextBefore = null;
          void loadMentions(false);
        }
      });
    }
  });

  $effect(() => {
    if (tab === "saved") {
      untrack(() => {
        if (!bookmarksLoaded) {
          void loadBookmarks(false);
        }
        if (unseen > 0) {
          markRemindersSeen();
        }
      });
    }
  });

  $effect(() => {
    const ids = new Set(bookmarkSignature === "" ? [] : bookmarkSignature.split(","));
    untrack(() => {
      if (bookmarksLoaded && bookmarks.some((entry) => !ids.has(entry.id))) {
        bookmarks = bookmarks.filter((entry) => ids.has(entry.id));
      }
    });
  });

  $effect(() => {
    const authors = new Set<Id>();
    for (const entry of mentions) {
      authors.add(entry.message.author_id);
    }
    for (const entry of bookmarks) {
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

  function openBookmark(entry: Bookmark): void {
    close();
    if (entry.kind === "channel") {
      void revealMessage(entry.guild_id, entry.message.channel_id, entry.message.id);
    } else {
      void revealDmMessage(entry.message.dm_id, entry.message.id);
    }
  }

  function dropBookmark(entry: Bookmark): void {
    const place = entry.kind === "channel" ? { channelId: entry.message.channel_id } : { dmId: entry.message.dm_id };
    void import("../lib/collections").then((loaded) =>
      loaded.toggleSaved(place, entry.message.id, entry.attachment_id),
    );
  }

  function placeOf(entry: InboxMention | Bookmark): string {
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
</script>

{#snippet who(message: Message | DmMessage)}
  {@const badge = authorBadge($app, message)}
  <span class="who">
    {author(message.author_id)}
    {#if badge !== null}<span class="ui-badge" data-testid="inbox-author-badge">{badge}</span>{/if}
  </span>
{/snippet}

<button type="button" class="veil" aria-label="Fermer la boîte de réception" onclick={close}></button>
<div
  class="inbox ui-glass"
  role="dialog"
  aria-modal="false"
  aria-labelledby="inbox-title"
  data-testid="inbox-panel"
  use:focusTrap
  use:escapeLayer={close}
>
  <header>
    <span class="mark" aria-hidden="true"><Icon name="inbox" size={18} /></span>
    <h2 id="inbox-title">Boîte de réception</h2>
    <button
      type="button"
      class="icon-button scheduled-entry"
      title="Messages programmés"
      aria-label={pendingSchedules > 0 ? `Messages programmés, ${pendingSchedules} en attente` : "Messages programmés"}
      data-testid="inbox-scheduled-drawer"
      onclick={() => {
        close();
        scheduledPanel.set({ placeId: null });
      }}
    >
      <Icon name="clock" size={16} />
      {#if pendingSchedules > 0}
        <span class="pending" aria-hidden="true" data-testid="inbox-scheduled-pending">{badgeLabel(pendingSchedules)}</span>
      {/if}
    </button>
    <button type="button" class="icon-button" title="Fermer (Échap)" aria-label="Fermer" onclick={close}>
      <Icon name="close" size={16} />
    </button>
  </header>
  <div class="ui-tabs" role="tablist" aria-label="Contenu de la boîte de réception">
    {#each TABS as entry (entry.id)}
      {@const count = entry.id === "unread" ? unread.length + scheduleFailures.length : entry.id === "mentions" ? mentionTotal : unseen}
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
      {#if scheduleFailures.length > 0}
        <ScheduledFailures
          failures={scheduleFailures}
          onopen={() => {
            close();
            scheduledPanel.set({ placeId: null });
          }}
        />
      {/if}
      <div class="toolbar">
        <span class="ui-hint">{unread.length === 0 ? "Rien à lire" : `${unread.length} conversation${unread.length > 1 ? "s" : ""}`}</span>
        <button
          type="button"
          class="button-quiet small"
          data-testid="inbox-mark-all"
          disabled={unread.length === 0 || acking}
          onclick={() => void markAll()}
        >
          <Icon name="check" size={14} />
          {acking ? "Marquage…" : "Tout marquer comme lu"}
        </button>
      </div>
      {#if unread.length === 0}
        <p class="ui-empty" data-testid="inbox-empty">Vous êtes à jour : aucun message non lu.</p>
      {:else}
        <ul>
          {#each unread as entry (entry.id)}
            {@const recent = fresh(entry)}
            <li class="item" class:muted={entry.muted} data-testid="inbox-unread-item" data-conversation={entry.id}>
              <div class="row">
                <button type="button" class="jump" onclick={() => openUnread(entry)}>
                  <Icon name={entry.kind === "dm" ? "at" : "hash"} size={14} />
                  <span class="title">{entry.title}</span>
                  <span class="place">{entry.place}</span>
                  {#if entry.muted}
                    <span class="quiet" title="Son coupé" data-testid="inbox-muted"><Icon name="bell-off" size={12} /></span>
                  {/if}
                  {#if entry.count > 0}
                    <span class="ui-badge live">{badgeLabel(entry.count)}</span>
                  {/if}
                </button>
                <button
                  type="button"
                  class="button-quiet small"
                  data-testid="inbox-mark-read"
                  title="Marquer cette conversation comme lue"
                  disabled={acking}
                  onclick={() => void markOne(entry)}
                >
                  Marquer comme lu
                </button>
              </div>
              {#each recent as message (message.id)}
                <button type="button" class="preview" onclick={() => openUnread(entry)}>
                  {@render who(message)}
                  <span class="what">{messageExcerpt($app, message, 140)}</span>
                  <time>{formatTime(message.id)}</time>
                </button>
              {/each}
            </li>
          {/each}
        </ul>
      {/if}
    {:else if tab === "mentions"}
      <div class="toolbar">
        <label class="filter" class:disabled={hereGuildId === null} title={hereName === null ? "Ouvrez un serveur pour filtrer" : `Seulement ${hereName}`}>
          <input
            type="checkbox"
            data-testid="inbox-only-here"
            disabled={hereGuildId === null}
            bind:checked={onlyHere}
          />
          Ce serveur uniquement
        </label>
        {#if mentionsBusy}
          <span class="ui-hint" role="status">Chargement…</span>
        {/if}
      </div>
      {#if mentionsError !== null}
        <p class="ui-alert" role="alert">{mentionsError}</p>
      {/if}
      {#if mentionsLoaded && mentions.length === 0 && mentionsError === null && !mentionsBusy}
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
                {@render who(entry.message)}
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
              <span class="place">{placeOf(entry)}</span>
              <span class="what">{messageExcerpt($app, entry.message, 180)}</span>
            </button>
            <div class="actions">
              <button
                type="button"
                class="button-quiet small"
                data-testid="inbox-mention-jump"
                onclick={() => openMention(entry)}
              >
                Aller au message
              </button>
            </div>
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
      {/if}
    {:else}
      <h3 class="section">Signets</h3>
      {#if bookmarksLoaded && bookmarks.length === 0}
        <p class="ui-empty" data-testid="inbox-empty">
          Aucun signet. Faites un clic droit sur un message puis « Ajouter aux signets ».
        </p>
      {:else if !bookmarksLoaded}
        <p class="ui-hint" role="status">Chargement…</p>
      {/if}
      <ul>
        {#each bookmarks as entry (entry.id)}
          <li class="item" data-testid="inbox-bookmark-item" data-message={entry.message.id}>
            <button type="button" class="mention" onclick={() => openBookmark(entry)}>
              <span class="meta">
                {@render who(entry.message)}
                <time>{formatTime(entry.message.id)}</time>
              </span>
              <span class="place">{placeOf(entry)}</span>
              <span class="what">{messageExcerpt($app, entry.message, 180)}</span>
            </button>
            <div class="actions">
              <button
                type="button"
                class="button-quiet small"
                data-testid="inbox-bookmark-jump"
                onclick={() => openBookmark(entry)}
              >
                Aller au message
              </button>
              <button
                type="button"
                class="button-quiet small danger"
                data-testid="inbox-bookmark-remove"
                onclick={() => dropBookmark(entry)}
              >
                Retirer
              </button>
            </div>
          </li>
        {/each}
      </ul>
      {#if bookmarksLoaded && !bookmarksComplete}
        <button
          type="button"
          class="button-quiet more"
          disabled={bookmarksBusy}
          onclick={() => void loadBookmarks(true)}
        >
          Charger plus
        </button>
      {/if}
      <h3 class="section">
        Rappels
        {#if unseen > 0}
          <span class="ui-badge accent">{badgeLabel(unseen)}</span>
        {/if}
      </h3>
      {#if reminders.length === 0}
        <p class="ui-empty" data-testid="inbox-reminders-empty">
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
    z-index: calc(var(--z-popover) + 20);
    border: 0;
    background: transparent;
    cursor: default;
  }
  .inbox {
    position: fixed;
    top: 56px;
    right: 16px;
    z-index: calc(var(--z-popover) + 21);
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
  .scheduled-entry {
    position: relative;
    flex: none;
  }
  .pending {
    position: absolute;
    top: 0;
    right: -2px;
    min-width: 1rem;
    padding: 0 4px;
    border-radius: var(--radius-pill);
    background-color: var(--accent);
    color: var(--text-on-accent);
    font-size: 0.625rem;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
    line-height: 1rem;
    text-align: center;
    pointer-events: none;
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
  .toolbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    min-height: 32px;
    padding: 0 4px 6px;
  }
  .toolbar .small {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
  .filter {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--text-normal);
    font-size: 0.8125rem;
    cursor: pointer;
  }
  .filter.disabled {
    color: var(--text-faint);
    cursor: default;
  }
  .section {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 10px 4px 6px;
    color: var(--text-muted);
    font-size: 0.75rem;
    font-weight: 700;
    letter-spacing: 0.02em;
    text-transform: uppercase;
  }
  .section:first-child {
    margin-top: 2px;
  }
  .item.muted .title {
    color: var(--text-muted);
  }
</style>
