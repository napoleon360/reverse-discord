<script lang="ts">
  import type { DmMessage, SearchSort } from "../lib/api";
  import { closeDmSearch, dmSearchMore, resortDmSearch } from "../lib/dmSearch";
  import { accentColor, displayName } from "../lib/format";
  import { app, authorBadge, dmTitle, findUser, hushed, mentionContext, revealDmMessage } from "../lib/store";
  import Icon from "./Icon.svelte";
  import IgnoredMessage from "./IgnoredMessage.svelte";
  import { relink, relinked } from "../lib/relink";
  import RichMessage from "./RichMessage.svelte";

  const search = $derived($app.dmSearch);
  const heading = $derived(
    search.loading && search.hits.length === 0
      ? "Recherche…"
      : `${search.total} résultat${search.total > 1 ? "s" : ""}`,
  );

  function origin(message: DmMessage): string {
    const channel = $app.dms.find((entry) => entry.id === message.dm_id);
    return channel === undefined ? "conversation" : dmTitle($app, channel);
  }

  function refresh(message: DmMessage): Promise<boolean> {
    return relink(message, (files) => {
      app.update((state) => ({
        ...state,
        dmSearch: {
          ...state.dmSearch,
          hits: state.dmSearch.hits.map((hit) => ({ ...hit, message: relinked(hit.message, message.id, files) })),
        },
      }));
    });
  }

  function sortBy(sort: SearchSort): void {
    if (sort !== search.sort) {
      void resortDmSearch(sort);
    }
  }
</script>

<aside
  class="results-panel"
  aria-label="Résultats de recherche dans les messages privés"
  data-testid="dm-search-results"
>
  <header>
    <span class="mark" aria-hidden="true"><Icon name="search" size={16} /></span>
    <h3 aria-live="polite">{heading}</h3>
    <button
      type="button"
      class="icon-button close"
      title="Fermer"
      aria-label="Fermer la recherche"
      onclick={closeDmSearch}
    >
      <Icon name="close" size={16} />
    </button>
  </header>
  <p class="query">
    « {search.query} »{search.dmId === null ? " dans tous les messages privés" : ""}
  </p>
  <div class="sort" role="group" aria-label="Trier les résultats">
    <button
      type="button"
      class:active={search.sort === "relevance"}
      aria-pressed={search.sort === "relevance"}
      onclick={() => sortBy("relevance")}
    >
      Pertinence
    </button>
    <button
      type="button"
      class:active={search.sort === "date"}
      aria-pressed={search.sort === "date"}
      onclick={() => sortBy("date")}
    >
      Plus récents
    </button>
  </div>
  <ul class="hits">
    {#each search.hits as hit (hit.message.id)}
      {@const author = findUser($app, hit.message.author_id)}
      {#snippet found()}
        <RichMessage
          id={hit.message.id}
          content={hit.message.content}
          edited={hit.message.edited}
          attachments={hit.message.attachments ?? []}
          authorId={hit.message.author_id}
          authorName={displayName(author, hit.message.author_id)}
          avatarUrl={author?.avatar_url ?? null}
          accent={accentColor(hit.message.author_id)}
          badge={authorBadge($app, hit.message)}
          context={mentionContext($app, hit.message)}
          poll={hit.message.poll ?? null}
          embeds={hit.message.embeds}
          embedsSuppressed={hit.message.embeds_suppressed === true}
          linkPreviews={$app.showEmbeds}
          onrefresh={() => refresh(hit.message)}
        />
      {/snippet}
      <li>
        <div class="meta">
          <span class="origin"><Icon name="at" size={12} />{origin(hit.message)}</span>
          <button
            type="button"
            class="jump"
            data-testid="dm-search-jump"
            onclick={() => void revealDmMessage(hit.message.dm_id, hit.message.id)}
          >
            Aller au message
          </button>
        </div>
        {#if hushed($app, hit.message)}
          <IgnoredMessage>{@render found()}</IgnoredMessage>
        {:else}
          {@render found()}
        {/if}
      </li>
    {:else}
      {#if !search.loading}
        <li class="empty">Aucun message privé ne correspond à cette recherche.</li>
      {/if}
    {/each}
  </ul>
  {#if search.hits.length < search.total}
    <button
      type="button"
      class="button-quiet more"
      disabled={search.loading}
      onclick={() => void dmSearchMore()}
    >
      {search.loading ? "Chargement…" : "Afficher plus de résultats"}
    </button>
  {/if}
</aside>

<style>
  .results-panel {
    display: flex;
    flex: 1;
    flex-direction: column;
    box-sizing: border-box;
    width: 100%;
    min-height: 0;
    padding: 4px 12px 12px;
    gap: 8px;
    overflow-y: auto;
  }

  header {
    display: flex;
    gap: 8px;
    align-items: center;
  }

  .mark {
    display: inline-flex;
    color: var(--text-accent);
  }

  h3 {
    flex: 1;
    margin: 0;
    font-size: 0.95rem;
    color: var(--text-strong);
  }

  .query {
    margin: 0;
    color: var(--text-muted);
    overflow-wrap: anywhere;
  }

  .sort {
    display: flex;
    gap: 6px;
  }

  .sort button {
    padding: 4px 10px;
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-pill);
    background: transparent;
    color: var(--text-muted);
    cursor: pointer;
  }

  .sort button.active {
    border-color: var(--accent);
    background: var(--bg-accent-soft);
    color: var(--text-strong);
  }

  .hits {
    display: grid;
    gap: 8px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .hits li {
    padding: 6px;
    border: 1px solid var(--border-faint);
    border-radius: var(--radius-md);
    background: var(--surface-inset);
  }

  .meta {
    display: flex;
    gap: 8px;
    align-items: center;
    justify-content: space-between;
    padding: 0 4px 4px;
    font-size: 0.8rem;
    color: var(--text-muted);
  }

  .origin {
    display: inline-flex;
    gap: 4px;
    align-items: center;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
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

  .empty {
    color: var(--text-muted);
  }

  .more {
    align-self: center;
  }
</style>
