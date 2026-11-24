<script lang="ts">
  import { onMount } from "svelte";
  import type { Id } from "../lib/api";
  import { displayName } from "../lib/format";
  import {
    AUTO_ARCHIVE_CHOICES,
    FORUM_POST_TAGS_MAX,
    FORUM_SORTS,
    FORUM_TAG_MAX,
    FORUM_TITLE_MAX,
    LAYOUT_KEY,
    activityLabel,
    postDraftIssue,
    readLayout,
    tagDraftIssue,
    toggleTag,
  } from "../lib/forumView";
  import type { ForumLayout, ForumPost, ForumSort, ForumTag } from "../lib/forumView";
  import { createPost, deleteTag, forum, loadPosts, openForum, saveTag, setAutoArchive, setFilter, updatePost } from "../lib/forum";
  import { threadPanel } from "../lib/panels";
  import { MANAGE_CHANNELS, MANAGE_MESSAGES, SEND_MESSAGES, grants } from "../lib/permissions";
  import { replyLabel } from "../lib/socialView";
  import { app, findUser, timeoutEnd } from "../lib/store";
  import Icon from "./Icon.svelte";
  import RcordSelect from "./RcordSelect.svelte";
  import TimeoutBanner from "./TimeoutBanner.svelte";

  type Props = { channelId: Id };

  let { channelId }: Props = $props();

  let layout = $state<ForumLayout>(readLayout(localStorage.getItem(LAYOUT_KEY)));
  let search = $state("");
  let composing = $state(false);
  let managing = $state(false);
  let title = $state("");
  let content = $state("");
  let chosenTags = $state<Id[]>([]);
  let files = $state<File[]>([]);
  let busy = $state(false);
  let issue = $state<string | null>(null);
  let tagName = $state("");
  let tagEmoji = $state("");
  let tagModerated = $state(false);
  let editingTag = $state<Id | null>(null);
  let now = $state(Date.now());
  let searchTimer: ReturnType<typeof setTimeout> | null = null;

  const channel = $derived($app.channels.find((entry) => entry.id === channelId) ?? null);
  const permissions = $derived($app.channelPermissions);
  const silencedUntil = $derived($app.user === null ? null : timeoutEnd($app, $app.user.id));
  const canPost = $derived(grants(permissions, SEND_MESSAGES) && silencedUntil === null);
  const canModerate = $derived(grants(permissions, MANAGE_MESSAGES));
  const canManage = $derived(grants(permissions, MANAGE_CHANNELS));
  const tags = $derived($forum.info?.tags ?? []);
  const usableTags = $derived(tags.filter((tag) => canModerate || !tag.moderated));

  onMount(() => {
    void openForum(channelId);
    const timer = setInterval(() => (now = Date.now()), 30_000);
    return () => {
      clearInterval(timer);
      if (searchTimer !== null) {
        clearTimeout(searchTimer);
      }
    };
  });

  function tagOf(id: Id): ForumTag | undefined {
    return tags.find((tag) => tag.id === id);
  }

  function chooseLayout(next: ForumLayout): void {
    layout = next;
    try {
      localStorage.setItem(LAYOUT_KEY, next);
    } catch {
      return;
    }
  }

  function typed(): void {
    if (searchTimer !== null) {
      clearTimeout(searchTimer);
    }
    searchTimer = setTimeout(() => setFilter({ search }), 250);
  }

  function open(post: ForumPost): void {
    threadPanel.set({ channelId, threadId: post.thread.id, starterId: post.thread.starter_message_id });
  }

  function author(post: ForumPost): string {
    return displayName(findUser($app, post.thread.creator_id), post.thread.creator_id);
  }

  function pickFiles(event: Event): void {
    const input = event.currentTarget as HTMLInputElement;
    files = [...files, ...Array.from(input.files ?? [])].slice(0, 10);
    input.value = "";
  }

  async function publish(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    issue = postDraftIssue(title, content, files.length, chosenTags.length);
    if (issue !== null || busy) {
      return;
    }
    busy = true;
    const created = await createPost(channelId, title, content, chosenTags, files);
    busy = false;
    if (created !== null) {
      composing = false;
      title = "";
      content = "";
      chosenTags = [];
      files = [];
      open(created);
    }
  }

  function editTag(tag: ForumTag | null): void {
    editingTag = tag?.id ?? null;
    tagName = tag?.name ?? "";
    tagEmoji = tag?.emoji ?? "";
    tagModerated = tag?.moderated ?? false;
    issue = null;
  }

  async function submitTag(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    issue = tagDraftIssue(tagName, tags, editingTag);
    if (issue !== null) {
      return;
    }
    if (await saveTag(channelId, editingTag, { name: tagName, emoji: tagEmoji, moderated: tagModerated })) {
      editTag(null);
    }
  }
</script>

<section class="forum" aria-label={`Forum ${channel?.name ?? ""}`} data-testid="forum-view">
  {#if silencedUntil !== null}
    <TimeoutBanner until={silencedUntil} />
  {/if}
  <header class="toolbar">
    <label class="search">
      <Icon name="search" size={16} />
      <input
        class="ui-field"
        type="search"
        placeholder="Rechercher un post par titre"
        aria-label="Rechercher un post par titre"
        data-testid="forum-search"
        bind:value={search}
        oninput={typed}
      />
    </label>
    <RcordSelect
      testid="forum-sort"
      label="Trier les posts"
      value={$forum.filter.sort}
      options={FORUM_SORTS.map((choice) => ({ value: choice.value, label: choice.label }))}
      onchange={(value: string) => setFilter({ sort: value as ForumSort })}
    />
    <div class="layout" role="group" aria-label="Affichage des posts">
      <button
        type="button"
        class="icon-button"
        aria-pressed={layout === "cards"}
        title="Vue en cartes"
        data-testid="forum-layout-cards"
        onclick={() => chooseLayout("cards")}
      >
        <Icon name="layout" size={16} />
      </button>
      <button
        type="button"
        class="icon-button"
        aria-pressed={layout === "list"}
        title="Vue en liste"
        data-testid="forum-layout-list"
        onclick={() => chooseLayout("list")}
      >
        <Icon name="filter" size={16} />
      </button>
    </div>
    {#if canManage}
      <button type="button" class="button-quiet" data-testid="forum-manage" onclick={() => (managing = !managing)}>
        <Icon name="tag" size={16} /> Tags
      </button>
    {/if}
    <button
      type="button"
      class="button-primary"
      data-testid="forum-new-post"
      disabled={!canPost}
      title={canPost ? "Nouveau post" : "Vous ne pouvez pas publier ici pour le moment"}
      onclick={() => {
        composing = !composing;
        issue = null;
      }}
    >
      <Icon name="plus" size={16} /> Nouveau post
    </button>
  </header>

  <div class="chips" role="group" aria-label="Filtrer par tags">
    {#each tags as tag (tag.id)}
      <button
        type="button"
        class="chip"
        aria-pressed={$forum.filter.tags.includes(tag.id)}
        data-testid="forum-tag-filter"
        data-tag-id={tag.id}
        onclick={() => setFilter({ tags: toggleTag($forum.filter.tags, tag.id) })}
      >
        {#if tag.emoji}<span aria-hidden="true">{tag.emoji}</span>{/if}{tag.name}
      </button>
    {/each}
    <button
      type="button"
      class="chip"
      aria-pressed={$forum.filter.archived}
      data-testid="forum-archived"
      onclick={() => setFilter({ archived: !$forum.filter.archived })}
    >
      Archivés
    </button>
  </div>

  {#if managing && canManage}
    <div class="panel ui-glass" data-testid="forum-tags-panel">
      <form class="tag-form" onsubmit={submitTag}>
        <input class="ui-field emoji" type="text" maxlength="32" placeholder="🙂" aria-label="Emoji du tag" bind:value={tagEmoji} />
        <input
          class="ui-field"
          type="text"
          maxlength={FORUM_TAG_MAX}
          placeholder="Nom du tag"
          aria-label="Nom du tag"
          data-testid="forum-tag-name"
          bind:value={tagName}
        />
        <label class="check">
          <input type="checkbox" bind:checked={tagModerated} data-testid="forum-tag-moderated" />
          Modérateurs uniquement
        </label>
        <button type="submit" class="button-primary ui-compact" data-testid="forum-tag-save">
          {editingTag === null ? "Ajouter" : "Enregistrer"}
        </button>
        {#if editingTag !== null}
          <button type="button" class="button-quiet ui-compact" onclick={() => editTag(null)}>Annuler</button>
        {/if}
      </form>
      <ul class="tag-list">
        {#each tags as tag (tag.id)}
          <li>
            <span>{tag.emoji ?? ""} {tag.name}{tag.moderated ? " · modérateurs" : ""}</span>
            <button type="button" class="icon-button small" title="Modifier" aria-label={`Modifier ${tag.name}`} onclick={() => editTag(tag)}>
              <Icon name="pencil" size={14} />
            </button>
            <button type="button" class="icon-button small" title="Supprimer" aria-label={`Supprimer ${tag.name}`} onclick={() => void deleteTag(channelId, tag.id)}>
              <Icon name="trash" size={14} />
            </button>
          </li>
        {/each}
      </ul>
      <label class="ui-form-label">
        Archivage après inactivité
        <RcordSelect
          testid="forum-auto-archive"
          value={String($forum.info?.auto_archive_secs ?? 259_200)}
          options={AUTO_ARCHIVE_CHOICES.map((choice) => ({ value: String(choice.value), label: choice.label }))}
          onchange={(value: string) => void setAutoArchive(channelId, Number(value))}
        />
      </label>
    </div>
  {/if}

  {#if composing}
    <form class="panel ui-glass composer" data-testid="forum-composer" onsubmit={publish}>
      <input
        class="ui-field"
        type="text"
        maxlength={FORUM_TITLE_MAX}
        placeholder="Titre du post"
        aria-label="Titre du post"
        data-testid="forum-post-title"
        bind:value={title}
      />
      <textarea
        class="ui-field"
        rows="4"
        placeholder="Premier message"
        aria-label="Premier message"
        data-testid="forum-post-content"
        bind:value={content}
      ></textarea>
      {#if usableTags.length > 0}
        <div class="chips" role="group" aria-label="Tags du post">
          {#each usableTags as tag (tag.id)}
            <button
              type="button"
              class="chip"
              aria-pressed={chosenTags.includes(tag.id)}
              disabled={!chosenTags.includes(tag.id) && chosenTags.length >= FORUM_POST_TAGS_MAX}
              data-testid="forum-post-tag"
              onclick={() => (chosenTags = toggleTag(chosenTags, tag.id))}
            >
              {#if tag.emoji}<span aria-hidden="true">{tag.emoji}</span>{/if}{tag.name}
            </button>
          {/each}
        </div>
      {/if}
      <div class="actions">
        <label class="button-quiet attach">
          <Icon name="paperclip" size={16} /> Joindre
          <input type="file" multiple class="sr-only" onchange={pickFiles} />
        </label>
        {#each files as file, index (index)}
          <span class="file">{file.name}</span>
        {/each}
        <span class="grow"></span>
        <button type="button" class="button-quiet" onclick={() => (composing = false)}>Annuler</button>
        <button type="submit" class="button-primary" data-testid="forum-post-publish" disabled={busy}>Publier</button>
      </div>
    </form>
  {/if}

  {#if issue !== null}
    <p class="ui-alert danger" role="alert">{issue}</p>
  {/if}

  <div class="posts" class:cards={layout === "cards"} data-testid="forum-posts" data-layout={layout}>
    {#each $forum.posts as post (post.thread.id)}
      <article class="post" class:pinned={post.pinned} data-testid="forum-post" data-thread-id={post.thread.id}>
        <button type="button" class="open" onclick={() => open(post)} aria-label={`Ouvrir le post ${post.thread.name}`}>
          <span class="title">
            {#if post.pinned}<Icon name="pin" size={14} />{/if}
            {#if post.locked}<Icon name="lock" size={14} />{/if}
            {post.thread.name}
          </span>
          {#if post.tag_ids.length > 0}
            <span class="post-tags">
              {#each post.tag_ids as id (id)}
                {@const tag = tagOf(id)}
                {#if tag}
                  <span class="chip small">{#if tag.emoji}<span aria-hidden="true">{tag.emoji}</span>{/if}{tag.name}</span>
                {/if}
              {/each}
            </span>
          {/if}
          {#if layout === "cards" && post.preview !== ""}
            <span class="preview">{post.preview}</span>
          {/if}
          <span class="meta">
            <span>{author(post)}</span>
            <span data-testid="forum-reply-count"><Icon name="thread" size={13} /> {replyLabel(post.thread.message_count)}</span>
            <span>{activityLabel(post.last_activity_at, now)}</span>
            {#if post.attachment_count > 0}
              <span><Icon name="paperclip" size={13} /> {post.attachment_count}</span>
            {/if}
          </span>
        </button>
        {#if canModerate}
          <span class="mod">
            <button
              type="button"
              class="icon-button small"
              aria-pressed={post.pinned}
              title={post.pinned ? "Désépingler" : "Épingler"}
              data-testid="forum-post-pin"
              onclick={() => void updatePost(channelId, post.thread.id, { pinned: !post.pinned })}
            >
              <Icon name="pin" size={14} />
            </button>
            <button
              type="button"
              class="icon-button small"
              aria-pressed={post.locked}
              title={post.locked ? "Déverrouiller" : "Verrouiller"}
              data-testid="forum-post-lock"
              onclick={() => void updatePost(channelId, post.thread.id, { locked: !post.locked })}
            >
              <Icon name="lock" size={14} />
            </button>
          </span>
        {/if}
      </article>
    {:else}
      <p class="empty" data-testid="forum-empty">
        {$forum.loading ? "Chargement des posts…" : "Aucun post ne correspond. Lancez la discussion avec « Nouveau post »."}
      </p>
    {/each}
  </div>
  {#if $forum.hasMore}
    <button type="button" class="button-quiet more" disabled={$forum.loading} onclick={() => void loadPosts(true)}>
      Afficher plus de posts
    </button>
  {/if}
</section>

<style>
  .forum {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 10px;
    min-height: 0;
    padding: 12px 16px;
    overflow-y: auto;
  }
  .toolbar {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    align-items: center;
  }
  .search {
    display: flex;
    flex: 1 1 220px;
    gap: 6px;
    align-items: center;
    color: var(--text-muted);
  }
  .search input {
    flex: 1;
  }
  .layout {
    display: flex;
    gap: 2px;
  }
  .layout [aria-pressed="true"] {
    background-color: var(--bg-accent-soft);
    color: var(--text-strong);
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .chip {
    display: inline-flex;
    gap: 4px;
    align-items: center;
    padding: 3px 10px;
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-pill);
    background-color: var(--surface-raised);
    color: var(--text-normal);
    font-size: 0.8125rem;
    cursor: pointer;
  }
  .chip[aria-pressed="true"] {
    border-color: var(--accent);
    background-color: var(--bg-accent-soft);
    color: var(--text-strong);
  }
  .chip.small {
    padding: 1px 8px;
    font-size: 0.75rem;
    cursor: default;
  }
  .panel {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px;
    border-radius: var(--radius-lg);
  }
  .tag-form {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    align-items: center;
  }
  .tag-form .emoji {
    width: 3.5rem;
  }
  .check {
    display: inline-flex;
    gap: 6px;
    align-items: center;
    color: var(--text-muted);
    font-size: 0.8125rem;
  }
  .tag-list {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .tag-list li {
    display: flex;
    gap: 6px;
    align-items: center;
  }
  .tag-list li span {
    flex: 1;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    align-items: center;
  }
  .attach {
    display: inline-flex;
    gap: 4px;
    align-items: center;
    cursor: pointer;
  }
  .file {
    color: var(--text-muted);
    font-size: 0.75rem;
  }
  .grow {
    flex: 1;
  }
  .posts {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .posts.cards {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(260px, 1fr));
    gap: 10px;
  }
  .post {
    position: relative;
    display: flex;
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-md);
    background-color: var(--surface-raised);
  }
  .post.pinned {
    border-color: var(--accent);
  }
  .open {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
    padding: 10px 12px;
    border: 0;
    background: none;
    color: inherit;
    text-align: left;
    cursor: pointer;
  }
  .open:hover {
    background-color: var(--bg-hover);
  }
  .title {
    display: flex;
    gap: 6px;
    align-items: center;
    color: var(--text-strong);
    font-weight: 700;
  }
  .post-tags {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .preview {
    display: -webkit-box;
    overflow: hidden;
    color: var(--text-muted);
    font-size: 0.875rem;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    -webkit-box-orient: vertical;
  }
  .meta {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
    color: var(--text-faint);
    font-size: 0.75rem;
  }
  .meta span {
    display: inline-flex;
    gap: 3px;
    align-items: center;
  }
  .mod {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 6px;
  }
  .empty {
    color: var(--text-muted);
  }
  .more {
    align-self: center;
  }
</style>
