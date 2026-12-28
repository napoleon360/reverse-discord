<script lang="ts">
  import { absoluteUrl } from "../lib/api";
  import type { Id } from "../lib/api";
  import { mediaVeil, stranger } from "../lib/mediaVeil";
  import { embedsHeld } from "../lib/dataSaver";
  import { app } from "../lib/store";
  import { linkCards, readEmbeds } from "../lib/embeds";
  import type { LinkSource } from "../lib/embeds";
  import { leadsToInvite } from "../lib/inviteCover";
  import { openLightbox } from "../lib/lightbox";
  import type { LightboxItem } from "../lib/lightbox";
  import { streamer } from "../lib/streamerMode";
  import EmbedCard from "./EmbedCard.svelte";

  type Props = {
    embeds: readonly unknown[];
    links: readonly LinkSource[];
    authorId?: Id | null;
    adult?: boolean;
    onsuppress?: () => void;
  };

  let { embeds, links, authorId = null, adult = false, onsuppress }: Props = $props();

  const cards = $derived(linkCards(readEmbeds(embeds), links).filter((card) => !($streamer.hideInvites && leadsToInvite(card.url))));
  let revealed = $state(false);
  let uncovered = $state<Record<string, boolean>>({});
  const veil = $derived(
    mediaVeil($app.safety, {
      flagged: adult,
      own: authorId !== null && authorId === $app.user?.id,
      stranger: stranger($app, authorId),
    }),
  );
  const held = $derived(embedsHeld($app.settings.ui.data_saver_mode === true, revealed));

  function zoom(url: string): void {
    const items: LightboxItem[] = [];
    for (const card of cards) {
      const src = absoluteUrl(card.embed?.thumbnail?.url);
      if (card.embed !== null && src !== null && (veil === "none" || uncovered[card.url] === true)) {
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

{#if cards.length > 0 && held}
  <button type="button" class="saver-preview" data-testid="data-saver-embeds" onclick={() => (revealed = true)}>
    {cards.length} aperçu{cards.length > 1 ? "s" : ""} masqué{cards.length > 1 ? "s" : ""} · économie de données · Cliquer pour charger
  </button>
{:else if cards.length > 0}
  <div class="previews" data-testid="embed-list">
    {#each cards as card (card.url)}
      <EmbedCard
        url={card.url}
        host={card.host}
        path={card.path}
        embed={card.embed}
        veil={uncovered[card.url] === true ? "none" : veil}
        onuncover={() => (uncovered = { ...uncovered, [card.url]: true })}
        {onsuppress}
        onzoom={() => zoom(card.url)}
      />
    {/each}
  </div>
{/if}

<style>
  .saver-preview {
    margin-top: 6px;
    padding: 6px 10px;
    border: 1px dashed var(--border-subtle);
    border-radius: var(--radius-md);
    background: var(--bg-secondary);
    color: var(--text-muted);
    font: inherit;
    font-size: 0.8125rem;
    cursor: pointer;
  }
  .saver-preview:hover {
    color: var(--text-normal);
    border-color: var(--brand);
  }
  .previews {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 6px;
    margin-top: 6px;
  }
</style>
