<script lang="ts">
  import { absoluteUrl } from "../lib/api";
  import { linkCards, readEmbeds } from "../lib/embeds";
  import type { LinkSource } from "../lib/embeds";
  import { openLightbox } from "../lib/lightbox";
  import type { LightboxItem } from "../lib/lightbox";
  import EmbedCard from "./EmbedCard.svelte";

  type Props = {
    embeds: readonly unknown[];
    links: readonly LinkSource[];
    onsuppress?: () => void;
  };

  let { embeds, links, onsuppress }: Props = $props();

  const cards = $derived(linkCards(readEmbeds(embeds), links));

  function zoom(url: string): void {
    const items: LightboxItem[] = [];
    for (const card of cards) {
      const src = absoluteUrl(card.embed?.thumbnail?.url);
      if (card.embed !== null && src !== null) {
        items.push({
          key: card.url,
          src,
          fallback: null,
          original: card.url,
          name: card.embed.title ?? card.host,
          download: false,
        });
      }
    }
    openLightbox(items, url);
  }
</script>

{#if cards.length > 0}
  <div class="previews" data-testid="embed-list">
    {#each cards as card (card.url)}
      <EmbedCard
        url={card.url}
        host={card.host}
        path={card.path}
        embed={card.embed}
        {onsuppress}
        onzoom={() => zoom(card.url)}
      />
    {/each}
  </div>
{/if}

<style>
  .previews {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 6px;
    margin-top: 6px;
  }
</style>
