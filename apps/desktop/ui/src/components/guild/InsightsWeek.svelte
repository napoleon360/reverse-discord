<script lang="ts">
  import { WEEKDAYS, cellAfter, heat, hourCount, hourName } from "../../lib/insights";

  type Props = { hours: number[]; step: number };

  let { hours, step }: Props = $props();

  let chosen = $state<number | null>(null);
  let resting = $state(0);
  let table = $state<HTMLTableElement | null>(null);

  const highest = $derived(Math.max(0, ...hours));

  function move(event: KeyboardEvent, cell: number): void {
    const next = cellAfter(cell, event.key);
    if (next === null) {
      return;
    }
    event.preventDefault();
    resting = next;
    table?.querySelector<HTMLElement>(`[data-cell="${next}"]`)?.focus();
  }
</script>

<div class="week">
  <table role="grid" bind:this={table} aria-label="Messages par jour de la semaine et par heure, à votre heure" onpointerleave={() => (chosen = null)}>
    <thead>
      <tr>
        <td></td>
        {#each { length: 24 } as _, hour (hour)}
          <th scope="col"><span class:quiet={hour % 6 !== 0}>{hour}</span><span class="sr-only"> h</span></th>
        {/each}
      </tr>
    </thead>
    <tbody>
      {#each WEEKDAYS as weekday, day (weekday)}
        <tr>
          <th scope="row"><span aria-hidden="true">{weekday.slice(0, 3)}</span><span class="sr-only">{weekday}</span></th>
          {#each { length: 24 } as _, hour (hour)}
            {@const cell = day * 24 + hour}
            <td
              role="gridcell"
              class={`level-${heat(hours[cell] ?? 0, highest)}`}
              tabindex={resting === cell ? 0 : -1}
              data-cell={cell}
              aria-label={`${hourName(cell)} : ${hourCount(hours[cell] ?? 0, step)}`}
              onpointerenter={() => (chosen = cell)}
              onfocus={() => {
                resting = cell;
                chosen = cell;
              }}
              onblur={() => (chosen = null)}
              onkeydown={(event) => move(event, cell)}
            ></td>
          {/each}
        </tr>
      {/each}
    </tbody>
  </table>
  {#if chosen !== null}
    {@const place = (((chosen % 24) + 0.5) / 24) * 100}
    <p
      class="bubble"
      style:left={`${place}%`}
      style:transform={`translateX(-${place}%)`}
      style:bottom={`${((7 - Math.floor(chosen / 24)) / 8) * 100 + 2}%`}
      aria-hidden="true"
      data-testid="insights-week-bubble"
    >
      <strong>{hourName(chosen)}</strong>
      <span>{hourCount(hours[chosen] ?? 0, step)}</span>
    </p>
  {/if}
</div>
<p class="scale" aria-hidden="true">
  <span>Moins</span>
  {#each { length: 5 } as _, level (level)}
    <span class={`swatch level-${level}`}></span>
  {/each}
  <span>Plus</span>
</p>

<style>
  .week {
    position: relative;
  }
  table {
    width: 100%;
    border-spacing: 2px;
    table-layout: fixed;
  }
  th {
    padding: 0;
    color: var(--rcord-text-muted);
    font-size: 0.6875rem;
    font-weight: 400;
    font-variant-numeric: tabular-nums;
    text-align: center;
  }
  thead td,
  th[scope="row"] {
    width: 32px;
    padding: 0 4px 0 0;
    text-align: left;
  }
  td[role="gridcell"] {
    height: 20px;
    padding: 0;
    border-radius: 2px;
  }
  td:focus-visible {
    outline: 2px solid var(--rcord-text-strong);
    outline-offset: 1px;
  }
  .quiet {
    visibility: hidden;
  }
  .level-0 {
    background-color: var(--rcord-bg-selected);
  }
  .level-1 {
    background-color: color-mix(in srgb, var(--rcord-text-accent) 35%, var(--rcord-bg-selected));
  }
  .level-2 {
    background-color: color-mix(in srgb, var(--rcord-text-accent) 58%, var(--rcord-bg-selected));
  }
  .level-3 {
    background-color: color-mix(in srgb, var(--rcord-text-accent) 80%, var(--rcord-bg-selected));
  }
  .level-4 {
    background-color: var(--rcord-text-accent);
  }
  .bubble {
    position: absolute;
    z-index: 1;
    display: flex;
    flex-direction: column;
    box-sizing: border-box;
    width: max-content;
    max-width: 100%;
    margin: 0;
    padding: 6px 10px;
    border: 1px solid var(--rcord-border-strong);
    border-radius: 6px;
    background-color: var(--rcord-bg-floating);
    color: var(--rcord-text-normal);
    font-size: 0.75rem;
    pointer-events: none;
  }
  .bubble strong {
    color: var(--rcord-text-strong);
  }
  .scale {
    display: flex;
    align-items: center;
    gap: 4px;
    margin: 0;
    color: var(--rcord-text-muted);
    font-size: 0.6875rem;
  }
  .swatch {
    width: 14px;
    height: 14px;
    border-radius: 2px;
  }
</style>
