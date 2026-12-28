<script lang="ts">
  import { openMyApplications } from "../lib/applicationScreen";
  import { DISCOVER_SECTIONS } from "../lib/discover";
  import type { DiscoverSection } from "../lib/discover";
  import { discoverSection } from "../lib/discoverSection";
  import Icon from "./Icon.svelte";

  type Props = { onnavigate?: () => void };

  let { onnavigate }: Props = $props();

  function choose(section: DiscoverSection): void {
    discoverSection.set(section);
    onnavigate?.();
  }

  function mine(): void {
    onnavigate?.();
    void openMyApplications();
  }
</script>

<nav class="discover-nav" aria-labelledby="discover-nav-title" data-testid="discover-sidebar">
  <header class="title">
    <h2 id="discover-nav-title">Découvrir</h2>
  </header>
  <ul class="entries">
    {#each DISCOVER_SECTIONS as entry (entry.id)}
      <li>
        <button
          type="button"
          class="entry"
          class:active={$discoverSection === entry.id}
          aria-current={$discoverSection === entry.id ? "page" : undefined}
          data-testid={`discover-section-${entry.id}`}
          onclick={() => choose(entry.id)}
        >
          <span class="glyph" aria-hidden="true"><Icon name={entry.icon} size={20} /></span>
          <span class="label">{entry.label}</span>
        </button>
      </li>
    {/each}
    <li>
      <button type="button" class="entry" data-testid="discover-my-applications" onclick={mine}>
        <span class="glyph" aria-hidden="true"><Icon name="user-plus" size={20} /></span>
        <span class="label">Mes candidatures</span>
      </button>
    </li>
  </ul>
</nav>

<style>
  .discover-nav {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    background-color: var(--rcord-surface-sidebar);
  }
  .title {
    display: flex;
    flex: none;
    align-items: center;
    height: var(--rcord-header-height);
    padding: 0 16px;
    border-bottom: 1px solid var(--rcord-border-subtle);
  }
  h2 {
    margin: 0;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-xl);
    font-weight: 800;
  }
  .entries {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 2px;
    min-height: 0;
    margin: 0;
    padding: 12px 8px calc(var(--dock-space, 0px) + 12px);
    overflow-y: auto;
    list-style: none;
  }
  .entry {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    min-height: 2.75rem;
    padding: 6px 10px;
    border: 0;
    border-radius: var(--rcord-radius-md);
    background-color: transparent;
    color: var(--rcord-text-muted);
    font: inherit;
    font-size: var(--rcord-font-size-lg);
    font-weight: 600;
    text-align: left;
    cursor: pointer;
    transition:
      background-color var(--rcord-transition),
      color var(--rcord-transition);
  }
  .entry:hover {
    background-color: var(--rcord-bg-hover);
    color: var(--rcord-text-strong);
  }
  .entry.active {
    background-color: var(--rcord-bg-selected);
    color: var(--rcord-text-strong);
  }
  .glyph {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 2rem;
    height: 2rem;
    border-radius: var(--rcord-radius-sm);
    background-color: var(--rcord-surface-inset);
  }
  .entry.active .glyph {
    background-color: var(--rcord-brand);
    color: var(--rcord-text-on-accent);
  }
  .label {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
