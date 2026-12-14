<script lang="ts">
  import { tick } from "svelte";
  import { CLASS_META, frenchSan, moveLabel } from "../../../lib/games/chessReviewView";
  import type { ReviewPly } from "../../../lib/games/chessReviewView";
  import ClassBadge from "./ClassBadge.svelte";

  type Props = { plies: ReviewPly[]; current: number; onjump: (index: number) => void };

  let { plies, current, onjump }: Props = $props();

  let list = $state<HTMLOListElement | null>(null);

  const rows = $derived.by(() => {
    const found: Array<{ number: number; white: number | null; black: number | null }> = [];
    plies.forEach((ply, index) => {
      const last = found[found.length - 1];
      if (last !== undefined && last.number === ply.moveNumber && ply.side === "black" && last.black === null) {
        last.black = index;
      } else {
        found.push({ number: ply.moveNumber, white: ply.side === "white" ? index : null, black: ply.side === "black" ? index : null });
      }
    });
    return found;
  });

  $effect(() => {
    const index = current;
    void tick().then(() => {
      const item = list?.querySelector<HTMLElement>(`[data-index="${index}"]`) ?? null;
      if (list === null || item === null) {
        return;
      }
      const top = item.offsetTop;
      if (top < list.scrollTop) {
        list.scrollTop = top;
      } else if (top + item.offsetHeight > list.scrollTop + list.clientHeight) {
        list.scrollTop = top + item.offsetHeight - list.clientHeight;
      }
    });
  });
</script>

{#snippet cell(index: number | null, filler: string)}
  {#if index === null}
    <span class="empty" aria-hidden="true">{filler}</span>
  {:else}
    {@const ply = plies[index]}
    {#if ply !== undefined}
      <button
        type="button"
        class="move"
        class:active={index === current}
        aria-current={index === current ? "step" : undefined}
        aria-label={`${moveLabel(ply.moveNumber, ply.side, ply.san)}${ply.cls === null ? "" : `, ${CLASS_META[ply.cls].label}`}`}
        data-index={index}
        data-class={ply.cls ?? ""}
        data-testid="review-move"
        onclick={() => onjump(index)}
      >
        <span class="san">{frenchSan(ply.san)}</span>
        {#if ply.cls !== null && ply.cls !== "good" && ply.cls !== "excellent"}
          <ClassBadge cls={ply.cls} size="xs" spoken={false} />
        {/if}
      </button>
    {/if}
  {/if}
{/snippet}

<ol class="moves" aria-label="Coups annotés" bind:this={list} data-testid="review-moves">
  {#each rows as row, position (position)}
    <li class="row">
      <span class="number" aria-hidden="true">{row.number}.</span>
      {@render cell(row.white, "…")}
      {@render cell(row.black, "")}
    </li>
  {/each}
</ol>

<style>
  .moves {
    position: relative;
    display: flex;
    flex-direction: column;
    max-height: var(--review-moves-height, 260px);
    overflow-y: auto;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .row {
    display: grid;
    grid-template-columns: 36px minmax(0, 1fr) minmax(0, 1fr);
    align-items: center;
    gap: 4px;
    padding: 1px 0;
  }
  .row:nth-child(odd) {
    background-color: var(--rcord-surface-inset);
  }
  .number {
    padding-left: 6px;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
    font-variant-numeric: tabular-nums;
  }
  .move {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    min-height: 28px;
    padding: 2px 8px;
    border: 0;
    border-radius: var(--rcord-radius-sm);
    background: none;
    color: var(--rcord-text-normal);
    font: inherit;
    font-weight: 600;
    text-align: left;
    cursor: pointer;
  }
  .move:hover {
    background-color: var(--rcord-bg-hover);
  }
  .move.active {
    background-color: var(--rcord-bg-accent-soft);
    color: var(--rcord-text-strong);
  }
  .move:focus-visible {
    outline: 2px solid var(--rcord-focus-ring);
    outline-offset: -2px;
  }
  .san {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .empty {
    padding: 2px 8px;
    color: var(--rcord-text-muted);
  }
  @media (max-width: 767px) {
    .move {
      min-height: 44px;
    }
  }
</style>
