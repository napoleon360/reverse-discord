<script lang="ts">
  import { onMount } from "svelte";
  import { emojiUrl } from "../lib/api";
  import { customToken, searchCustom } from "../lib/emoji";
  import type { GuildEmojis } from "../lib/emoji";
  import type { StandardEmoji } from "../lib/emojiCatalog";
  import Icon from "./Icon.svelte";

  type Catalog = typeof import("../lib/emojiCatalog");

  type Props = {
    groups: GuildEmojis[];
    catalog: Catalog | null;
    onpick: (text: string) => void;
    onclose: () => void;
  };

  const SEARCH_LIMIT = 60;

  let { groups, catalog, onpick, onclose }: Props = $props();

  let search = $state("");
  let tab = $state<string>("custom");
  let input = $state<HTMLInputElement | undefined>(undefined);
  let root = $state<HTMLDivElement | undefined>(undefined);

  const needle = $derived(search.trim().replace(/^:|:$/g, ""));
  const customHits = $derived(needle === "" ? [] : searchCustom(groups, needle, SEARCH_LIMIT));
  const standardHits = $derived(
    needle === "" ? [] : (catalog?.searchStandard(needle, SEARCH_LIMIT) ?? []),
  );
  const categories = $derived(catalog?.EMOJI_CATEGORIES ?? []);
  const activeTab = $derived(
    tab === "custom" && groups.length === 0 ? (categories[0]?.id ?? "custom") : tab,
  );
  const visibleStandard = $derived(
    categories.find((category) => category.id === activeTab)?.emojis ?? [],
  );

  function pickStandard(emoji: StandardEmoji): void {
    onpick(emoji.char);
  }

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      onclose();
    }
  }

  function onOutside(event: PointerEvent): void {
    if (root !== undefined && event.target instanceof Node && !root.contains(event.target)) {
      const opener = (event.target as HTMLElement).closest?.("[data-testid='emoji-button']");
      if (opener === null || opener === undefined) {
        onclose();
      }
    }
  }

  onMount(() => {
    input?.focus();
  });
</script>

<svelte:window onpointerdown={onOutside} />

<div
  class="emoji-picker ui-glass"
  role="dialog"
  aria-label="Choisir un emoji"
  tabindex="-1"
  bind:this={root}
  onkeydown={onKey}
  data-testid="emoji-picker"
>
  <div class="search">
    <Icon name="search" size={16} />
    <input
      bind:this={input}
      bind:value={search}
      type="search"
      placeholder="Rechercher un emoji"
      aria-label="Rechercher un emoji"
      data-testid="emoji-search"
    />
  </div>

  {#if needle !== ""}
    <div class="grid" role="listbox" aria-label="Résultats">
      {#each customHits as hit (hit.emoji.id)}
        <button
          type="button"
          role="option"
          aria-selected="false"
          class="cell"
          title={`:${hit.emoji.name}: — ${hit.guild.name}`}
          onclick={() => onpick(customToken(hit.emoji))}
        >
          <img src={emojiUrl(hit.emoji.id, hit.emoji.animated)} alt={`:${hit.emoji.name}:`} loading="lazy" />
        </button>
      {/each}
      {#each standardHits as emoji (emoji.char)}
        <button
          type="button"
          role="option"
          aria-selected="false"
          class="cell glyph"
          title={`:${emoji.names[0]}:`}
          aria-label={`:${emoji.names[0]}:`}
          onclick={() => pickStandard(emoji)}
        >
          {emoji.char}
        </button>
      {/each}
      {#if customHits.length === 0 && standardHits.length === 0}
        <p class="empty">Aucun emoji ne correspond.</p>
      {/if}
    </div>
  {:else}
    <div class="tabs" role="tablist" aria-label="Catégories d'emojis">
      {#if groups.length > 0}
        <button
          type="button"
          role="tab"
          class="tab"
          aria-selected={activeTab === "custom"}
          title="Emojis de vos serveurs"
          onclick={() => (tab = "custom")}
          data-testid="emoji-tab-custom"
        >
          <Icon name="star" size={16} />
        </button>
      {/if}
      {#each categories as category (category.id)}
        <button
          type="button"
          role="tab"
          class="tab"
          aria-selected={activeTab === category.id}
          title={category.label}
          aria-label={category.label}
          onclick={() => (tab = category.id)}
        >
          {category.emojis[0]?.char}
        </button>
      {/each}
    </div>
    <div class="scroll">
      {#if activeTab === "custom"}
        {#each groups as group (group.guild.id)}
          <section aria-label={group.guild.name}>
            <h3>{group.guild.name}</h3>
            <div class="grid">
              {#each group.emojis as emoji (emoji.id)}
                <button
                  type="button"
                  class="cell"
                  title={`:${emoji.name}:`}
                  data-testid={`emoji-${emoji.name}`}
                  onclick={() => onpick(customToken(emoji))}
                >
                  <img src={emojiUrl(emoji.id, emoji.animated)} alt={`:${emoji.name}:`} loading="lazy" />
                </button>
              {/each}
            </div>
          </section>
        {/each}
      {:else if catalog === null}
        <p class="empty">Chargement…</p>
      {:else}
        <div class="grid">
          {#each visibleStandard as emoji (emoji.char)}
            <button
              type="button"
              class="cell glyph"
              title={`:${emoji.names[0]}:`}
              aria-label={`:${emoji.names[0]}:`}
              onclick={() => pickStandard(emoji)}
            >
              {emoji.char}
            </button>
          {/each}
        </div>
      {/if}
    </div>
  {/if}
</div>

<style>
  .emoji-picker {
    position: absolute;
    right: 16px;
    bottom: calc(100% - 8px);
    z-index: 6;
    display: flex;
    flex-direction: column;
    gap: 8px;
    box-sizing: border-box;
    width: min(352px, calc(100vw - 32px));
    height: min(380px, 60vh);
    padding: 10px;
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-xl);
    background-color: var(--surface-glass);
    box-shadow: var(--shadow-lg);
    backdrop-filter: blur(var(--blur));
  }
  .search {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 8px;
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-md);
    background-color: var(--bg-input);
    color: var(--text-faint);
  }
  .search input {
    flex: 1;
    min-width: 0;
    min-height: 0;
    padding: 0;
    border: 0;
    outline: none;
    box-shadow: none;
    background: transparent;
    color: var(--text-strong);
    font: inherit;
    font-size: 0.875rem;
  }
  .tabs {
    display: flex;
    gap: 2px;
    overflow-x: auto;
    border-bottom: 1px solid var(--border-subtle);
  }
  .tab {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 2rem;
    height: 2rem;
    border: 0;
    border-bottom: 2px solid transparent;
    background: transparent;
    color: var(--text-muted);
    font-size: 1.05rem;
    cursor: pointer;
  }
  .tab[aria-selected="true"] {
    border-bottom-color: var(--brand);
    color: var(--text-accent);
  }
  .scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
  }
  h3 {
    margin: 6px 4px 4px;
    color: var(--text-faint);
    font-size: 0.6875rem;
    font-weight: 700;
    letter-spacing: 0.04em;
    text-transform: uppercase;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(2.25rem, 1fr));
    gap: 2px;
    overflow-y: auto;
  }
  .cell {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    height: 2.25rem;
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    cursor: pointer;
  }
  .cell:hover,
  .cell:focus-visible {
    background-color: var(--bg-selected);
  }
  .cell img {
    width: 1.75rem;
    height: 1.75rem;
    object-fit: contain;
  }
  .glyph {
    font-size: 1.375rem;
    line-height: 1;
  }
  .empty {
    grid-column: 1 / -1;
    margin: 12px 4px;
    color: var(--text-faint);
    font-size: 0.8125rem;
  }
  @media (max-width: 767px) {
    .emoji-picker {
      right: 8px;
    }
    .cell {
      height: 44px;
    }
  }
</style>
