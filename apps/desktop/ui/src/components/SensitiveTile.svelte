<script lang="ts">
  import Icon from "./Icon.svelte";

  type Props = {
    width?: number | null;
    height?: number | null;
    waiting?: boolean;
    onreveal: () => void;
  };

  let { width = null, height = null, waiting = false, onreveal }: Props = $props();

  const label = $derived(waiting ? "Cliquer pour afficher ce média" : "Média sensible — Cliquer pour révéler");
</script>

<button
  type="button"
  class="sensitive"
  class:waiting
  style:width={width === null ? undefined : `${Math.max(width, 180)}px`}
  style:height={height === null ? undefined : `${Math.max(height, 96)}px`}
  data-testid={waiting ? "media-waiting" : "sensitive-media"}
  onclick={onreveal}
>
  <Icon name={waiting ? "image" : "eye-off"} size={22} />
  <span>{label}</span>
</button>

<style>
  .sensitive {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 8px;
    box-sizing: border-box;
    width: 240px;
    max-width: 100%;
    min-height: 96px;
    padding: 12px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    background-color: var(--bg-tertiary);
    color: var(--text-normal);
    font-size: 0.8125rem;
    font-weight: 600;
    line-height: 1.35;
    text-align: center;
    cursor: pointer;
    transition: background-color 120ms cubic-bezier(0.2, 0, 0, 1);
  }
  .sensitive:hover {
    background-color: var(--bg-hover);
  }
  .waiting {
    color: var(--text-muted);
    font-weight: 400;
  }
  @media (prefers-reduced-motion: reduce) {
    .sensitive {
      transition: none;
    }
  }
</style>
