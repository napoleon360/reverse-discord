<script lang="ts">
  type Props = {
    value: number;
    min: number;
    max: number;
    step?: number;
    label: string;
    testid?: string;
    disabled?: boolean;
    marks?: readonly number[];
    format?: (value: number) => string;
    oninput?: (value: number) => void;
    onchange?: (value: number) => void;
  };

  let {
    value = $bindable(),
    min,
    max,
    step = 1,
    label,
    testid,
    disabled = false,
    marks = [],
    format = (current: number) => String(current),
    oninput,
    onchange,
  }: Props = $props();

  const fill = $derived(max > min ? ((Math.min(Math.max(value, min), max) - min) / (max - min)) * 100 : 0);

  function read(event: Event): number {
    return Number((event.currentTarget as HTMLInputElement).value);
  }
</script>

<div class="slider" class:disabled aria-disabled={disabled ? "true" : undefined}>
  <div class="head">
    <span class="label">{label}</span>
    <output class="value" data-testid={testid === undefined ? undefined : `${testid}-value`}>{format(value)}</output>
  </div>
  <input
    class="rcord-range"
    type="range"
    {min}
    {max}
    {step}
    {disabled}
    {value}
    aria-label={label}
    aria-valuetext={format(value)}
    data-testid={testid}
    style:--fill={`${fill}%`}
    oninput={(event) => {
      value = read(event);
      oninput?.(value);
    }}
    onchange={(event) => onchange?.(read(event))}
  />
  {#if marks.length > 0}
    <div class="marks" aria-hidden="true">
      {#each marks as mark (mark)}
        <span style:left={`${max > min ? ((mark - min) / (max - min)) * 100 : 0}%`}>{format(mark)}</span>
      {/each}
    </div>
  {/if}
</div>

<style>
  .slider {
    display: flex;
    flex-direction: column;
    gap: var(--rcord-space-2);
    min-width: 0;
  }
  .slider.disabled {
    opacity: var(--rcord-state-disabled-opacity);
  }
  .head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: var(--rcord-space-3);
  }
  .label {
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-base);
    font-weight: var(--rcord-font-weight-medium);
  }
  .value {
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-sm);
    font-variant-numeric: tabular-nums;
  }
  .marks {
    position: relative;
    height: 1rem;
    margin: 0 9px;
  }
  .marks span {
    position: absolute;
    top: 0;
    color: var(--rcord-text-faint);
    font-size: var(--rcord-font-size-2xs);
    transform: translateX(-50%);
    white-space: nowrap;
  }
</style>
