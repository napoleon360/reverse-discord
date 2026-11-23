<script lang="ts">
  import type { Snippet } from "svelte";
  import { focusTrap } from "../lib/a11y";
  import Icon from "./Icon.svelte";
  import RcordTooltip from "./RcordTooltip.svelte";

  type Props = {
    title: string;
    label: string;
    testid: string;
    section: string;
    wide?: boolean;
    onclose: () => void;
    sidebar: Snippet;
    children: Snippet;
  };

  let { title, label, testid, section, wide = false, onclose, sidebar, children }: Props = $props();

  let body = $state<HTMLDivElement | null>(null);

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Escape" && !event.defaultPrevented) {
      onclose();
    }
  }

  $effect(() => {
    if (section !== "" && body !== null) {
      body.scrollTop = 0;
    }
  });
</script>

<svelte:window onkeydown={onKey} />

<div
  class="shell"
  role="dialog"
  aria-modal="true"
  aria-label={label}
  data-testid={testid}
  data-section={section}
  style:--column={wide ? "960px" : "740px"}
  use:focusTrap
>
  <nav class="sidebar" aria-label={`Sections : ${label}`} data-testid="settings-sidebar">
    <div class="sidebar-inner">
      {@render sidebar()}
    </div>
  </nav>
  <div class="content">
    <header class="topbar" data-testid="settings-topbar">
      <div class="topbar-inner">
        <h2 data-testid="settings-title">{title}</h2>
        <div class="closer">
          <RcordTooltip text="Fermer (Échap)">
            <button
              type="button"
              class="close"
              aria-label="Fermer les paramètres"
              aria-keyshortcuts="Escape"
              data-testid="settings-close"
              onclick={onclose}
            >
              <Icon name="close" size={18} />
            </button>
          </RcordTooltip>
          <span class="esc" aria-hidden="true" data-testid="settings-esc">ÉCHAP</span>
        </div>
      </div>
    </header>
    <div class="body" bind:this={body} data-testid="settings-body">
      <div class="column">
        {@render children()}
      </div>
    </div>
  </div>
</div>

<style>
  .shell {
    position: fixed;
    inset: 0;
    z-index: 30;
    display: grid;
    grid-template-columns: minmax(240px, calc(50% + 108px - var(--column) / 2)) minmax(0, 1fr);
    background-color: var(--rcord-bg-primary);
    color: var(--text-normal);
  }
  .sidebar {
    display: flex;
    justify-content: flex-end;
    min-height: 0;
    overflow-y: auto;
    background-color: var(--rcord-surface-sidebar);
  }
  .sidebar-inner {
    display: flex;
    flex-direction: column;
    gap: 2px;
    box-sizing: border-box;
    width: 240px;
    padding: 24px 8px 24px 12px;
  }
  .content {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }
  .topbar {
    flex: none;
    padding: 0 24px;
    border-bottom: 1px solid var(--border-subtle);
    background-color: var(--rcord-bg-primary);
  }
  .topbar-inner {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    max-width: var(--column);
    min-height: 4.5rem;
  }
  h2 {
    min-width: 0;
    margin: 0;
    overflow: hidden;
    color: var(--text-strong);
    font-size: 1.25rem;
    font-weight: 700;
    letter-spacing: -0.01em;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .closer {
    display: flex;
    flex: none;
    flex-direction: column;
    align-items: center;
    gap: 3px;
  }
  .close {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 2.25rem;
    height: 2.25rem;
    padding: 0;
    border: 2px solid var(--border-strong);
    border-radius: 50%;
    background-color: transparent;
    color: var(--text-muted);
    cursor: pointer;
    transition:
      border-color var(--transition),
      color var(--transition),
      background-color var(--transition);
  }
  .close:hover {
    border-color: var(--text-strong);
    background-color: var(--bg-hover);
    color: var(--text-strong);
  }
  .esc {
    color: var(--text-faint);
    font-size: 0.625rem;
    font-weight: 700;
    letter-spacing: 0.06em;
  }
  .body {
    flex: 1;
    min-height: 0;
    padding: 24px 24px 64px;
    overflow-y: auto;
  }
  .column {
    display: flex;
    flex-direction: column;
    gap: 20px;
    max-width: var(--column);
    min-width: 0;
  }
  @media (max-width: 767px) {
    .shell {
      grid-template-columns: minmax(0, 1fr);
      grid-template-rows: auto minmax(0, 1fr);
    }
    .sidebar {
      justify-content: flex-start;
      max-height: 38vh;
      border-bottom: 1px solid var(--border-subtle);
    }
    .sidebar-inner {
      width: 100%;
      padding: 12px;
    }
    .topbar {
      padding: 0 12px;
    }
    .topbar-inner {
      min-height: 3.5rem;
    }
    .body {
      padding: 16px 12px 32px;
    }
    .close {
      width: 44px;
      height: 44px;
    }
    .esc {
      display: none;
    }
  }
</style>
