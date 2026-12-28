<script lang="ts" generics="T extends { key: string; label: string; detail: string | null; color: string | null; image: string | null; glyph: string | null }">
  import { nameInk } from "../lib/nameInk";

  type Props = { suggestions: readonly T[]; active: number; onchoose: (suggestion: T) => void };

  let { suggestions, active, onchoose }: Props = $props();
</script>

<ul class="suggestions" role="listbox" aria-label="Suggestions">
  {#each suggestions as suggestion, index (suggestion.key)}
    <li role="presentation">
      <button
        type="button"
        role="option"
        class="suggestion"
        class:active={index === active}
        aria-selected={index === active}
        onmousedown={(event) => event.preventDefault()}
        onclick={() => onchoose(suggestion)}
      >
        {#if suggestion.image}
          <img class="suggestion-emoji" src={suggestion.image} alt="" loading="lazy" />
        {:else if suggestion.glyph}
          <span class="suggestion-glyph" aria-hidden="true">{suggestion.glyph}</span>
        {/if}
        <span
          class="suggestion-label"
          style:color={$nameInk(suggestion.color, "card") ?? undefined}
          style:--rcord-paint={$nameInk(suggestion.color, "card", true) ?? undefined}
        >
          {suggestion.label}
        </span>
        {#if suggestion.detail}
          <span class="suggestion-detail">{suggestion.detail}</span>
        {/if}
      </button>
    </li>
  {/each}
</ul>

<style>
  .suggestions {
    position: absolute;
    right: 0;
    bottom: calc(100% + 8px);
    left: 0;
    z-index: 4;
    max-height: 260px;
    margin: 0;
    padding: 6px;
    overflow-y: auto;
    border: 1px solid var(--border-muted);
    border-radius: 12px;
    background-color: var(--surface-raised);
    box-shadow: var(--shadow-lg);
    list-style: none;
  }
  .suggestion {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    padding: 7px 10px;
    border: 0;
    border-radius: var(--radius-md);
    background-color: transparent;
    color: var(--text-normal);
    text-align: left;
    cursor: pointer;
    transition: background-color var(--transition);
  }
  .suggestion.active,
  .suggestion:hover {
    background-color: var(--bg-selected);
    color: var(--text-selected);
  }
  .suggestion.active .suggestion-detail,
  .suggestion:hover .suggestion-detail {
    color: var(--text-muted);
  }
  .suggestion-emoji {
    flex: none;
    width: 22px;
    height: 22px;
    object-fit: contain;
  }
  .suggestion-glyph {
    flex: none;
    width: 22px;
    font-size: 1.125rem;
    line-height: 1;
    text-align: center;
  }
  .suggestion-label {
    font-weight: 600;
  }
  .suggestion-detail {
    overflow: hidden;
    color: var(--text-faint);
    font-size: 0.75rem;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
