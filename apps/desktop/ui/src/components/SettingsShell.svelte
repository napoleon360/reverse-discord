<script lang="ts">
  import { tick, untrack } from "svelte";
  import type { Snippet } from "svelte";
  import { focusTrap, focusableWithin } from "../lib/a11y";
  import { trialNodes } from "../lib/mods/trialBanner";
  import { outdated } from "../lib/outdated";
  import { app, clearError } from "../lib/store";
  import Icon from "./Icon.svelte";
  import RcordTooltip from "./RcordTooltip.svelte";

  type Props = {
    title: string;
    label: string;
    testid: string;
    section: string;
    wide?: boolean;
    landing?: boolean;
    onclose: () => void;
    sidebar: Snippet;
    children: Snippet;
  };

  let { title, label, testid, section, wide = false, landing = true, onclose, sidebar, children }: Props = $props();

  const PHONE_QUERY = "(max-width: 767px)";

  let body = $state<HTMLDivElement | null>(null);
  let back = $state<HTMLButtonElement | null>(null);
  let navigation = $state<HTMLElement | null>(null);
  let pane = $state<"list" | "page">(untrack(() => (landing ? "list" : "page")));
  let phone = $state(typeof matchMedia === "function" && matchMedia(PHONE_QUERY).matches);
  let lastSection = untrack(() => section);

  function showPage(): void {
    pane = "page";
    void tick().then(() => {
      if (back !== null && back.offsetParent !== null) {
        back.focus();
      }
    });
  }

  function showList(): void {
    pane = "list";
    void tick().then(() => {
      const current = navigation?.querySelector<HTMLElement>("[aria-current='page'], .active");
      current?.focus();
    });
  }

  function reachable(node: HTMLElement): { destroy: () => void } {
    const settle = (): void => {
      if (focusableWithin(node).length === 0) {
        node.tabIndex = 0;
      } else {
        node.removeAttribute("tabindex");
      }
    };
    const watcher = new MutationObserver(settle);
    watcher.observe(node, { childList: true, subtree: true, attributes: true, attributeFilter: ["disabled"] });
    settle();
    return {
      destroy() {
        watcher.disconnect();
      },
    };
  }

  function watchPicks(node: HTMLElement): { destroy: () => void } {
    const onPick = (event: MouseEvent): void => {
      if (event.target instanceof Element && event.target.closest(".settings-item, .settings-subitem, .card-link")) {
        showPage();
      }
    };
    node.addEventListener("click", onPick);
    return {
      destroy() {
        node.removeEventListener("click", onPick);
      },
    };
  }

  $effect(() => {
    const query = matchMedia(PHONE_QUERY);
    const follow = (): void => {
      phone = query.matches;
    };
    follow();
    query.addEventListener("change", follow);
    return () => query.removeEventListener("change", follow);
  });

  $effect(() => {
    if (section !== lastSection) {
      lastSection = section;
      pane = "page";
    }
  });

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
  data-pane={pane}
  style:--column={wide ? "960px" : "740px"}
  use:focusTrap={{ extra: trialNodes }}
>
  <nav class="sidebar" hidden={phone && pane === "page"} aria-label={`Sections : ${label}`} data-testid="settings-sidebar" bind:this={navigation} use:watchPicks>
    <div class="list-head">
      <h2>{label}</h2>
      <button
        type="button"
        class="close"
        aria-label="Fermer les paramètres"
        data-testid="settings-list-close"
        onclick={onclose}
      >
        <Icon name="close" size={18} />
      </button>
    </div>
    <div class="sidebar-inner">
      {@render sidebar()}
    </div>
  </nav>
  <div class="content" hidden={phone && pane === "list"}>
    <header class="topbar" data-testid="settings-topbar">
      <div class="topbar-inner">
        <button
          type="button"
          class="back"
          bind:this={back}
          aria-label={`Retour à la liste des sections : ${label}`}
          data-testid="settings-back"
          onclick={showList}
        >
          <Icon name="chevron-left" size={20} />
          <span>Retour</span>
        </button>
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
    <div class="body" bind:this={body} use:reachable data-testid="settings-body">
      <div class="column">
        {#if $outdated}
          <p class="ui-alert warning shell-error" role="status" data-testid="settings-outdated">
            <span>
              rcord a été mis à jour pendant que cette page était ouverte : des sections ne se chargent plus.
              {$app.voice.connected ? "Recharger coupe votre appel." : ""}
            </span>
            <button type="button" class="button-primary ui-compact" onclick={() => window.location.reload()}>Recharger la page</button>
          </p>
        {/if}
        {#if $app.error}
          <p class="ui-alert danger shell-error" role="alert" data-testid="settings-app-error">
            <span>{$app.error}</span>
            <button type="button" class="button-quiet ui-compact" onclick={clearError}>Fermer</button>
          </p>
        {/if}
        {@render children()}
      </div>
    </div>
  </div>
</div>

<style>
  .shell {
    position: fixed;
    inset: 0;
    z-index: var(--z-modal);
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
    align-self: flex-start;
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
  .back,
  .list-head {
    display: none;
  }
  .shell-error {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    margin: 0;
  }
  .shell-error button {
    flex: none;
  }
  .back {
    flex: none;
    align-items: center;
    gap: 4px;
    min-height: 44px;
    padding: 0 8px 0 2px;
    border: 0;
    border-radius: var(--rcord-radius-sm, 6px);
    background-color: transparent;
    color: var(--text-muted);
    font: inherit;
    font-weight: 600;
    cursor: pointer;
  }
  .back:hover {
    background-color: var(--bg-hover);
    color: var(--text-strong);
  }
  .back:focus-visible {
    outline: 2px solid var(--brand);
    outline-offset: 2px;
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
      grid-template-rows: minmax(0, 1fr);
    }
    .sidebar {
      flex-direction: column;
      justify-content: flex-start;
    }
    .list-head {
      display: flex;
      flex: none;
      align-items: center;
      justify-content: space-between;
      gap: 12px;
      padding: 8px 12px;
      border-bottom: 1px solid var(--border-subtle);
    }
    .list-head h2 {
      font-size: 1.125rem;
    }
    .back {
      display: inline-flex;
    }
    .sidebar-inner {
      width: 100%;
      padding: 12px;
    }
    .topbar-inner {
      justify-content: flex-start;
    }
    .topbar-inner h2 {
      flex: 1;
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
