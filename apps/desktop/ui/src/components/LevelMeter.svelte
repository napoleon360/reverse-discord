<script lang="ts">
  type Props = {
    value: number;
    label: string;
    testid: string;
    marker?: number | null;
    segments?: number;
  };

  let { value, label, testid, marker = null, segments = 32 }: Props = $props();

  const bounded = $derived(Number.isFinite(value) ? Math.min(Math.max(value, 0), 1) : 0);
  const lit = $derived(Math.round(bounded * segments));
  const gate = $derived(marker === null ? 0 : Math.round(Math.min(Math.max(marker, 0), 1) * segments));
  const cells = $derived(Array.from({ length: segments }, (_, index) => index));
</script>

<div
  class="meter"
  role="meter"
  aria-label={label}
  aria-valuemin="0"
  aria-valuemax="100"
  aria-valuenow={Math.round(bounded * 100)}
  data-testid={testid}
  data-lit={lit}
>
  {#each cells as index (index)}
    <span class="segment" class:lit={index < lit} class:quiet={index < gate} class:edge={marker !== null && index === gate}
    ></span>
  {/each}
</div>

<style>
  .meter {
    display: flex;
    flex: 1;
    align-items: stretch;
    gap: 2px;
    min-width: 0;
    height: 1.5rem;
  }
  .segment {
    flex: 1;
    min-width: 2px;
    border-radius: 2px;
    background-color: var(--bg-selected);
    transition: background-color 60ms linear;
  }
  .segment.lit {
    background-color: var(--emerald);
  }
  .segment.lit.quiet {
    background-color: var(--amber);
  }
  .segment.edge {
    box-shadow: -2px 0 0 var(--text-strong);
  }
</style>
