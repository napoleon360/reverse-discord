<script lang="ts">
  import { formatField } from "../lib/formatAction";
  import { onDestroy, onMount, tick } from "svelte";
  import { absoluteUrl } from "../lib/api";
  import { display, spoilerHidden } from "../lib/displayPrefs";
  import type { Id } from "../lib/api";
  import type { ForumPost, ForumSort } from "../lib/forumView";
  import { createPost, forum, loadPosts, openForum, setFilter, updatePost } from "../lib/forum";
  import {
    DEFAULT_FILTER,
    FORUM_POST_TAGS_MAX,
    FORUM_TITLE_MAX,
    MEDIA_ACCEPT,
    MEDIA_FILES_MAX,
    adjacentPost,
    badgeLabel,
    featured,
    isGalleryKey,
    isMediaType,
    isVideo,
    mediaBadges,
    mediaDraftIssue,
    neighbour,
    replyWord,
    toggleTag,
  } from "../lib/forumView";
  import { threadPanel } from "../lib/panels";
  import { ATTACH_FILES, MANAGE_CHANNELS, MANAGE_MESSAGES, SEND_MESSAGES, grants } from "../lib/permissions";
  import { app, timeoutEnd } from "../lib/store";
  import ForumManagePanel from "./ForumManagePanel.svelte";
  import { mediaVeil, stranger } from "../lib/mediaVeil";
  import Icon from "./Icon.svelte";
  import TimeoutBanner from "./TimeoutBanner.svelte";

  type Props = { channelId: Id };
  type Draft = { file: File; preview: string | null; spoiler: boolean; sensitive: boolean };

  const SORTS: readonly { value: ForumSort; label: string }[] = [
    { value: "created", label: "Plus récentes" },
    { value: "activity", label: "Plus actives" },
  ];

  let { channelId }: Props = $props();

  let composing = $state(false);
  let managing = $state(false);
  let uncovered = $state<Record<string, boolean>>({});
  let title = $state("");
  let caption = $state("");
  let chosenTags = $state<Id[]>([]);
  let drafts = $state<Draft[]>([]);
  let busy = $state(false);
  let issue = $state<string | null>(null);
  let focusIndex = $state(0);
  let grid = $state<HTMLDivElement | null>(null);
  let picker = $state<HTMLInputElement | null>(null);

  const channel = $derived($app.channels.find((entry) => entry.id === channelId) ?? null);
  const permissions = $derived($app.channelPermissions);
  const silencedUntil = $derived($app.user === null ? null : timeoutEnd($app, $app.user.id));
  const canPost = $derived(grants(permissions, SEND_MESSAGES) && grants(permissions, ATTACH_FILES) && silencedUntil === null);
  const canModerate = $derived(grants(permissions, MANAGE_MESSAGES));
  const canManage = $derived(grants(permissions, MANAGE_CHANNELS));
  const tags = $derived($forum.info?.tags ?? []);
  const usableTags = $derived(tags.filter((tag) => canModerate || !tag.moderated));
  const requireTag = $derived($forum.info?.require_tag === true);
  const spoilerChannel = $derived(channel?.default_spoiler === true);
  const sections = $derived(featured($forum.posts));
  const ordered = $derived([...sections.pinned, ...sections.rest]);
  const openId = $derived(
    $threadPanel !== null && $threadPanel.channelId === channelId ? $threadPanel.threadId : null,
  );
  const openIndex = $derived(ordered.findIndex((post) => post.thread.id === openId));

  onMount(() => {
    void openForum(channelId, { ...DEFAULT_FILTER, sort: "created" });
  });

  onDestroy(() => {
    release(drafts);
  });

  function release(gone: readonly Draft[]): void {
    const previews = gone.flatMap((draft) => (draft.preview === null ? [] : [draft.preview]));
    if (previews.length > 0) {
      void tick().then(() => {
        for (const preview of previews) {
          URL.revokeObjectURL(preview);
        }
      });
    }
  }

  function open(post: ForumPost): void {
    threadPanel.set({ channelId, threadId: post.thread.id, starterId: post.thread.starter_message_id });
  }

  function step(direction: 1 | -1): void {
    const next = adjacentPost(ordered, openId, direction);
    if (next !== null) {
      open(next);
      focusIndex = ordered.indexOf(next);
      void focusTile(focusIndex);
    }
  }

  async function focusTile(index: number): Promise<void> {
    await tick();
    grid?.querySelectorAll<HTMLButtonElement>("[data-testid='media-tile']")[index]?.focus();
  }

  function columns(): number {
    if (grid === null) {
      return 1;
    }
    const template = getComputedStyle(grid).gridTemplateColumns;
    return template === "none" ? 1 : template.split(" ").filter((part) => part !== "").length;
  }

  function onGridKey(event: KeyboardEvent): void {
    if (!isGalleryKey(event.key) || ordered.length === 0) {
      return;
    }
    event.preventDefault();
    focusIndex = neighbour(focusIndex, event.key, columns(), ordered.length);
    void focusTile(focusIndex);
  }

  function pick(event: Event): void {
    const input = event.currentTarget as HTMLInputElement;
    const chosen = Array.from(input.files ?? []).map((file) => ({
      file,
      preview: file.type.startsWith("image/") ? URL.createObjectURL(file) : null,
      spoiler: false,
      sensitive: false,
    }));
    const kept = [...drafts, ...chosen].slice(0, MEDIA_FILES_MAX);
    release(chosen.filter((entry) => !kept.includes(entry)));
    drafts = kept;
    input.value = "";
    issue = null;
  }

  function drop(index: number): void {
    release(drafts.filter((_, position) => position === index));
    drafts = drafts.filter((_, position) => position !== index);
  }

  function veil(index: number, spoiler: boolean): void {
    drafts = drafts.map((draft, position) => (position === index ? { ...draft, spoiler } : draft));
  }

  function mark(index: number, sensitive: boolean): void {
    drafts = drafts.map((draft, position) => (position === index ? { ...draft, sensitive } : draft));
  }

  function covered(post: ForumPost): boolean {
    const author = post.thread.creator_id ?? null;
    return (
      post.cover !== undefined &&
      uncovered[post.thread.id] !== true &&
      mediaVeil($app.safety, {
        flagged: channel?.nsfw === true || post.cover.sensitive === true,
        own: author !== null && author === $app.user?.id,
        stranger: stranger($app, author),
      }) !== "none"
    );
  }

  function press(post: ForumPost): void {
    if (covered(post)) {
      uncovered = { ...uncovered, [post.thread.id]: true };
      return;
    }
    open(post);
  }

  function retry(): void {
    void loadPosts(ordered.length > 0);
  }

  function closeComposer(): void {
    release(drafts);
    drafts = [];
    title = "";
    caption = "";
    chosenTags = [];
    issue = null;
    composing = false;
  }

  async function publish(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    issue = mediaDraftIssue(
      drafts.map((draft) => draft.file),
      title,
      chosenTags.length,
      requireTag,
    );
    if (issue !== null || busy) {
      return;
    }
    busy = true;
    const created = await createPost(
      channelId,
      title,
      caption,
      chosenTags,
      drafts.map((draft) => draft.file),
      drafts.map((draft) => draft.spoiler),
      drafts.map((draft) => draft.sensitive),
    );
    busy = false;
    if (created !== null) {
      closeComposer();
      open(created);
    }
  }

  function tagName(id: Id): string {
    return tags.find((tag) => tag.id === id)?.name ?? "";
  }
</script>

<section class="gallery" aria-label={`Salon Médias ${channel?.name ?? ""}`} data-testid="media-gallery">
  {#if silencedUntil !== null}
    <TimeoutBanner until={silencedUntil} />
  {/if}
  <header class="toolbar">
    <div class="sorts" role="group" aria-label="Trier les publications">
      {#each SORTS as choice (choice.value)}
        <button
          type="button"
          class="chip"
          aria-pressed={$forum.filter.sort === choice.value}
          data-testid={`media-sort-${choice.value}`}
          onclick={() => setFilter({ sort: choice.value })}
        >
          {choice.label}
        </button>
      {/each}
    </div>
    <span class="grow"></span>
    {#if canManage}
      <button
        type="button"
        class="button-quiet"
        aria-expanded={managing}
        data-testid="media-manage"
        onclick={() => (managing = !managing)}
      >
        <Icon name="tag" size={16} /> Tags et réglages
      </button>
    {/if}
    <button
      type="button"
      class="button-primary"
      data-testid="media-new-post"
      disabled={!canPost}
      aria-expanded={composing}
      title={canPost ? "Nouvelle publication" : "Vous ne pouvez pas publier ici pour le moment"}
      onclick={() => (composing ? closeComposer() : (composing = true))}
    >
      <Icon name="plus" size={16} /> Nouvelle publication
    </button>
  </header>

  {#if tags.length > 0}
    <div class="chips" role="group" aria-label="Filtrer par tags">
      {#each tags as tag (tag.id)}
        <button
          type="button"
          class="chip"
          aria-pressed={$forum.filter.tags.includes(tag.id)}
          data-testid="media-tag-filter"
          onclick={() => setFilter({ tags: toggleTag($forum.filter.tags, tag.id) })}
        >
          {#if tag.emoji}<span aria-hidden="true">{tag.emoji}</span>{/if}{tag.name}
        </button>
      {/each}
    </div>
  {/if}

  {#if managing && canManage}
    <ForumManagePanel {channelId} info={$forum.info} noun="publication" />
  {/if}

  {#if composing}
    <form
      class="composer ui-glass"
      data-testid="media-composer"
      data-rcord-protected="compose"
      data-rcord-target="Nouvelle publication, visible de toutes les personnes qui lisent ce salon"
      onsubmit={publish}
    >
      <div class="picked">
        {#if drafts.length > 0}
          <div class="picked-list" role="list" aria-label="Fichiers choisis">
            {#each drafts as draft, index (draft.file)}
              <div class="picked-item" class:veiled={draft.spoiler || spoilerChannel} role="listitem">
                {#if draft.preview !== null}
                  <img src={draft.preview} alt="" />
                {:else}
                  <span class="picked-glyph" aria-hidden="true">
                    <Icon name={isMediaType(draft.file.type) ? "play" : "file"} size={20} />
                  </span>
                {/if}
                <span class="picked-name">{draft.file.name}</span>
                {#if !spoilerChannel}
                  <label class="picked-spoiler" title="Masquer ce fichier derrière un voile spoiler">
                    <input
                      type="checkbox"
                      checked={draft.spoiler}
                      aria-label={`Marquer ${draft.file.name} comme spoiler`}
                      data-testid="media-draft-spoiler"
                      onchange={(event) => veil(index, (event.currentTarget as HTMLInputElement).checked)}
                    />
                    <span>Spoiler</span>
                  </label>
                {/if}
                {#if channel?.nsfw !== true}
                  <label class="picked-spoiler" title="Média sensible : flouté chez les autres jusqu'à leur clic">
                    <input
                      type="checkbox"
                      checked={draft.sensitive}
                      aria-label={`Marquer ${draft.file.name} comme sensible`}
                      data-testid="media-draft-sensitive"
                      onchange={(event) => mark(index, (event.currentTarget as HTMLInputElement).checked)}
                    />
                    <span>Sensible</span>
                  </label>
                {/if}
                <button
                  type="button"
                  class="icon-button small"
                  aria-label={`Retirer ${draft.file.name}`}
                  onclick={() => drop(index)}
                >
                  <Icon name="close" size={14} />
                </button>
              </div>
            {/each}
          </div>
        {/if}
        {#if drafts.length < MEDIA_FILES_MAX}
          <button type="button" class="add-media" data-testid="media-pick" onclick={() => picker?.click()}>
            <Icon name="image" size={22} />
            <span>{drafts.length === 0 ? "Choisir des images ou des vidéos" : "Ajouter"}</span>
          </button>
        {/if}
      </div>
      <input
        bind:this={picker}
        class="sr-only"
        type="file"
        accept={MEDIA_ACCEPT}
        multiple
        tabindex="-1"
        aria-hidden="true"
        data-testid="media-files"
        onchange={pick}
      />
      <input
        class="ui-field"
        type="text"
        maxlength={FORUM_TITLE_MAX}
        placeholder="Titre (facultatif)"
        aria-label="Titre de la publication (facultatif)"
        data-testid="media-title"
        bind:value={title}
      />
      <textarea
        use:formatField
        class="ui-field"
        rows="2"
        placeholder="Légende (facultative)"
        aria-label="Légende de la publication (facultative)"
        data-testid="media-caption"
        bind:value={caption}
      ></textarea>
      {#if usableTags.length > 0}
        <div class="chips" role="group" aria-label={requireTag ? "Tags de la publication (au moins un)" : "Tags de la publication"}>
          {#each usableTags as tag (tag.id)}
            <button
              type="button"
              class="chip"
              aria-pressed={chosenTags.includes(tag.id)}
              disabled={!chosenTags.includes(tag.id) && chosenTags.length >= FORUM_POST_TAGS_MAX}
              data-testid="media-post-tag"
              onclick={() => (chosenTags = toggleTag(chosenTags, tag.id))}
            >
              {#if tag.emoji}<span aria-hidden="true">{tag.emoji}</span>{/if}{tag.name}
            </button>
          {/each}
        </div>
      {/if}
      {#if issue !== null}
        <p class="ui-alert danger" role="alert" data-testid="media-issue">{issue}</p>
      {/if}
      <div class="actions">
        <span class="ui-hint">
          Au moins une image ou une vidéo ; {MEDIA_FILES_MAX} fichiers au plus.{spoilerChannel ? " Salon spoiler : vos fichiers seront masqués." : ""}
        </span>
        <span class="grow"></span>
        <button type="button" class="button-quiet" onclick={closeComposer}>Annuler</button>
        <button type="submit" class="button-primary" data-testid="media-publish" disabled={busy}>
          {busy ? "Envoi…" : "Publier"}
        </button>
      </div>
    </form>
  {/if}

  {#if openIndex >= 0}
    <nav class="stepper" aria-label="Parcourir les publications" data-testid="media-stepper">
      <button
        type="button"
        class="icon-button"
        aria-label="Publication précédente"
        disabled={openIndex === 0}
        data-testid="media-previous"
        onclick={() => step(-1)}
      >
        <Icon name="chevron-left" size={18} />
      </button>
      <span aria-live="polite">Publication {openIndex + 1} sur {ordered.length}</span>
      <button
        type="button"
        class="icon-button"
        aria-label="Publication suivante"
        disabled={openIndex === ordered.length - 1}
        data-testid="media-next"
        onclick={() => step(1)}
      >
        <Icon name="chevron-right" size={18} />
      </button>
    </nav>
  {/if}

  <div
    class="grid"
    role={ordered.length > 0 ? "list" : undefined}
    aria-label={ordered.length > 0 ? "Publications" : undefined}
    aria-busy={$forum.loading}
    data-testid="media-grid"
    bind:this={grid}
  >
    {#each ordered as post, index (post.thread.id)}
      {@const cover = post.cover}
      {@const secret = covered(post)}
      {@const masked = !secret && spoilerHidden(post.spoiler === true, false, $display.chat.spoilers)}
      <div class="cell" class:featured={post.pinned} role="listitem">
        <button
          type="button"
          class="tile"
          class:veiled={masked}
          class:current={openId === post.thread.id}
          data-testid="media-tile"
          data-thread-id={post.thread.id}
          aria-current={openId === post.thread.id ? "true" : undefined}
          tabindex={index === focusIndex ? 0 : -1}
          onfocus={() => (focusIndex = index)}
          onkeydown={onGridKey}
          onclick={() => press(post)}
        >
          {#if secret}
            <span class="sensitive" data-testid="sensitive-media">
              <Icon name="eye-off" size={24} />
              <span>{$app.safety === null ? "Cliquer pour afficher ce média" : "Média sensible — Cliquer pour révéler"}</span>
            </span>
          {:else if cover !== undefined && isVideo(cover) && cover.thumb_url === null}
            <video src={`${absoluteUrl(cover.url) ?? ""}#t=0.1`} preload="metadata" muted playsinline tabindex="-1" aria-hidden="true"></video>
          {:else if cover !== undefined}
            <img
              src={absoluteUrl(cover.thumb_url ?? cover.url) ?? ""}
              alt=""
              loading="lazy"
              decoding="async"
              width={cover.width ?? undefined}
              height={cover.height ?? undefined}
            />
          {:else}
            <span class="placeholder" aria-hidden="true"><Icon name="image" size={28} /></span>
          {/if}
          <span class="caption">
            <span class="caption-title">{post.thread.name}</span>
            <span class="caption-meta">
              {#each post.tag_ids.slice(0, 2) as id (id)}
                <span class="mini-tag">{tagName(id)}</span>
              {/each}
              <span class="replies"
                ><Icon name="thread" size={12} />{post.thread.message_count}<span class="sr-only">
                  {replyWord(post.thread.message_count)}</span
                ></span
              >
            </span>
          </span>
          {#if masked}
            <span class="spoiler-tag"><Icon name="eye-off" size={14} />Spoiler</span>
          {/if}
          <span class="badges">
            {#if post.pinned}
              <span class="badge"><Icon name="pin" size={12} />Épinglée</span>
            {/if}
            {#each mediaBadges(post) as badge (badge)}
              <span class="badge" data-testid={`media-badge-${badge}`}>
                {#if badge === "video"}<Icon name="play" size={12} />{/if}{badgeLabel(badge, post.media_count ?? 0)}
              </span>
            {/each}
          </span>
        </button>
        {#if canModerate}
          <button
            type="button"
            class="icon-button small pin"
            aria-pressed={post.pinned}
            aria-label={post.pinned ? `Désépingler ${post.thread.name}` : `Épingler ${post.thread.name} en tête de la galerie`}
            title={post.pinned ? "Désépingler" : "Épingler en tête"}
            data-testid="media-pin"
            onclick={() => void updatePost(channelId, post.thread.id, { pinned: !post.pinned })}
          >
            <Icon name="pin" size={14} />
          </button>
        {/if}
      </div>
    {/each}
  </div>
  {#if $forum.failed && !$forum.loading}
    <div class="ui-alert danger load-failed" role="alert" data-testid="media-load-error">
      <span>
        {ordered.length === 0
          ? "La galerie n'a pas pu être chargée. Vérifiez votre connexion puis réessayez."
          : "Les publications suivantes n'ont pas pu être chargées. Vérifiez votre connexion puis réessayez."}
      </span>
      <button type="button" class="button-quiet" data-testid="media-retry" onclick={retry}>Réessayer</button>
    </div>
  {:else if ordered.length === 0}
    <p class="empty" role="status" data-testid="media-empty">
      {$forum.loading
        ? "Chargement de la galerie…"
        : $forum.filter.tags.length > 0
          ? "Aucune publication ne porte ces tags."
          : "Aucune publication pour le moment. Partagez la première image ou vidéo avec « Nouvelle publication »."}
    </p>
  {/if}
  {#if $forum.hasMore}
    <button type="button" class="button-quiet more" disabled={$forum.loading} onclick={() => void loadPosts(true)}>
      {$forum.loading ? "Chargement…" : "Afficher plus de publications"}
    </button>
  {/if}
</section>

<style>
  .gallery {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 10px;
    min-height: 0;
    padding: 12px 16px;
    overflow-y: auto;
  }
  .toolbar,
  .sorts,
  .chips,
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    align-items: center;
  }
  .grow {
    flex: 1;
  }
  .chip {
    display: inline-flex;
    gap: 4px;
    align-items: center;
    min-height: 30px;
    padding: 3px 12px;
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-pill);
    background-color: var(--surface-raised);
    color: var(--text-normal);
    font: inherit;
    font-size: 0.8125rem;
    cursor: pointer;
  }
  .chip[aria-pressed="true"] {
    border-color: var(--accent);
    background-color: var(--bg-accent-soft);
    color: var(--text-strong);
  }
  .chip:disabled {
    cursor: not-allowed;
    opacity: 0.6;
  }
  .composer {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px;
    border-radius: var(--radius-lg);
  }
  .picked,
  .picked-list {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .picked-item {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 4px;
    width: 96px;
  }
  .picked-item img,
  .picked-glyph {
    display: grid;
    place-items: center;
    width: 96px;
    height: 72px;
    border-radius: var(--radius-md);
    background-color: var(--surface-inset);
    color: var(--text-muted);
    object-fit: cover;
  }
  .picked-name {
    overflow: hidden;
    color: var(--text-muted);
    font-size: 0.75rem;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .picked-item .icon-button {
    position: absolute;
    top: 4px;
    right: 4px;
    background-color: var(--surface-raised);
  }
  .picked-item.veiled img {
    filter: blur(8px);
  }
  .picked-spoiler {
    display: inline-flex;
    gap: 4px;
    align-items: center;
    min-height: 24px;
    color: var(--text-muted);
    font-size: 0.75rem;
    font-weight: 600;
    cursor: pointer;
  }
  .picked-item.veiled .picked-spoiler {
    color: var(--text-accent);
  }
  .load-failed {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    align-items: center;
    justify-content: space-between;
    margin: 16px 0;
  }
  .add-media {
    display: flex;
    flex-direction: column;
    gap: 4px;
    align-items: center;
    justify-content: center;
    width: 96px;
    min-height: 72px;
    padding: 6px;
    border: 1px dashed var(--border-strong);
    border-radius: var(--radius-md);
    background: none;
    color: var(--text-muted);
    font: inherit;
    font-size: 0.75rem;
    text-align: center;
    cursor: pointer;
  }
  .add-media:hover {
    border-color: var(--accent);
    color: var(--text-strong);
  }
  textarea {
    resize: vertical;
  }
  .stepper {
    display: flex;
    gap: 8px;
    align-items: center;
    align-self: flex-start;
    padding: 2px 6px;
    border-radius: var(--radius-pill);
    background-color: var(--surface-raised);
    color: var(--text-muted);
    font-size: 0.8125rem;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(180px, 1fr));
    grid-auto-flow: dense;
    gap: 8px;
  }
  .cell {
    position: relative;
    min-width: 0;
  }
  .cell.featured {
    grid-column: span 2;
  }
  .tile {
    position: relative;
    display: block;
    width: 100%;
    aspect-ratio: 1;
    overflow: hidden;
    padding: 0;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    background-color: var(--surface-inset);
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .cell.featured .tile {
    aspect-ratio: 2;
  }
  .tile.current {
    border-color: var(--accent);
    box-shadow: 0 0 0 2px var(--accent);
  }
  .tile img,
  .tile video {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
    transition: transform 160ms var(--ease);
  }
  .tile:hover img,
  .tile:hover video {
    transform: scale(1.03);
  }
  .tile.veiled img,
  .tile.veiled video {
    filter: blur(22px);
    transform: scale(1.1);
  }
  .placeholder {
    display: grid;
    place-items: center;
    width: 100%;
    height: 100%;
    color: var(--text-faint);
  }
  .sensitive {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 8px;
    box-sizing: border-box;
    width: 100%;
    height: 100%;
    padding: 12px 12px 48px;
    background-color: var(--bg-tertiary);
    color: var(--text-normal);
    font-size: 0.8125rem;
    font-weight: 600;
    text-align: center;
  }
  .spoiler-tag {
    position: absolute;
    top: 50%;
    left: 50%;
    display: inline-flex;
    gap: 4px;
    align-items: center;
    padding: 4px 10px;
    border-radius: var(--radius-pill);
    background-color: var(--bg-spoiler);
    color: var(--text-normal);
    font-size: 0.8125rem;
    font-weight: 700;
    transform: translate(-50%, -50%);
  }
  .badges {
    position: absolute;
    top: 6px;
    left: 6px;
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .badge {
    display: inline-flex;
    gap: 3px;
    align-items: center;
    padding: 2px 6px;
    border-radius: var(--radius-xs);
    background-color: var(--rcord-stage-scrim);
    color: var(--rcord-stage-text);
    font-size: 0.6875rem;
    font-weight: 700;
  }
  .caption {
    position: absolute;
    right: 0;
    bottom: 0;
    left: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 18px 8px 6px;
    background: linear-gradient(transparent, var(--rcord-stage-scrim) 45%);
    color: var(--rcord-stage-text);
  }
  .caption-title {
    overflow: hidden;
    font-size: 0.8125rem;
    font-weight: 700;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .caption-meta {
    display: flex;
    gap: 6px;
    align-items: center;
    font-size: 0.6875rem;
  }
  .mini-tag {
    overflow: hidden;
    max-width: 6rem;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .replies {
    display: inline-flex;
    gap: 3px;
    align-items: center;
    margin-left: auto;
  }
  .pin {
    position: absolute;
    top: 6px;
    right: 6px;
    background-color: var(--surface-raised);
  }
  .pin[aria-pressed="true"] {
    color: var(--text-accent);
  }
  .empty {
    margin: 24px 0;
    color: var(--text-muted);
    text-align: center;
  }
  .more {
    align-self: center;
  }
  @media (max-width: 640px) {
    .gallery {
      padding: 10px;
    }
    .grid {
      grid-template-columns: repeat(auto-fill, minmax(140px, 1fr));
      gap: 6px;
    }
    .chip,
    .add-media {
      min-height: 44px;
    }
    .picked-spoiler {
      min-height: 44px;
    }
    .load-failed .button-quiet {
      min-height: 44px;
    }
    .pin {
      width: 44px;
      height: 44px;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .tile img,
    .tile video {
      transition: none;
    }
  }
</style>
