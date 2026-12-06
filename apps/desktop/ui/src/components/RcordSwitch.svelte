<script lang="ts">
  type Props = {
    checked: boolean;
    label: string;
    hint?: string;
    testid?: string;
    disabled?: boolean;
    bare?: boolean;
    onchange?: (checked: boolean) => void;
  };

  let { checked = $bindable(), label, hint, testid, disabled = false, bare = false, onchange }: Props = $props();

  function flip(): void {
    if (disabled) {
      return;
    }
    checked = !checked;
    onchange?.(checked);
  }
</script>

{#if bare}
  <button
    type="button"
    class="track"
    role="switch"
    aria-checked={checked}
    aria-label={label}
    data-testid={testid}
    {disabled}
    onclick={flip}
  >
    <span class="thumb" aria-hidden="true"></span>
  </button>
{:else}
  <div class="row" class:disabled>
    <span class="text">
      <span class="label">{label}</span>
      {#if hint}
        <span class="hint">{hint}</span>
      {/if}
    </span>
    <button
      type="button"
      class="track"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      data-testid={testid}
      {disabled}
      onclick={flip}
    >
      <span class="thumb" aria-hidden="true"></span>
    </button>
  </div>
{/if}

<style>
  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--rcord-space-4);
    min-width: 0;
    padding: var(--rcord-space-1) 0;
  }
  .row.disabled .track {
    opacity: var(--rcord-state-disabled-opacity);
  }
  .row.disabled .label {
    color: var(--rcord-text-muted);
  }
  .text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .label {
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-base);
    font-weight: var(--rcord-font-weight-medium);
  }
  .hint {
    color: var(--rcord-text-faint);
    font-size: var(--rcord-font-size-sm);
    line-height: var(--rcord-line-height-normal);
  }
  .track {
    position: relative;
    flex: none;
    box-sizing: border-box;
    width: var(--rcord-switch-width);
    height: var(--rcord-switch-height);
    padding: 0;
    border: 1px solid var(--rcord-border-strong);
    border-radius: var(--rcord-radius-pill);
    background-color: var(--rcord-button-muted-bg);
    cursor: pointer;
    transition:
      background-color var(--rcord-transition),
      border-color var(--rcord-transition),
      box-shadow var(--rcord-transition);
  }
  .track:hover:not(:disabled) {
    border-color: var(--rcord-text-faint);
  }
  .track[aria-checked="true"] {
    border-color: transparent;
    background-color: var(--rcord-accent);
    background-image: var(--rcord-accent-gradient);
  }
  .track:disabled {
    cursor: default;
  }
  .track:focus-visible {
    box-shadow: 0 0 0 3px var(--rcord-state-focus-glow);
  }
  .thumb {
    position: absolute;
    top: 50%;
    left: 3px;
    width: calc(var(--rcord-switch-height) - 8px);
    height: calc(var(--rcord-switch-height) - 8px);
    border-radius: 50%;
    background-color: var(--rcord-switch-thumb);
    box-shadow: var(--rcord-elevation-1);
    transform: translateY(-50%);
    transition:
      left var(--rcord-motion-slow) var(--rcord-ease),
      background-color var(--rcord-transition);
  }
  .track[aria-checked="true"] .thumb {
    left: calc(100% - var(--rcord-switch-height) + 5px);
  }
  @media (max-width: 767px) {
    .track {
      min-width: 0;
      min-height: 0;
    }
    .row {
      min-height: 44px;
    }
  }
</style>
