<script lang="ts">
  import { tick } from "svelte";
  import { fly } from "svelte/transition";
  import type { Message, ThreadInfo } from "../lib/api";
  import { threadPanel } from "../lib/panels";
  import type { ThreadView } from "../lib/panels";
  import { MANAGE_CHANNELS, MANAGE_MESSAGES, SEND_MESSAGES, grants } from "../lib/permissions";
  import { THREAD_NAME_MAX, defaultThreadName, replyLabel } from "../lib/socialView";
  import { app, messageExcerpt } from "../lib/store";
  import {
    closeThreads,
    createThread,
    deleteThreadMessage,
    sendThreadMessage,
    showThreads,
    threadState,
    updateThread,
  } from "../lib/threads";
  import GuildMessage from "./GuildMessage.svelte";
  import Icon from "./Icon.svelte";

  type Props = { view: ThreadView };

  let { view }: Props = $props();

  const CONTENT_MAX = 4000;

  let name = $state("");
  let draft = $state("");
  let busy = $state(false);
  let renaming = $state(false);
  let renamed = $state("");
  let scroller = $state<HTMLElement | null>(null);

  const starter = $derived(
    view.starterId === null
      ? null
      : ($app.messages.find((entry) => entry.id === view.starterId) ?? null),
  );
  const thread = $derived($threadState.thread);
  const forum = $derived($app.channels.find((entry) => entry.id === view.channelId)?.kind === "forum");
  const creating = $derived(view.threadId === null && view.starterId !== null);
  const listing = $derived(view.threadId === null && view.starterId === null);
  const canSend = $derived(grants($app.channelPermissions, SEND_MESSAGES));
  const canManage = $derived(
    thread !== null &&
      (thread.creator_id === $app.user?.id || grants($app.channelPermissions, MANAGE_CHANNELS)),
  );
  const canModerate = $derived(grants($app.channelPermissions, MANAGE_MESSAGES));
  const active = $derived($threadState.list.filter((entry) => !entry.archived));
  const archived = $derived($threadState.list.filter((entry) => entry.archived));

  $effect(() => {
    void showThreads(view.channelId, view.threadId);
  });

  $effect(() => {
    name = starter === null ? "" : defaultThreadName(starter.content);
  });

  $effect(() => {
    void $threadState.messages.length;
    void tick().then(() => {
      if (scroller !== null) {
        scroller.scrollTop = scroller.scrollHeight;
      }
    });
  });

  function open(entry: ThreadInfo): void {
    threadPanel.set({ channelId: view.channelId, threadId: entry.id, starterId: null });
  }

  function back(): void {
    renaming = false;
    threadPanel.set({ channelId: view.channelId, threadId: null, starterId: null });
  }

  async function create(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (view.starterId === null || name.trim() === "" || busy) {
      return;
    }
    busy = true;
    await createThread(view.channelId, view.starterId, name);
    busy = false;
  }

  async function send(): Promise<void> {
    const content = draft.trim();
    if (thread === null || content === "" || busy) {
      return;
    }
    busy = true;
    if (await sendThreadMessage(thread.id, content)) {
      draft = "";
    }
    busy = false;
  }

  function onDraftKey(event: KeyboardEvent): void {
    if (event.key === "Enter" && !event.shiftKey && !event.isComposing) {
      event.preventDefault();
      void send();
    }
  }

  function startRename(): void {
    renamed = thread?.name ?? "";
    renaming = true;
  }

  async function rename(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (thread === null || renamed.trim() === "") {
      return;
    }
    if (await updateThread(thread.id, { name: renamed.trim() })) {
      renaming = false;
    }
  }

  function mayDelete(message: Message): boolean {
    return message.author_id === $app.user?.id || canModerate;
  }
</script>

{#snippet row(entry: ThreadInfo)}
  <li>
    <button type="button" class="thread-row" data-testid="thread-row" onclick={() => open(entry)}>
      <span class="row-name">{entry.name}</span>
      <span class="row-meta">{replyLabel(entry.message_count)}</span>
    </button>
  </li>
{/snippet}

<aside
  class="panel ui-glass"
  aria-label="Fils de discussion"
  data-testid="thread-panel"
  transition:fly={{ x: 24, duration: 160 }}
>
  <header>
    {#if !listing && !creating}
      <button
        type="button"
        class="icon-button small"
        title="Tous les fils"
        aria-label="Revenir à la liste des fils"
        data-testid="thread-back"
        onclick={back}
      >
        <Icon name="chevron-left" size={16} />
      </button>
    {:else}
      <span class="mark" aria-hidden="true"><Icon name="thread" size={16} /></span>
    {/if}
    <h3 data-testid="thread-title">
      {#if creating}
        Nouveau fil
      {:else if listing}
        Fils du salon
      {:else}
        {thread?.name ?? "Fil"}
      {/if}
    </h3>
    {#if thread !== null && canManage && !renaming}
      <button
        type="button"
        class="icon-button small"
        title="Renommer le fil"
        aria-label="Renommer le fil"
        data-testid="thread-rename"
        onclick={startRename}
      >
        <Icon name="pencil" size={15} />
      </button>
      <button
        type="button"
        class="icon-button small"
        title={thread.archived ? "Rouvrir le fil" : "Archiver le fil"}
        aria-label={thread.archived ? "Rouvrir le fil" : "Archiver le fil"}
        aria-pressed={thread.archived}
        data-testid="thread-archive"
        onclick={() => void updateThread(thread.id, { archived: !thread.archived })}
      >
        <Icon name={thread.archived ? "refresh" : "folder"} size={15} />
      </button>
    {/if}
    <button
      type="button"
      class="icon-button small"
      title="Fermer"
      aria-label="Fermer les fils"
      data-testid="thread-close"
      onclick={closeThreads}
    >
      <Icon name="close" size={16} />
    </button>
  </header>

  {#if creating}
    <form class="create" onsubmit={create}>
      {#if starter !== null}
        <p class="excerpt">{messageExcerpt($app, starter)}</p>
      {/if}
      <label class="ui-label" for="thread-name">Nom du fil</label>
      <input
        id="thread-name"
        class="ui-field"
        type="text"
        maxlength={THREAD_NAME_MAX}
        required
        data-testid="thread-name"
        bind:value={name}
      />
      <p class="ui-hint">Les réponses du fil restent à part du salon.</p>
      <button
        type="submit"
        class="button-primary"
        data-testid="thread-create"
        disabled={busy || name.trim() === "" || !canSend}
      >
        Créer le fil
      </button>
    </form>
  {:else if listing}
    <div class="scroll">
      {#if $threadState.loading && $threadState.list.length === 0}
        <p class="empty">Chargement…</p>
      {:else if $threadState.list.length === 0}
        <p class="empty" data-testid="thread-empty">
          Aucun fil dans ce salon. Ouvrez le menu d'un message et choisissez « Créer un fil ».
        </p>
      {:else}
        {#if active.length > 0}
          <p class="ui-label group">Fils actifs</p>
          <ul class="threads">
            {#each active as entry (entry.id)}
              {@render row(entry)}
            {/each}
          </ul>
        {/if}
        {#if archived.length > 0}
          <p class="ui-label group">Fils archivés</p>
          <ul class="threads">
            {#each archived as entry (entry.id)}
              {@render row(entry)}
            {/each}
          </ul>
        {/if}
      {/if}
    </div>
  {:else}
    {#if renaming && thread !== null}
      <form class="rename" onsubmit={rename}>
        <input
          class="ui-field"
          type="text"
          maxlength={THREAD_NAME_MAX}
          required
          aria-label="Nom du fil"
          data-testid="thread-rename-input"
          bind:value={renamed}
        />
        <button type="submit" class="button-primary ui-compact">Renommer</button>
        <button type="button" class="button-quiet ui-compact" onclick={() => (renaming = false)}>
          Annuler
        </button>
      </form>
    {/if}
    {#if thread !== null}
      <p class="count" data-testid="thread-count">
        {replyLabel($threadState.messages.length)}{thread.archived ? " · archivé" : ""}
      </p>
    {/if}
    {#if forum && starter !== null && thread !== null}
      <div class="starter" data-testid="forum-post-starter">
        <GuildMessage message={starter} interactive={false} />
      </div>
    {/if}
    <div class="scroll" bind:this={scroller}>
      {#if $threadState.loading && $threadState.messages.length === 0}
        <p class="empty">Chargement…</p>
      {:else if thread === null}
        <p class="empty">Ce fil n'est plus accessible.</p>
      {:else}
        <ul class="replies">
          {#each $threadState.messages as message (message.id)}
            <li data-testid="thread-message">
              <GuildMessage {message} interactive={false} />
              {#if mayDelete(message)}
                <button
                  type="button"
                  class="icon-button small remove"
                  title="Supprimer ce message"
                  aria-label="Supprimer ce message du fil"
                  onclick={() => void deleteThreadMessage(message)}
                >
                  <Icon name="trash" size={14} />
                </button>
              {/if}
            </li>
          {:else}
            <li class="empty">Aucune réponse pour l'instant.</li>
          {/each}
        </ul>
      {/if}
    </div>
    {#if thread !== null}
      {#if thread.archived && !forum}
        <p class="closed" data-testid="thread-archived">
          Ce fil est archivé : rouvrez-le pour y répondre.
        </p>
      {:else if canSend}
        <form
          class="composer"
          onsubmit={(event) => {
            event.preventDefault();
            void send();
          }}
        >
          <textarea
            class="ui-field"
            rows="2"
            maxlength={CONTENT_MAX}
            placeholder={`Répondre dans ${thread.name}`}
            aria-label="Message du fil"
            data-testid="thread-input"
            bind:value={draft}
            onkeydown={onDraftKey}
          ></textarea>
          <button
            type="submit"
            class="icon-button"
            title="Envoyer"
            aria-label="Envoyer dans le fil"
            data-testid="thread-send"
            disabled={busy || draft.trim() === ""}
          >
            <Icon name="send" size={18} />
          </button>
        </form>
      {/if}
    {/if}
  {/if}
</aside>

<style>
  .panel {
    display: flex;
    flex: none;
    flex-direction: column;
    gap: 10px;
    box-sizing: border-box;
    width: min(400px, 45%);
    min-height: 0;
    margin: 8px 12px 12px 0;
    padding: 12px 0;
    overflow: hidden;
    border-radius: var(--radius-lg);
    box-shadow: var(--shadow-md);
  }
  header {
    display: flex;
    flex: none;
    align-items: center;
    gap: 6px;
    padding: 0 12px;
  }
  .mark {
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
    overflow: hidden;
    color: var(--text-strong);
    font-size: 0.875rem;
    font-weight: 700;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .small {
    width: 1.75rem;
    height: 1.75rem;
  }
  .scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
  }
  .create,
  .rename {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 0 12px;
  }
  .rename {
    flex-direction: row;
    align-items: center;
  }
  .excerpt {
    margin: 0;
    padding: 8px 10px;
    overflow: hidden;
    border-left: 2px solid var(--brand);
    border-radius: var(--radius-sm);
    background-color: var(--surface-inset);
    color: var(--text-muted);
    font-size: 0.8125rem;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .starter {
    margin: 0 8px;
    border-bottom: 1px solid var(--border-muted);
  }
  .count,
  .closed {
    margin: 0;
    padding: 0 12px;
    color: var(--text-muted);
    font-size: 0.75rem;
  }
  .closed {
    padding: 8px 12px;
    color: var(--text-warning);
  }
  .group {
    padding: 4px 12px;
  }
  .threads,
  .replies {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .threads {
    padding: 0 6px 8px;
  }
  .thread-row {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 10px;
    width: 100%;
    padding: 8px;
    border: 0;
    border-radius: var(--radius-md);
    background-color: transparent;
    color: var(--text-normal);
    text-align: left;
    cursor: pointer;
  }
  .thread-row:hover {
    background-color: var(--bg-hover);
    color: var(--text-strong);
  }
  .row-name {
    overflow: hidden;
    font-size: 0.875rem;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .row-meta {
    flex: none;
    color: var(--text-faint);
    font-size: 0.75rem;
  }
  .replies li {
    position: relative;
  }
  .remove {
    position: absolute;
    top: 6px;
    right: 8px;
    opacity: 0;
  }
  .replies li:hover .remove,
  .remove:focus-visible {
    opacity: 1;
  }
  .empty {
    margin: 0;
    padding: 16px 12px;
    color: var(--text-faint);
    font-size: 0.8125rem;
    text-align: center;
  }
  .composer {
    display: flex;
    flex: none;
    align-items: flex-end;
    gap: 6px;
    padding: 0 12px;
  }
  .composer textarea {
    flex: 1;
    min-width: 0;
    resize: none;
    font: inherit;
  }
  @media (max-width: 767px) {
    .panel {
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
