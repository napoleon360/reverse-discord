<script lang="ts">
  import type { Snippet } from "svelte";
  import Icon from "./StartIcon.svelte";

  type Props = { children: Snippet };

  let { children }: Props = $props();
  let shown = $state(false);
</script>

<button
  type="button"
  class="ignored"
  data-testid="ignored-message"
  aria-expanded={shown}
  onclick={() => (shown = !shown)}
>
  <Icon name="eye-off" size={14} />
  <span>Message masqué (utilisateur ignoré)</span>
  <span class="reveal">{shown ? "Masquer" : "Afficher"}</span>
</button>
{#if shown}
  {@render children()}
{/if}

<style>
  .ignored {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 2px 20px 2px 72px;
    padding: 4px 10px;
    border: 0;
    border-radius: var(--radius-md);
    background-color: transparent;
    color: var(--text-faint);
    font-size: 0.75rem;
    text-align: left;
    cursor: pointer;
  }
  .ignored:hover .reveal {
    text-decoration: underline;
  }
  .reveal {
    color: var(--text-accent);
    font-weight: 600;
  }
  .ignored:focus-visible {
    outline: 2px solid var(--focus-ring, var(--accent));
    outline-offset: 2px;
  }
  @media (max-width: 767px) {
    .ignored {
      min-height: 44px;
      margin-left: 56px;
    }
  }
</style>
