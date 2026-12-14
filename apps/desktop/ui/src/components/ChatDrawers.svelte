<script lang="ts">
  import { fly } from "svelte/transition";
  import type { Id, Message, SearchSort } from "../lib/api";
  import { app, closePins, jumpToMessage } from "../lib/store";
  import { searchMore } from "../lib/messageActions";
  import { coverConversation, layeredPanels } from "../lib/panelCover";
  import GuildMessage from "./GuildMessage.svelte";
  import Icon from "./Icon.svelte";

  type Props = {
    onjump: (message: Message) => void;
    ondismiss: () => void;
    onsort: (sort: SearchSort) => void;
  };

  let { onjump, ondismiss, onsort }: Props = $props();

  function jumpToHit(message: Message): void {
    onjump(message);
    if (message.thread_id === undefined && layeredPanels()) {
      ondismiss();
    }
  }

  function jumpToPin(message: Message): void {
    void jumpToMessage(message.channel_id, message.id);
    if (layeredPanels()) {
      closePins();
    }
  }

  function channelName(channelId: Id): string {
    return $app.channels.find((entry) => entry.id === channelId)?.name ?? "salon inconnu";
  }
</script>

{#if $app.search.open}
  <aside class="drawer ui-glass" aria-label="Résultats de recherche" transition:fly={{ x: 24, duration: 160 }} use:coverConversation>
    <header>
      <span class="drawer-mark" aria-hidden="true"><Icon name="search" size={16} /></span>
      <h3>
        {$app.search.loading && $app.search.hits.length === 0
          ? "Recherche…"
          : `${$app.search.total} résultat${$app.search.total > 1 ? "s" : ""}`}
      </h3>
      <button type="button" class="icon-button close" title="Fermer" aria-label="Fermer la recherche" onclick={ondismiss}>
        <Icon name="close" size={16} />
      </button>
    </header>
    <p class="query" data-testid="search-summary">
      {$app.search.label ?? `« ${$app.search.query} »`}
    </p>
    <div class="sort" role="group" aria-label="Trier les résultats">
      <button
        type="button"
        class:active={$app.search.sort === "relevance"}
        aria-pressed={$app.search.sort === "relevance"}
        onclick={() => onsort("relevance")}
      >
        Pertinence
      </button>
      <button
        type="button"
        class:active={$app.search.sort === "date"}
        aria-pressed={$app.search.sort === "date"}
        onclick={() => onsort("date")}
      >
        Plus récents
      </button>
    </div>
    <ul class="results">
      {#each $app.search.hits as hit (hit.message.id)}
        <li>
          <div class="result-meta">
            <span class="origin"><Icon name="hash" size={12} />{channelName(hit.message.channel_id)}</span>
            <button type="button" class="jump" onclick={() => jumpToHit(hit.message)}>
              {hit.message.thread_id === undefined ? "Aller au message" : "Ouvrir le fil"}
            </button>
          </div>
          <GuildMessage message={hit.message} interactive={false} />
        </li>
      {:else}
        {#if !$app.search.loading}
          <li class="empty">Aucun message ne correspond à cette recherche.</li>
        {/if}
      {/each}
    </ul>
    {#if $app.search.hits.length < $app.search.total}
      <button type="button" class="button-quiet more" disabled={$app.search.loading} onclick={() => void searchMore()}>
        {$app.search.loading ? "Chargement…" : "Afficher plus de résultats"}
      </button>
    {/if}
  </aside>
{:else if $app.pinsOpen}
  <aside class="drawer ui-glass" aria-label="Messages épinglés" transition:fly={{ x: 24, duration: 160 }} use:coverConversation>
    <header>
      <span class="drawer-mark" aria-hidden="true"><Icon name="pin" size={16} /></span>
      <h3>Messages épinglés</h3>
      <button
        type="button"
        class="icon-button close"
        title="Fermer"
        aria-label="Fermer les messages épinglés"
        onclick={closePins}
      >
        <Icon name="close" size={16} />
      </button>
    </header>
    <ul class="results">
      {#each $app.pins as message (message.id)}
        <li>
          <div class="result-meta">
            <span class="origin"><Icon name="pin" size={12} />{channelName(message.channel_id)}</span>
            <button type="button" class="jump" onclick={() => jumpToPin(message)}>
              Aller au message
            </button>
          </div>
          <GuildMessage {message} interactive={false} />
        </li>
      {:else}
        <li class="empty">Aucun message épinglé dans ce salon.</li>
      {/each}
    </ul>
  </aside>
{/if}

<style>
  .drawer {
    display: flex;
    flex: none;
    flex-direction: column;
    gap: 10px;
    box-sizing: border-box;
    width: clamp(320px, 45%, 380px);
    min-height: 0;
    margin: 8px 12px 12px 0;
    padding: 12px 0;
    overflow-y: auto;
    border-radius: var(--radius-lg);
    box-shadow: var(--shadow-md);
  }
  .drawer header {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 12px;
  }
  .drawer-mark {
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
  .drawer h3 {
    flex: 1;
    min-width: 0;
    margin: 0;
    color: var(--text-strong);
    font-size: 0.875rem;
    font-weight: 700;
  }
  .close {
    width: 1.75rem;
    height: 1.75rem;
  }
  .query {
    margin: 0;
    padding: 0 12px;
    overflow: hidden;
    color: var(--text-muted);
    font-size: 0.75rem;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .sort {
    display: flex;
    gap: 2px;
    margin: 0 12px;
    padding: 3px;
    border-radius: var(--radius-md);
    background-color: var(--surface-inset);
  }
  .sort button {
    flex: 1;
    padding: 5px 10px;
    border: 0;
    border-radius: var(--radius-sm);
    background-color: transparent;
    color: var(--text-muted);
    font-size: 0.75rem;
    font-weight: 600;
    cursor: pointer;
    transition:
      background-color var(--transition),
      color var(--transition);
  }
  .sort button:hover {
    color: var(--text-strong);
  }
  .sort button.active {
    background-color: var(--bg-selected-strong);
    color: var(--text-strong);
    box-shadow: var(--shadow-sm);
  }
  .results {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin: 0;
    padding: 0 8px;
    list-style: none;
  }
  .results li {
    overflow: hidden;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    background-color: var(--bg-primary);
    transition: border-color var(--transition);
  }
  .results li:hover {
    border-color: var(--border-strong);
  }
  .results li.empty {
    padding: 16px 12px;
    border-color: transparent;
    background-color: transparent;
    color: var(--text-faint);
    font-size: 0.8125rem;
    text-align: center;
  }
  .result-meta {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 6px 8px 0 12px;
    color: var(--text-faint);
    font-size: 0.6875rem;
    font-weight: 600;
  }
  .origin {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .jump {
    flex: none;
    padding: 3px 9px;
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-pill);
    background-color: var(--bg-hover);
    color: var(--text-normal);
    font-size: 0.6875rem;
    font-weight: 600;
    cursor: pointer;
    transition:
      border-color var(--transition),
      color var(--transition);
  }
  .jump:hover {
    border-color: var(--brand);
    color: var(--text-strong);
  }
  .more {
    flex: none;
    margin: 0 12px;
  }
  button:disabled {
    opacity: 0.45;
    cursor: default;
  }
  @media (max-width: 767px) {
    .drawer {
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
