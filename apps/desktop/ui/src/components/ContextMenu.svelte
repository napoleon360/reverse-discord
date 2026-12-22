<script lang="ts">
  import { onMount, tick } from "svelte";
  import { closeContextMenu, closeOnResize, menuRefresh } from "../lib/contextMenu";
  import type { MenuAction, MenuBranch, MenuItem, MenuSlider, MenuView } from "../lib/contextMenu";
  import { escapeLayer } from "../lib/escapeStack";
  import { placeMenu, placeSubmenu, stepIndex } from "../lib/menuLayout";
  import type { Placement } from "../lib/menuLayout";
  import { holds } from "../lib/portal";
  import { app } from "../lib/store";
  import Icon from "./Icon.svelte";

  type Props = { view: MenuView };

  let { view }: Props = $props();

  const HIDDEN: Placement = { left: -9999, top: -9999 };
  const FOCUSABLE = "[data-menu-item]:not([aria-disabled='true'])";
  const BRANCH_GRACE_MS = 180;

  let layer = $state<HTMLDivElement | null>(null);
  let panel = $state<HTMLDivElement | null>(null);
  let branchPanel = $state<HTMLDivElement | null>(null);
  let position = $state<Placement>(HIDDEN);
  let branchPosition = $state<Placement>(HIDDEN);
  let branchId = $state<string | null>(null);
  let armed = $state<string | null>(null);
  let restore: HTMLElement | null = null;
  let graceTimer: ReturnType<typeof setTimeout> | null = null;

  const items = $derived.by((): MenuItem[] => {
    void $app;
    void $menuRefresh;
    return view.build();
  });
  const branch = $derived.by((): MenuBranch | null => {
    const found = items.find((item) => item.kind === "submenu" && item.id === branchId);
    return found !== undefined && found.kind === "submenu" ? found : null;
  });

  $effect(() => {
    if (items.length === 0) {
      closeContextMenu();
    }
  });

  function viewport(): { width: number; height: number } {
    return { width: window.innerWidth, height: window.innerHeight };
  }

  function focusables(container: HTMLElement | null): HTMLElement[] {
    return [...(container?.querySelectorAll<HTMLElement>(FOCUSABLE) ?? [])];
  }

  function trigger(id: string): HTMLElement | null {
    return panel?.querySelector<HTMLElement>(`[data-menu-id="${id}"]`) ?? null;
  }

  function close(): void {
    closeContextMenu();
    if (restore !== null && restore.isConnected) {
      restore.focus();
    }
  }

  function escape(): void {
    if (branchId !== null) {
      closeBranch(true);
    } else {
      close();
    }
  }

  function holdBranch(): void {
    if (graceTimer !== null) {
      clearTimeout(graceTimer);
      graceTimer = null;
    }
  }

  function afterGrace(step: () => void): void {
    holdBranch();
    if (branchId === null) {
      step();
      return;
    }
    graceTimer = setTimeout(() => {
      graceTimer = null;
      step();
    }, BRANCH_GRACE_MS);
  }

  function leaveBranch(nested: boolean): void {
    if (nested) {
      holdBranch();
    } else if (branchId !== null) {
      afterGrace(() => closeBranch(false));
    }
  }

  function placeAll(): void {
    if (panel !== null) {
      position = placeMenu({ x: view.x, y: view.y }, panel.getBoundingClientRect(), viewport());
    }
    const anchor = branchId === null ? null : trigger(branchId);
    if (anchor !== null && branchPanel !== null) {
      branchPosition = placeSubmenu(anchor.getBoundingClientRect(), branchPanel.getBoundingClientRect(), viewport());
    }
  }

  async function openBranch(id: string, focusFirst: boolean): Promise<void> {
    holdBranch();
    armed = null;
    if (branchId !== id) {
      branchPosition = HIDDEN;
      branchId = id;
    }
    await tick();
    const anchor = trigger(id);
    if (anchor === null || branchPanel === null) {
      return;
    }
    const box = branchPanel.getBoundingClientRect();
    branchPosition = placeSubmenu(anchor.getBoundingClientRect(), box, viewport());
    if (focusFirst) {
      focusables(branchPanel)[0]?.focus();
    }
  }

  function closeBranch(refocus: boolean): void {
    holdBranch();
    const id = branchId;
    branchId = null;
    if (refocus && id !== null) {
      trigger(id)?.focus();
    }
  }

  function activate(item: MenuAction): void {
    if (item.disabled === true) {
      return;
    }
    if (item.confirm === true && armed !== item.id) {
      armed = item.id;
      return;
    }
    closeContextMenu();
    item.run();
  }

  function move(container: HTMLElement | null, key: string): void {
    const listed = focusables(container);
    const current = listed.findIndex((entry) => entry === document.activeElement);
    const next = stepIndex(listed.length, current, key);
    if (next !== null) {
      listed[next]?.focus();
    }
  }

  const NUDGES: Readonly<Record<string, number>> = { ArrowLeft: -1, ArrowRight: 1, PageDown: -10, PageUp: 10 };

  function nudge(event: KeyboardEvent, item: MenuSlider): void {
    const step = NUDGES[event.key];
    const next =
      step !== undefined
        ? item.value + step * item.step
        : event.key === "Home"
          ? item.min
          : event.key === "End"
            ? item.max
            : null;
    if (next === null) {
      return;
    }
    event.preventDefault();
    event.stopPropagation();
    item.run(Math.min(item.max, Math.max(item.min, next)));
  }

  function onKey(event: KeyboardEvent): void {
    const focused = document.activeElement;
    const inBranch = branchPanel !== null && focused instanceof Node && branchPanel.contains(focused);
    const slider = focused instanceof HTMLInputElement && focused.type === "range";
    if (event.key === "Tab") {
      event.preventDefault();
      close();
      return;
    }
    if (["ArrowDown", "ArrowUp", "Home", "End"].includes(event.key)) {
      if (slider && (event.key === "Home" || event.key === "End")) {
        return;
      }
      event.preventDefault();
      event.stopPropagation();
      move(inBranch ? branchPanel : panel, event.key);
      return;
    }
    if (slider) {
      return;
    }
    const id = focused instanceof HTMLElement ? (focused.dataset.menuId ?? null) : null;
    const opens = id !== null && items.some((item) => item.kind === "submenu" && item.id === id);
    if (event.key === "ArrowRight" && opens && id !== null) {
      event.preventDefault();
      void openBranch(id, true);
    } else if (event.key === "ArrowLeft" && inBranch) {
      event.preventDefault();
      closeBranch(true);
    }
  }

  function onPointer(event: PointerEvent): void {
    const target = event.target;
    if (layer !== null && target instanceof Node && !holds(layer, target)) {
      closeContextMenu();
    }
  }

  $effect(() => {
    const watched = branchPanel;
    if (watched === null) {
      return;
    }
    const observer = new ResizeObserver(() => placeAll());
    observer.observe(watched);
    return () => observer.disconnect();
  });

  onMount(() => {
    restore = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    const observer = new ResizeObserver(() => placeAll());
    if (panel !== null) {
      placeAll();
      panel.focus({ preventScroll: true });
      observer.observe(panel);
    }
    document.addEventListener("pointerdown", onPointer, true);
    window.addEventListener("resize", closeOnResize);
    window.addEventListener("blur", closeContextMenu);
    return () => {
      holdBranch();
      observer.disconnect();
      document.removeEventListener("pointerdown", onPointer, true);
      window.removeEventListener("resize", closeOnResize);
      window.removeEventListener("blur", closeContextMenu);
    };
  });
</script>

{#snippet entry(item: MenuItem, nested: boolean)}
  {#if item.kind === "separator"}
    <hr />
  {:else if item.kind === "note"}
    <p class="note" data-testid={`menu-${item.id}`} onpointerenter={() => leaveBranch(nested)}>
      {#if item.icon !== undefined}
        <Icon name={item.icon} size={14} />
      {/if}
      <span>{item.label}</span>
    </p>
  {:else if item.kind === "action"}
    <button
      type="button"
      class="item"
      class:danger={item.danger === true}
      class:armed={armed === item.id}
      class:glyph={nested && item.icon === undefined && item.label.length <= 4}
      role="menuitem"
      tabindex="-1"
      aria-disabled={item.disabled === true}
      data-menu-item
      data-menu-id={item.id}
      data-testid={`menu-${item.id}`}
      onpointerenter={() => leaveBranch(nested)}
      onclick={() => activate(item)}
    >
      <span class="label">
        <span>{armed === item.id ? `Confirmer : ${item.label}` : item.label}</span>
        {#if item.hint !== undefined}
          <span class="hint" data-testid={`menu-${item.id}-hint`}>{item.hint}</span>
        {/if}
      </span>
      {#if item.icon !== undefined}
        <Icon name={item.icon} size={16} />
      {/if}
    </button>
  {:else if item.kind === "check"}
    <button
      type="button"
      class="item"
      class:danger={item.danger === true}
      role="menuitemcheckbox"
      tabindex="-1"
      aria-checked={item.checked}
      data-menu-item
      data-menu-id={item.id}
      data-testid={`menu-${item.id}`}
      onpointerenter={() => leaveBranch(nested)}
      onclick={() => item.run(!item.checked)}
    >
      <span class="label">
        <span>{item.label}</span>
        {#if item.hint !== undefined}
          <span class="hint" data-testid={`menu-${item.id}-hint`}>{item.hint}</span>
        {/if}
      </span>
      {#if item.icon !== undefined}
        <span class="check-icon" class:lit={item.checked} aria-hidden="true">
          <Icon name={item.icon} size={14} />
        </span>
      {/if}
      <span class="box" class:checked={item.checked} aria-hidden="true">
        {#if item.checked}
          <Icon name="check" size={12} />
        {/if}
      </span>
    </button>
  {:else if item.kind === "slider"}
    <div
      class="slider"
      role="menuitem"
      tabindex="-1"
      aria-label={`${item.label} : ${item.value} ${item.unit} (flèches gauche et droite pour régler)`}
      aria-keyshortcuts="ArrowLeft ArrowRight Home End"
      data-menu-item
      data-menu-id={item.id}
      data-testid={`menu-${item.id}-group`}
      onpointerenter={() => leaveBranch(nested)}
      onkeydown={(event) => nudge(event, item)}
    >
      <span class="slider-head" aria-hidden="true">
        <span class="label">{item.label}</span>
        <output data-testid={`menu-${item.id}-value`}>{item.value} {item.unit}</output>
      </span>
      <input
        type="range"
        min={item.min}
        max={item.max}
        step={item.step}
        value={item.value}
        tabindex="-1"
        aria-hidden="true"
        data-testid={`menu-${item.id}`}
        oninput={(event) => item.run(Number(event.currentTarget.value))}
      />
    </div>
  {:else}
    <button
      type="button"
      class="item"
      class:open={branchId === item.id}
      role="menuitem"
      tabindex="-1"
      aria-haspopup="menu"
      aria-expanded={branchId === item.id}
      data-menu-item
      data-menu-id={item.id}
      data-testid={`menu-${item.id}`}
      onpointerenter={() => {
        if (branchId !== item.id) {
          afterGrace(() => void openBranch(item.id, false));
        } else {
          holdBranch();
        }
      }}
      onclick={() => void openBranch(item.id, true)}
    >
      <span class="label">{item.label}</span>
      <Icon name="chevron-right" size={16} />
    </button>
  {/if}
{/snippet}

<div class="layer" bind:this={layer} use:escapeLayer={escape}>
  <div
    class="menu ui-glass"
    role="menu"
    tabindex="-1"
    aria-label={view.label}
    data-testid="context-menu"
    data-menu-scope={view.scope}
    style:left={`${position.left}px`}
    style:top={`${position.top}px`}
    bind:this={panel}
    onkeydown={onKey}
    oncontextmenu={(event) => event.preventDefault()}
  >
    {#each items as item (item.id)}
      {@render entry(item, false)}
    {/each}
  </div>
  {#if branch !== null}
    <div
      class="menu ui-glass"
      class:reactions={branch.id === "react" || branch.id === "super-react"}
      role="menu"
      tabindex="-1"
      aria-label={branch.label}
      data-testid="context-submenu"
      style:left={`${branchPosition.left}px`}
      style:top={`${branchPosition.top}px`}
      bind:this={branchPanel}
      onkeydown={onKey}
      onpointerenter={holdBranch}
      oncontextmenu={(event) => event.preventDefault()}
    >
      {#each branch.items as item (item.id)}
        {@render entry(item, true)}
      {/each}
    </div>
  {/if}
</div>

<style>
  .layer {
    position: fixed;
    top: 0;
    left: 0;
    z-index: calc(var(--z-popover) + 20);
    width: 0;
    height: 0;
  }
  .menu {
    position: fixed;
    display: flex;
    flex-direction: column;
    gap: 2px;
    width: max-content;
    min-width: 188px;
    max-width: min(280px, calc(100vw - 16px));
    max-height: calc(100vh - 16px);
    padding: 6px;
    overflow-y: auto;
    border-radius: var(--radius-lg);
    box-shadow: var(--shadow-lg);
    box-sizing: border-box;
  }
  .menu:focus {
    outline: none;
  }
  .menu.reactions {
    flex-direction: row;
    min-width: 0;
  }
  .note {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    padding: 4px 8px 6px;
    color: var(--text-muted);
    font-size: 0.75rem;
    font-weight: 600;
  }
  hr {
    width: calc(100% - 12px);
    height: 1px;
    margin: 4px 6px;
    border: 0;
    background-color: var(--border-subtle);
  }
  .item {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    min-height: 2rem;
    padding: 5px 8px;
    border: 0;
    border-radius: var(--radius-sm);
    background-color: transparent;
    color: var(--text-normal);
    font-size: 0.8125rem;
    font-weight: 500;
    text-align: left;
    cursor: pointer;
    transition:
      background-color var(--transition),
      color var(--transition);
  }
  .item:hover,
  .item:focus-visible,
  .item.open {
    background-color: var(--bg-accent-soft);
    color: var(--text-strong);
  }
  .item[aria-disabled="true"] {
    color: var(--text-faint);
    cursor: default;
  }
  .item[aria-disabled="true"]:hover {
    background-color: transparent;
    color: var(--text-faint);
  }
  .item.danger {
    color: var(--text-danger);
  }
  .item.danger:hover,
  .item.danger:focus-visible,
  .item.armed {
    background-color: var(--bg-danger-soft);
    color: var(--text-danger);
  }
  .item.glyph {
    justify-content: center;
    min-width: 2.25rem;
    font-size: 1.125rem;
  }
  .label {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }
  .hint {
    color: var(--text-faint);
    font-size: 0.6875rem;
    font-weight: 500;
    line-height: 1.3;
  }
  .item.danger .hint {
    color: inherit;
    opacity: 0.8;
  }
  .item.glyph .label {
    flex: none;
  }
  .check-icon {
    display: flex;
    flex: none;
    color: var(--text-faint);
  }
  .check-icon.lit {
    color: var(--warning);
  }
  .box {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 1rem;
    height: 1rem;
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-xs);
    box-sizing: border-box;
  }
  .box.checked {
    border-color: var(--accent);
    background-color: var(--accent);
    color: var(--text-on-accent);
  }
  .slider {
    display: flex;
    flex: none;
    flex-direction: column;
    gap: 6px;
    padding: 6px 8px 8px;
    border-radius: var(--rcord-radius-sm, 4px);
    outline: none;
    color: var(--text-normal);
    font-size: 0.8125rem;
    font-weight: 500;
  }
  .slider-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 12px;
  }
  .slider output {
    color: var(--text-muted);
    font-size: 0.75rem;
    font-variant-numeric: tabular-nums;
  }
  .slider input {
    width: 100%;
    margin: 0;
    accent-color: var(--accent);
  }
  .slider:focus-visible {
    box-shadow: 0 0 0 2px var(--brand);
  }
  @media (max-width: 767px) {
    .item {
      min-height: 44px;
    }
  }
</style>
