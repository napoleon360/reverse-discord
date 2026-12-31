<script lang="ts">
  import { onMount, untrack } from "svelte";
  import * as api from "../lib/apiAll";
  import type { Bookmark } from "../lib/apiAll";
  import { accentColor, compareIds, displayName } from "../lib/format";
  import { relink, relinked } from "../lib/relink";
  import {
    app,
    authorBadge,
    dmTitle,
    findUser,
    mentionContext,
    revealDmMessage,
    revealMessage,
    run,
  } from "../lib/store";
  import Icon from "./Icon.svelte";
  import RichMessage from "./RichMessage.svelte";

  const PAGE = 50;

  let items = $state.raw<Bookmark[]>([]);
  let loading = $state(false);
  let complete = $state(false);
  let loaded = $state(false);

  const signature = $derived($app.bookmarkKeys.map((key) => key.id).join(","));

  async function load(reset: boolean): Promise<void> {
    if (loading) {
      return;
    }
    loading = true;
    const before = reset || items.length === 0 ? null : items[items.length - 1].id;
    const page = await run(() => api.listBookmarks(before, PAGE));
    loading = false;
    loaded = true;
    if (page === undefined) {
      return;
    }
    complete = page.length < PAGE;
    if (reset) {
      items = page;
      return;
    }
    const known = new Set(items.map((item) => item.id));
    items = [...items, ...page.filter((item) => !known.has(item.id))];
  }

  onMount(() => {
    void load(true);
  });

  $effect(() => {
    const ids = new Set(signature === "" ? [] : signature.split(","));
    untrack(() => {
      if (!loaded) {
        return;
      }
      if (items.some((item) => !ids.has(item.id))) {
        items = items.filter((item) => ids.has(item.id));
      }
      const known = new Set(items.map((item) => item.id));
      const newest = items[0]?.id;
      const fresh = [...ids].some(
        (id) => !known.has(id) && (newest === undefined || compareIds(id, newest) > 0),
      );
      if (fresh) {
        void load(true);
      }
    });
  });

  function origin(item: Bookmark): string {
    if (item.kind === "dm") {
      const channel = $app.dms.find((entry) => entry.id === item.message.dm_id);
      return channel === undefined ? "Message privé" : dmTitle($app, channel);
    }
    const guild = $app.guilds.find((entry) => entry.id === item.guild_id)?.name ?? "Serveur";
    const channel = $app.channelIndex.find((entry) => entry.id === item.message.channel_id);
    return channel === undefined ? guild : `${guild} · #${channel.name}`;
  }

  function jump(item: Bookmark): void {
    if (item.kind === "dm") {
      void revealDmMessage(item.message.dm_id, item.message.id);
    } else {
      void revealMessage(item.guild_id, item.message.channel_id, item.message.id);
    }
  }

  function refresh(item: Bookmark): Promise<boolean> {
    const { id } = item.message;
    return relink(item.message, (files) => {
      items = items.map((entry) => ({ ...entry, message: relinked(entry.message, id, files) }) as Bookmark);
    });
  }

  async function forget(item: Bookmark): Promise<void> {
    const removed = await run(async () => {
      await api.removeBookmark(item.id);
      return true;
    });
    if (removed === true) {
      items = items.filter((entry) => entry.id !== item.id);
      app.update((state) => ({
        ...state,
        bookmarkKeys: state.bookmarkKeys.filter((key) => key.id !== item.id),
      }));
    }
  }
</script>

<header class="saved-header ui-glass">
  <h2><Icon name="bookmark" size={20} /><span>Signets</span></h2>
  <span class="count">{$app.bookmarkKeys.length} / 1000</span>
</header>

<div class="saved" data-testid="saved-messages">
  <ul class="items">
    {#each items as item (item.id)}
      {@const message = item.message}
      {@const author = findUser($app, message.author_id)}
      {@const file =
        item.attachment_id === null
          ? null
          : ((message.attachments ?? []).find((entry) => entry.id === item.attachment_id) ?? null)}
      {@const spoiled = "spoiler" in message && message.spoiler === true}
      {@const hiddenFile = file !== null && (spoiled || file.spoiler === true)}
      <li data-testid="saved-item">
        <div class="meta">
          <span class="origin">
            <Icon name={item.kind === "dm" ? "at" : "hash"} size={12} />{origin(item)}
          </span>
          {#if file !== null}
            <span class="file-tag" data-testid="saved-file">
              <Icon name="file" size={12} />{hiddenFile ? "Fichier masqué" : file.filename}
            </span>
          {/if}
          <button type="button" class="jump" data-testid="saved-jump" onclick={() => jump(item)}>
            Aller au message
          </button>
          <button
            type="button"
            class="icon-button forget"
            title="Retirer"
            aria-label={`Retirer ${file === null ? "ce message" : hiddenFile ? "ce fichier" : file.filename} des signets`}
            data-testid="saved-remove"
            onclick={() => void forget(item)}
          >
            <Icon name="trash" size={14} />
          </button>
        </div>
        <RichMessage
          id={message.id}
          content={message.content}
          edited={message.edited}
          attachments={file === null ? (message.attachments ?? []) : [file]}
          authorId={message.author_id}
          adult={"channel_id" in message && $app.channelIndex.some((entry) => entry.id === message.channel_id && entry.nsfw === true)}
          authorName={displayName(author, message.author_id)}
          avatarUrl={author?.avatar_url ?? null}
          accent={accentColor(message.author_id)}
          badge={authorBadge($app, message)}
          context={mentionContext($app, message)}
          poll={message.poll ?? null}
          embeds={file === null ? message.embeds : undefined}
          embedsSuppressed={message.embeds_suppressed === true}
          linkPreviews={$app.showEmbeds}
          veiled={spoiled}
          onrefresh={() => refresh(item)}
        />
      </li>
    {:else}
      {#if loaded && !loading}
        <li class="empty">
          Aucun message enregistré. Utilisez le bouton <Icon name="bookmark" size={14} /> d'un message
          ou d'un fichier pour le retrouver ici depuis n'importe quel appareil.
        </li>
      {/if}
    {/each}
  </ul>
  {#if loaded && !complete && items.length > 0}
    <button type="button" class="button-quiet more" disabled={loading} onclick={() => void load(false)}>
      {loading ? "Chargement…" : "Afficher plus"}
    </button>
  {/if}
</div>

<style>
  .saved-header {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    box-sizing: border-box;
    min-height: var(--header-height);
    margin: 8px 12px 0;
    padding: 0 14px;
    border-radius: var(--radius-lg);
  }

  h2 {
    display: flex;
    gap: 8px;
    align-items: center;
    margin: 0;
    font-size: 1rem;
    color: var(--text-strong);
  }

  .count {
    color: var(--text-faint);
    font-size: 0.8rem;
    font-variant-numeric: tabular-nums;
  }

  .saved {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 10px;
    min-height: 0;
    padding: 12px;
    overflow-y: auto;
  }

  .items {
    display: grid;
    gap: 10px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .items li {
    padding: 6px;
    border: 1px solid var(--border-faint);
    border-radius: var(--radius-md);
    background: var(--surface-inset);
  }

  .meta {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    align-items: center;
    padding: 0 4px 4px;
    font-size: 0.8rem;
    color: var(--text-muted);
  }

  .origin,
  .file-tag {
    display: inline-flex;
    gap: 4px;
    align-items: center;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .origin {
    flex: 1;
  }

  .file-tag {
    color: var(--text-accent);
  }

  .jump {
    flex: none;
    padding: 2px 8px;
    border: 0;
    border-radius: var(--radius-sm);
    background: var(--bg-hover);
    color: var(--text-link);
    cursor: pointer;
  }

  .forget {
    width: 28px;
    height: 28px;
  }

  .empty {
    color: var(--text-muted);
  }

  .more {
    align-self: center;
  }
</style>
