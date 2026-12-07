<script lang="ts">
  import { EPHEMERAL_CHOICES } from "../lib/signature";

  type Props = { value: number | null; onchoose: (secs: number | null) => void };

  let { value, onchoose }: Props = $props();
</script>

<div class="ttl-menu ui-glass" role="menu" aria-label="Durée de vie du message">
  <button
    type="button"
    role="menuitemradio"
    aria-checked={value === null}
    data-testid="ttl-off"
    onclick={() => onchoose(null)}
  >
    Permanent
  </button>
  {#each EPHEMERAL_CHOICES as choice (choice.secs)}
    <button
      type="button"
      role="menuitemradio"
      aria-checked={value === choice.secs}
      data-testid={`ttl-${choice.secs}`}
      onclick={() => onchoose(choice.secs)}
    >
      {choice.label}
    </button>
  {/each}
</div>

<style>
  .ttl-menu {
    position: absolute;
    right: 0;
    bottom: calc(100% + 6px);
    z-index: var(--z-popover);
    display: flex;
    flex-direction: column;
    min-width: 9.5rem;
    padding: 4px;
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-lg);
  }
  button {
    padding: 6px 10px;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--text-normal);
    font: inherit;
    font-size: 0.8125rem;
    text-align: left;
    cursor: pointer;
  }
  button:hover,
  button:focus-visible {
    background-color: var(--bg-hover);
  }
  button[aria-checked="true"] {
    color: var(--text-accent);
    font-weight: 600;
  }
</style>
