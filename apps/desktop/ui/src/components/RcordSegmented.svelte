<script lang="ts" generics="T">
  import type { Snippet } from "svelte";
  import { rovingIndex, segmentStep } from "../lib/segmented";
  import type { Segment } from "../lib/segmented";

  type Props = {
    value: T;
    options: readonly Segment<T>[];
    label?: string;
    labelledby?: string;
    describedby?: string;
    disabled?: boolean;
    compact?: boolean;
    stretch?: boolean;
    testid?: string;
    onchange?: (value: T) => void;
    item?: Snippet<[Segment<T>, boolean]>;
  };

  let {
    value = $bindable(),
    options,
    label,
    labelledby,
    describedby,
    disabled = false,
    compact = false,
    stretch = false,
    testid,
    onchange,
    item,
  }: Props = $props();

  let buttons = $state<(HTMLButtonElement | undefined)[]>([]);

  const roving = $derived(rovingIndex(options, value));

  function choose(index: number, focus: boolean): void {
    const option = options[index];
    if (disabled || option === undefined || option.disabled === true) {
      return;
    }
    if (focus) {
      buttons[index]?.focus();
    }
    if (Object.is(option.value, value)) {
      return;
    }
    if (onchange) {
      onchange(option.value);
    } else {
      value = option.value;
    }
  }

  function onKey(event: KeyboardEvent, index: number): void {
    const next = segmentStep(options, index, event.key);
    if (next === null) {
      return;
    }
    event.preventDefault();
    choose(next, true);
  }
</script>

<div
  class="segmented"
  class:compact
  class:stretch
  class:locked={disabled}
  role="radiogroup"
  aria-label={label}
  aria-labelledby={labelledby}
  aria-describedby={describedby}
  aria-disabled={disabled ? "true" : undefined}
  data-testid={testid}
>
  {#each options as option, index (index)}
    {@const on = Object.is(option.value, value)}
    <button
      bind:this={buttons[index]}
      type="button"
      role="radio"
      class="segment"
      class:on
      aria-checked={on}
      tabindex={index === roving ? 0 : -1}
      disabled={disabled || option.disabled === true}
      title={option.hint}
      data-testid={option.testid}
      data-value={String(option.value)}
      onclick={() => choose(index, false)}
      onkeydown={(event) => onKey(event, index)}
    >
      {#if item}
        {@render item(option, on)}
      {:else}
        <span class="text">{option.label}</span>
      {/if}
    </button>
  {/each}
</div>

<style>
  .segmented {
    display: inline-flex;
    flex-wrap: wrap;
    gap: 4px;
    box-sizing: border-box;
    max-width: 100%;
    min-width: 0;
    padding: 3px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-surface-inset);
  }
  .segmented.stretch {
    display: flex;
  }
  .stretch .segment {
    flex: 1 1 0;
  }
  .segment {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    box-sizing: border-box;
    min-height: 30px;
    padding: 4px 12px;
    border: 1px solid transparent;
    border-radius: var(--rcord-radius-sm);
    background-color: transparent;
    color: var(--rcord-text-normal);
    font: inherit;
    font-size: var(--rcord-font-size-sm);
    font-weight: var(--rcord-font-weight-semibold);
    font-variant-numeric: tabular-nums;
    line-height: 1.2;
    text-align: center;
    cursor: pointer;
    transition:
      background-color var(--rcord-motion-fast) var(--rcord-ease),
      border-color var(--rcord-motion-fast) var(--rcord-ease),
      color var(--rcord-motion-fast) var(--rcord-ease),
      box-shadow var(--rcord-motion-fast) var(--rcord-ease),
      transform var(--rcord-motion-fast) var(--rcord-ease);
  }
  .compact .segment {
    min-height: 26px;
    padding: 2px 9px;
    font-size: var(--rcord-font-size-xs);
  }
  .segment:hover:not(:disabled):not(.on) {
    background-color: var(--rcord-state-hover);
    color: var(--rcord-text-strong);
  }
  .segment:active:not(:disabled) {
    transform: scale(0.97);
  }
  .segment.on {
    border-color: var(--rcord-brand);
    background-color: var(--rcord-bg-accent-soft);
    color: var(--rcord-text-strong);
    box-shadow: var(--rcord-elevation-1);
    animation: segment-pick var(--rcord-motion-slow) var(--rcord-ease);
  }
  .segment:focus-visible {
    outline: 2px solid var(--rcord-focus-ring);
    outline-offset: 1px;
  }
  .segment:disabled {
    cursor: default;
  }
  .locked .segment.on {
    box-shadow: none;
  }
  .text {
    overflow-wrap: break-word;
    hyphens: manual;
  }
  @keyframes segment-pick {
    from {
      transform: scale(0.94);
    }
  }
  @media (max-width: 767px) {
    .segment,
    .compact .segment {
      min-width: auto;
      min-height: 44px;
      padding: 4px 12px;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .segment {
      transition: none;
    }
    .segment.on {
      animation: none;
    }
    .segment:active:not(:disabled) {
      transform: none;
    }
  }
</style>
