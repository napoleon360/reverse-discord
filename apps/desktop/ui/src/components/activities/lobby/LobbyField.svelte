<script lang="ts">
  import type { Snippet } from "svelte";

  type Props = {
    label: string;
    hint?: string;
    testid?: string;
    children: Snippet<[string, string | undefined]>;
  };

  let { label, hint, testid, children }: Props = $props();

  const uid = $props.id();
  const labelId = `${uid}-label`;
  const hintId = $derived(hint ? `${uid}-hint` : undefined);
</script>

<div class="field" data-testid={testid}>
  <span class="label" id={labelId}>{label}</span>
  {@render children(labelId, hintId)}
  {#if hint}
    <p class="hint" id={hintId}>{hint}</p>
  {/if}
</div>

<style>
  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }
  .label {
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-sm);
    font-weight: var(--rcord-font-weight-semibold);
  }
  .hint {
    margin: 0;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
    line-height: var(--rcord-line-height-normal);
  }
</style>
