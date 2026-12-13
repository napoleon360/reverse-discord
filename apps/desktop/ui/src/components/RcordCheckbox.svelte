<script lang="ts">
  type Props = {
    checked: boolean;
    label: string;
    hint?: string;
    testid?: string;
    disabled?: boolean;
    chip?: boolean;
    onchange?: (checked: boolean) => void;
  };

  let { checked = $bindable(), label, hint, testid, disabled = false, chip = false, onchange }: Props = $props();

  function flip(): void {
    if (disabled) {
      return;
    }
    checked = !checked;
    onchange?.(checked);
  }
</script>

<button
  type="button"
  role="checkbox"
  class="checkbox"
  class:chip
  class:on={checked}
  aria-checked={checked}
  {disabled}
  title={chip ? hint : undefined}
  data-testid={testid}
  onclick={flip}
>
  <span class="box" aria-hidden="true">
    <svg viewBox="0 0 16 16" focusable="false">
      <path d="M3.5 8.4l3 3 6-6.6" />
    </svg>
  </span>
  <span class="text">
    <span class="label">{label}</span>
    {#if hint && !chip}
      <span class="hint">{hint}</span>
    {/if}
  </span>
</button>

<style>
  .checkbox {
    display: inline-flex;
    align-items: flex-start;
    gap: 10px;
    box-sizing: border-box;
    min-width: 0;
    max-width: 100%;
    padding: 4px 2px;
    border: 0;
    border-radius: var(--rcord-radius-sm);
    background: none;
    color: var(--rcord-text-normal);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .checkbox.chip {
    align-items: center;
    gap: 6px;
    padding: 5px 10px 5px 7px;
    border: 1px solid var(--rcord-border-muted);
    border-radius: var(--rcord-radius-pill);
    background-color: var(--rcord-surface-inset);
    transition:
      border-color var(--rcord-motion-fast) var(--rcord-ease),
      background-color var(--rcord-motion-fast) var(--rcord-ease),
      transform var(--rcord-motion-fast) var(--rcord-ease);
  }
  .checkbox.chip.on {
    border-color: var(--rcord-brand);
    background-color: var(--rcord-bg-accent-soft);
    color: var(--rcord-text-strong);
  }
  .checkbox.chip:hover:not(:disabled) {
    border-color: var(--rcord-border-strong);
  }
  .checkbox.chip:active:not(:disabled) {
    transform: scale(0.97);
  }
  .checkbox:focus-visible {
    outline: 2px solid var(--rcord-focus-ring);
    outline-offset: 2px;
  }
  .checkbox:disabled {
    cursor: default;
  }
  .box {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    box-sizing: border-box;
    width: 18px;
    height: 18px;
    margin-top: 1px;
    border: 1.5px solid var(--rcord-border-strong);
    border-radius: 5px;
    background-color: var(--rcord-bg-input);
    transition:
      background-color var(--rcord-motion-fast) var(--rcord-ease),
      border-color var(--rcord-motion-fast) var(--rcord-ease);
  }
  .chip .box {
    width: 16px;
    height: 16px;
    margin-top: 0;
    border-radius: 50%;
  }
  .on .box {
    border-color: transparent;
    background-color: var(--rcord-accent);
    background-image: var(--rcord-accent-gradient);
  }
  .checkbox:disabled:not(.on) .box {
    opacity: var(--rcord-state-disabled-opacity);
  }
  svg {
    width: 12px;
    height: 12px;
    fill: none;
    stroke: var(--rcord-text-on-accent);
    stroke-width: 2.2;
    stroke-linecap: round;
    stroke-linejoin: round;
    stroke-dasharray: 14;
    stroke-dashoffset: 14;
    transition: stroke-dashoffset var(--rcord-motion-slow) var(--rcord-ease);
  }
  .on svg {
    stroke-dashoffset: 0;
  }
  .text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .label {
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-sm);
    font-weight: var(--rcord-font-weight-medium);
    overflow-wrap: break-word;
  }
  .chip .label {
    color: inherit;
    font-weight: var(--rcord-font-weight-semibold);
  }
  .checkbox:disabled .label {
    color: var(--rcord-text-muted);
  }
  .checkbox.chip.on:disabled .label {
    color: var(--rcord-text-strong);
  }
  .hint {
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
    line-height: var(--rcord-line-height-normal);
  }
  @media (max-width: 767px) {
    .checkbox {
      min-height: 44px;
      align-items: center;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .checkbox.chip,
    .box,
    svg {
      transition: none;
    }
    .checkbox.chip:active:not(:disabled) {
      transform: none;
    }
  }
</style>
