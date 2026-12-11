<script lang="ts">
  import { appearance } from "../lib/appearance";
  import { cssColor, readableNameColor, tagBadgeUrl } from "../lib/cosmeticIds";
  import type { WornTag } from "../lib/cosmeticIds";
  import { openTagCard } from "../lib/tagCard";

  type Props = { tag: WornTag; inert?: boolean };

  let { tag, inert = false }: Props = $props();

  const badge = $derived(tagBadgeUrl(tag.badge));
  const tint = $derived(cssColor(readableNameColor(tag.color, $appearance.theme, 3)));

  function open(event: MouseEvent): void {
    event.stopPropagation();
    openTagCard(tag, event.currentTarget as HTMLElement);
  }
</script>

{#snippet face()}
  {#if badge !== null}
    <span class="badge" aria-hidden="true" style:--tag-mask={`url("${badge}")`}></span>
  {/if}
  <span class="text">{tag.text}</span>
{/snippet}

{#if inert}
  <span class="tag-pill" title={`Tag de serveur ${tag.text}`} data-testid="tag-pill" style:--tag-tint={tint}>
    {@render face()}
  </span>
{:else}
  <button
    type="button"
    class="tag-pill"
    aria-label={`Tag de serveur ${tag.text}`}
    aria-haspopup="dialog"
    data-testid="tag-pill"
    style:--tag-tint={tint}
    onclick={open}
  >
    {@render face()}
  </button>
{/if}

<style>
  .tag-pill {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 3px;
    min-width: 0;
    height: 18px;
    margin: 0;
    padding: 0 5px;
    border: 1px solid var(--tag-tint);
    border-radius: 4px;
    background-color: var(--rcord-bg-secondary);
    color: var(--rcord-text-strong);
    font: inherit;
    font-size: 0.6875rem;
    font-weight: 700;
    letter-spacing: 0.02em;
    line-height: 1;
    vertical-align: middle;
    cursor: pointer;
    transition: background-color 120ms cubic-bezier(0.2, 0, 0, 1);
  }
  span.tag-pill {
    cursor: inherit;
  }
  button.tag-pill:hover {
    background-color: var(--rcord-bg-hover);
  }
  button.tag-pill:active {
    background-color: var(--rcord-bg-selected);
  }
  .tag-pill:focus-visible {
    outline: 2px solid var(--rcord-focus-ring, var(--text-accent));
    outline-offset: 1px;
  }
  .badge {
    width: 11px;
    height: 11px;
    background-color: var(--tag-tint);
    mask: var(--tag-mask) center / contain no-repeat;
  }
  .text {
    font-variant-numeric: tabular-nums;
  }
  @media (forced-colors: active) {
    .tag-pill {
      border-color: ButtonText;
    }
    .badge {
      background-color: ButtonText;
    }
  }
</style>
