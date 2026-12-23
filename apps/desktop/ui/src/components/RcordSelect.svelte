<script module lang="ts">
  let serial = 0;
</script>

<script lang="ts" generics="T">
  import { onDestroy, tick } from "svelte";
  import {
    SELECT_PAGE,
    TYPEAHEAD_RESET_MS,
    clippedBy,
    edgeOption,
    indexOfValue,
    placeList,
    selectAction,
    stepOption,
    typeahead,
  } from "../lib/selectModel";
  import type { SelectOption, SelectPlacement } from "../lib/selectModel";
  import { portal } from "../lib/portal";
  import Icon from "./StartIcon.svelte";

  type Props = {
    value: T;
    options: readonly SelectOption<T>[];
    label?: string;
    labelledby?: string;
    testid?: string;
    disabled?: boolean;
    placeholder?: string;
    compact?: boolean;
    block?: boolean;
    id?: string;
    onchange?: (value: T) => void;
  };

  let {
    value = $bindable(),
    options,
    label,
    labelledby,
    testid,
    disabled = false,
    placeholder = "Choisir…",
    compact = false,
    block = true,
    id,
    onchange,
  }: Props = $props();

  serial += 1;
  const listId = `rcord-select-${serial}`;
  const LIST_WANTED = 320;

  let open = $state(false);
  let active = $state(-1);
  let button = $state<HTMLButtonElement | null>(null);
  let list = $state<HTMLUListElement | null>(null);
  let wrapper = $state<HTMLDivElement | null>(null);
  let placement = $state<SelectPlacement>({ top: 0, bottom: null, left: 0, width: 0, maxHeight: LIST_WANTED, above: false });
  let typed = "";
  let typedAt = 0;

  const selectedIndex = $derived(indexOfValue(options, value));
  const selected = $derived(selectedIndex >= 0 ? options[selectedIndex] : null);

  function optionId(index: number): string {
    return `${listId}-option-${index}`;
  }

  function viewport(): { width: number; height: number } {
    const root = document.documentElement;
    return { width: root.clientWidth, height: root.clientHeight };
  }

  function contentHeight(): number {
    if (list === null) {
      return LIST_WANTED;
    }
    return list.scrollHeight + list.offsetHeight - list.clientHeight;
  }

  function place(): void {
    if (button === null) {
      return;
    }
    const rect = button.getBoundingClientRect();
    const frame = viewport();
    if (clippedBy(rect, { top: 0, left: 0, bottom: frame.height, right: frame.width })) {
      close(false);
      return;
    }
    placement = placeList(rect, frame, LIST_WANTED, contentHeight());
  }

  function onScroll(event: Event): void {
    const target = event.target;
    if (button === null || (list !== null && target instanceof Node && list.contains(target))) {
      return;
    }
    if (target instanceof Element && target.contains(button) && clippedBy(button.getBoundingClientRect(), target.getBoundingClientRect())) {
      close(false);
      return;
    }
    place();
  }

  function reveal(): void {
    if (list === null || active < 0) {
      return;
    }
    const item = list.querySelector<HTMLElement>(`#${optionId(active)}`);
    item?.scrollIntoView({ block: "nearest" });
  }

  function onWindowKey(event: KeyboardEvent): void {
    if (open && event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      close(true);
    }
  }

  function onWindowPointer(event: PointerEvent): void {
    if (!open || !(event.target instanceof Node)) {
      return;
    }
    if (wrapper?.contains(event.target) === true || list?.contains(event.target) === true) {
      return;
    }
    close(false);
  }

  function listen(on: boolean): void {
    if (on) {
      window.addEventListener("keydown", onWindowKey, true);
      window.addEventListener("pointerdown", onWindowPointer, true);
      window.addEventListener("resize", place);
      window.addEventListener("scroll", onScroll, true);
    } else {
      window.removeEventListener("keydown", onWindowKey, true);
      window.removeEventListener("pointerdown", onWindowPointer, true);
      window.removeEventListener("resize", place);
      window.removeEventListener("scroll", onScroll, true);
    }
  }

  async function show(start: number): Promise<void> {
    if (disabled || open || options.length === 0) {
      return;
    }
    active = start >= 0 && options[start]?.disabled !== true ? start : edgeOption(options, "first");
    place();
    open = true;
    listen(true);
    await tick();
    if (!open) {
      return;
    }
    if (list !== null && typeof list.showPopover === "function" && !list.matches(":popover-open")) {
      list.showPopover();
    }
    place();
    await tick();
    reveal();
  }

  function close(refocus: boolean): void {
    if (!open) {
      return;
    }
    open = false;
    listen(false);
    if (list !== null && typeof list.hidePopover === "function" && list.matches(":popover-open")) {
      list.hidePopover();
    }
    if (refocus) {
      button?.focus();
    }
  }

  function commit(index: number): void {
    const option = options[index];
    if (option === undefined || option.disabled === true) {
      return;
    }
    const changed = !Object.is(option.value, value);
    value = option.value;
    close(true);
    if (changed) {
      onchange?.(option.value);
    }
  }

  function move(next: number): void {
    if (next >= 0) {
      active = next;
      void tick().then(reveal);
    }
  }

  function seek(key: string): void {
    const now = Date.now();
    typed = now - typedAt > TYPEAHEAD_RESET_MS ? key : typed + key;
    typedAt = now;
    const from = open ? active : selectedIndex;
    const found = typeahead(options, typed, from);
    if (found < 0) {
      return;
    }
    if (open) {
      move(found);
    } else {
      void show(found);
    }
  }

  function onKey(event: KeyboardEvent): void {
    const action = selectAction(event, open);
    if (action === null) {
      return;
    }
    if (action === "commit-leave") {
      commit(active);
      return;
    }
    event.preventDefault();
    event.stopPropagation();
    switch (action) {
      case "open":
        void show(selectedIndex);
        break;
      case "close":
        close(true);
        break;
      case "commit":
        commit(active);
        break;
      case "next":
        move(stepOption(options, active, 1));
        break;
      case "previous":
        move(stepOption(options, active, -1));
        break;
      case "first":
        move(edgeOption(options, "first"));
        break;
      case "last":
        move(edgeOption(options, "last"));
        break;
      case "page-down":
        move(stepOption(options, active, SELECT_PAGE));
        break;
      case "page-up":
        move(stepOption(options, active, -SELECT_PAGE));
        break;
      case "type":
        seek(event.key);
        break;
    }
  }

  function pick(event: MouseEvent): void {
    const item = event.target instanceof Element ? event.target.closest("[data-index]") : null;
    if (item === null) {
      return;
    }
    event.preventDefault();
    commit(Number(item.getAttribute("data-index")));
  }

  function toggle(): void {
    if (open) {
      close(true);
    } else {
      void show(selectedIndex);
    }
  }

  function onBlur(event: FocusEvent): void {
    const next = event.relatedTarget;
    if (!open) {
      return;
    }
    if (next instanceof Node && (wrapper?.contains(next) === true || list?.contains(next) === true)) {
      return;
    }
    close(false);
  }

  $effect(() => {
    if (disabled && open) {
      close(false);
    }
  });

  onDestroy(() => listen(false));
</script>

{#snippet glyph(paths: readonly string[])}
  <svg class="option-glyph" viewBox="0 0 24 24" aria-hidden="true" focusable="false">
    {#each paths as path, index (index)}
      <path d={path} />
    {/each}
  </svg>
{/snippet}

<div class="rcord-select" class:block class:compact class:open bind:this={wrapper}>
  <button
    bind:this={button}
    {id}
    type="button"
    class="trigger"
    role="combobox"
    aria-haspopup="listbox"
    aria-expanded={open}
    aria-controls={listId}
    aria-activedescendant={open && active >= 0 ? optionId(active) : undefined}
    aria-label={label}
    aria-labelledby={labelledby}
    data-testid={testid}
    data-value={selected === null ? "" : String(selected.value)}
    {disabled}
    onclick={toggle}
    onkeydown={onKey}
    onblur={onBlur}
  >
    <span class="current" class:placeholder={selected === null}
      >{#if selected?.paths}{@render glyph(selected.paths)}{:else if selected?.emoji}<span class="option-emoji" aria-hidden="true"
            >{selected.emoji}</span
          >{/if}{selected?.label ??
        placeholder}</span
    >
    <span class="chevron" aria-hidden="true"><Icon name="chevron-down" size={16} /></span>
  </button>
  <ul
    bind:this={list}
    use:portal={() => button}
    id={listId}
    class="listbox"
    class:above={placement.above}
    class:shown={open}
    role="listbox"
    popover="manual"
    tabindex="-1"
    aria-label={label}
    aria-labelledby={labelledby}
    data-testid={testid === undefined ? undefined : `${testid}-list`}
    style:top={placement.top === null ? "auto" : `${placement.top}px`}
    style:bottom={placement.bottom === null ? "auto" : `${placement.bottom}px`}
    style:left={`${placement.left}px`}
    style:width={`${placement.width}px`}
    style:max-height={`${placement.maxHeight}px`}
    onclick={pick}
    onkeydown={onKey}
    onblur={onBlur}
  >
    {#each options as option, index (index)}
      <li
        id={optionId(index)}
        class="option"
        class:active={index === active}
        class:chosen={index === selectedIndex}
        role="option"
        aria-selected={index === selectedIndex}
        aria-disabled={option.disabled === true ? "true" : undefined}
        data-testid={testid === undefined ? undefined : `${testid}-option`}
        data-value={String(option.value)}
        data-index={index}
        onpointerdown={(event) => event.preventDefault()}
        onpointermove={() => {
          if (option.disabled !== true) {
            active = index;
          }
        }}
      >
        {#if option.paths}
          {@render glyph(option.paths)}
        {:else if option.emoji}
          <span class="option-emoji" aria-hidden="true">{option.emoji}</span>
        {/if}
        <span class="option-text">
          <span class="option-label">{option.label}</span>
          {#if option.hint}
            <span class="option-hint">{option.hint}</span>
          {/if}
        </span>
        {#if index === selectedIndex}
          <span class="check" aria-hidden="true"><Icon name="check" size={14} /></span>
        {/if}
      </li>
    {/each}
  </ul>
</div>

<style>
  .rcord-select {
    position: relative;
    display: inline-flex;
    min-width: 0;
  }
  .rcord-select.block {
    display: flex;
    width: 100%;
  }
  .trigger {
    display: flex;
    flex: 1;
    align-items: center;
    justify-content: space-between;
    gap: var(--rcord-space-2);
    box-sizing: border-box;
    min-width: 0;
    min-height: var(--rcord-control-height);
    padding: 0.4375rem 0.5rem 0.4375rem 0.75rem;
    border: 1px solid var(--rcord-border-muted);
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-surface-inset);
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-md);
    font-weight: var(--rcord-font-weight-medium);
    text-align: left;
    cursor: pointer;
    transition:
      border-color var(--rcord-transition),
      box-shadow var(--rcord-transition),
      background-color var(--rcord-transition);
  }
  .compact .trigger {
    min-height: var(--rcord-control-height-sm);
    padding: 0.1875rem 0.375rem 0.1875rem 0.625rem;
    font-size: var(--rcord-font-size-sm);
  }
  .trigger:hover:not(:disabled) {
    border-color: var(--rcord-border-strong);
  }
  .trigger:focus-visible,
  .open .trigger {
    border-color: var(--rcord-brand);
    box-shadow: 0 0 0 3px var(--rcord-state-focus-glow);
    outline: none;
  }
  .trigger:disabled {
    opacity: var(--rcord-state-disabled-opacity);
    cursor: default;
  }
  .current {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .current.placeholder {
    color: var(--rcord-text-faint);
  }
  .chevron {
    display: flex;
    flex: none;
    color: var(--rcord-text-muted);
    transition: transform var(--rcord-motion-slow) var(--rcord-ease);
  }
  .open .chevron {
    transform: rotate(180deg);
  }
  .listbox {
    position: fixed;
    inset: auto;
    z-index: var(--rcord-z-select, 1000);
    display: none;
    flex-direction: column;
    gap: 1px;
    box-sizing: border-box;
    margin: 0;
    padding: 4px;
    overflow-y: auto;
    border: 1px solid var(--rcord-border-muted);
    border-radius: var(--rcord-radius-lg);
    background-color: var(--rcord-bg-floating);
    color: var(--rcord-text-normal);
    box-shadow: var(--rcord-elevation-3);
    list-style: none;
    transform-origin: top center;
  }
  .listbox.above {
    transform-origin: bottom center;
  }
  .listbox.shown {
    display: flex;
    animation: rcord-select-in var(--rcord-motion-slow) var(--rcord-ease);
  }
  .option {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--rcord-space-2);
    min-height: var(--rcord-item-height);
    padding: 6px 8px 6px 10px;
    border-radius: var(--rcord-radius-sm);
    font-size: var(--rcord-font-size-md);
    font-weight: var(--rcord-font-weight-medium);
    cursor: pointer;
    user-select: none;
  }
  .option.active {
    background-color: var(--rcord-state-active);
    color: var(--rcord-text-strong);
  }
  .option.chosen {
    color: var(--rcord-text-strong);
  }
  .option[aria-disabled="true"] {
    opacity: var(--rcord-state-disabled-opacity);
    cursor: default;
  }
  .option-text {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }
  .option-emoji {
    flex: none;
    font-size: 1.125em;
    line-height: 1;
  }
  .option-glyph {
    flex: none;
    width: 16px;
    height: 16px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.75;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .current .option-glyph {
    margin-right: var(--rcord-space-2);
    vertical-align: -3px;
  }
  .current .option-emoji {
    margin-right: var(--rcord-space-2);
  }
  .option-label {
    overflow-wrap: anywhere;
  }
  .option-hint {
    color: var(--rcord-text-faint);
    font-size: var(--rcord-font-size-xs);
    font-weight: var(--rcord-font-weight-regular);
    overflow-wrap: anywhere;
  }
  .check {
    display: flex;
    flex: none;
    color: var(--rcord-text-accent);
  }
  @keyframes rcord-select-in {
    from {
      opacity: 0;
      transform: translateY(-4px) scale(0.98);
    }
    to {
      opacity: 1;
      transform: none;
    }
  }
  @media (max-width: 767px) {
    .trigger,
    .compact .trigger {
      min-height: 44px;
    }
    .option {
      min-height: 44px;
    }
  }
</style>
