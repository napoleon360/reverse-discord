<script lang="ts">
  import type { Id } from "../../lib/api";
  import { ordinal } from "../../lib/games/partyView";
  import Icon from "../Icon.svelte";

  type Row = { userId: Id; score: number; rank: number; detail: string };

  type Props = {
    rows: Row[];
    selfId: Id | null;
    nameOf: (userId: Id | null) => string;
    testid: string;
  };

  let { rows, selfId, nameOf, testid }: Props = $props();

  const podium = $derived(rows.slice(0, 3));
</script>

<section class="podium" aria-label="Classement final" data-testid={testid}>
  <ol class="steps">
    {#each podium as row, index (row.userId)}
      <li class={`step place${index + 1}`} class:self={row.userId === selfId} data-testid={`${testid}-place`} data-user={row.userId}>
        <span class="medal" aria-hidden="true">
          {#if row.rank === 1}
            <Icon name="crown" size={16} />
          {:else}
            {row.rank}
          {/if}
        </span>
        <span class="who">{nameOf(row.userId)}{row.userId === selfId ? " (vous)" : ""}</span>
        <span class="score">{row.score} pts</span>
        <span class="sr-only">, {ordinal(row.rank)}</span>
      </li>
    {/each}
  </ol>
  {#if rows.length > 0}
    <ol class="table" aria-label="Classement complet">
      {#each rows as row (row.userId)}
        <li class:self={row.userId === selfId}>
          <span class="rank">{ordinal(row.rank)}</span>
          <span class="who">{nameOf(row.userId)}</span>
          <span class="detail">{row.detail}</span>
          <span class="score">{row.score}</span>
        </li>
      {/each}
    </ol>
  {/if}
</section>

<style>
  .podium {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-width: 0;
  }
  .steps {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    align-items: end;
    gap: 8px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .step {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    min-width: 0;
    padding: 10px 8px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-surface-raised);
  }
  .place1 {
    order: 2;
    padding-block: 18px;
    border-color: var(--rcord-accent);
    background-color: var(--rcord-bg-accent-faint);
  }
  .place2 {
    order: 1;
    padding-block: 14px;
  }
  .place3 {
    order: 3;
  }
  .medal {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 28px;
    height: 28px;
    border-radius: 50%;
    color: var(--rcord-text-on-accent);
    background-color: var(--rcord-accent);
    font-weight: var(--rcord-font-weight-bold);
    font-variant-numeric: tabular-nums;
  }
  .who {
    max-width: 100%;
    overflow: hidden;
    color: var(--rcord-text-strong);
    font-weight: var(--rcord-font-weight-semibold);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .score {
    color: var(--rcord-text-muted);
    font-variant-numeric: tabular-nums;
  }
  .self .who {
    color: var(--rcord-text-accent);
  }
  .table {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .table li {
    display: grid;
    grid-template-columns: 3.5ch minmax(0, 1fr) auto auto;
    align-items: center;
    gap: 8px;
    padding: 4px 8px;
    border-radius: var(--rcord-radius-sm);
  }
  .table li.self {
    background-color: var(--rcord-bg-accent-faint);
  }
  .rank,
  .detail {
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
    font-variant-numeric: tabular-nums;
  }
  .table .who {
    color: var(--rcord-text-normal);
    font-weight: var(--rcord-font-weight-medium);
  }
</style>
