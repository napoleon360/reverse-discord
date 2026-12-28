<script lang="ts">
  import { dayName, figure, niceTop } from "../../lib/insights";

  type Point = { day: string; up: number | null; down?: number; said: string };
  type Props = { title: string; points: Point[]; kind: "line" | "columns"; format?: (value: number) => string; unit?: number; testid: string };

  let { title, points, kind, format = (value) => figure(value), unit = 1, testid }: Props = $props();

  const HEIGHT = 100;

  let chosen = $state<number | null>(null);
  let focused = $state(false);

  const id = $props.id();
  const known = $derived(points.flatMap((point) => (point.up === null ? [] : [point.up])));
  const top = $derived.by(() => {
    const highest = Math.max(0, ...known);
    return kind === "line" ? highest + Math.max(niceTop((highest - Math.min(...known, highest)) / 4), 1) : highest < unit ? niceTop(highest) : niceTop(highest / unit) * unit;
  });
  const mirrored = $derived(points.some((point) => point.down !== undefined));
  const bottom = $derived.by(() => {
    if (kind === "line") {
      return Math.max(Math.min(...known, top) - Math.max(niceTop((top - Math.min(...known, top)) / 4), 1), 0);
    }
    return mirrored ? -niceTop(Math.max(0, ...points.map((point) => point.down ?? 0))) : 0;
  });
  const at = $derived(Math.min(chosen ?? points.length - 1, points.length - 1));
  const active = $derived(points[at]);
  const shown = $derived(active !== undefined && (chosen !== null || focused));
  const place = $derived(((at + 0.5) / points.length) * 100);
  const y = $derived((value: number): number => HEIGHT - ((value - bottom) / (top - bottom)) * HEIGHT);
  const path = $derived.by(() => {
    const parts: string[] = [];
    points.forEach((point, index) => {
      if (point.up === null) {
        return;
      }
      const height = y(point.up);
      const alone = points[index - 1]?.up == null && points[index + 1]?.up == null;
      if (alone) {
        parts.push(`M${index + 0.3} ${height}H${index + 0.7}`);
      } else {
        parts.push(`${points[index - 1]?.up == null ? "M" : "L"}${index + 0.5} ${height}`);
      }
    });
    return parts.join("");
  });

  function follow(event: PointerEvent): void {
    const box = (event.currentTarget as HTMLElement).getBoundingClientRect();
    if (box.width > 0) {
      chosen = Math.min(Math.max(Math.floor(((event.clientX - box.left) / box.width) * points.length), 0), points.length - 1);
    }
  }
</script>

<figure data-testid={testid}>
  <figcaption id={`${id}-title`}>{title}</figcaption>
  <div class="frame">
    <div class="axis" aria-hidden="true">
      <span>{format(top)}</span>
      <span>{mirrored ? `−${format(-bottom)}` : format(bottom)}</span>
    </div>
    <div class="plot" class:focused>
      <svg viewBox={`0 0 ${points.length} ${HEIGHT}`} preserveAspectRatio="none" aria-hidden="true">
        {#each [0, 0.5, 1] as share (share)}
          <line class="grid" x1="0" x2={points.length} y1={share * HEIGHT} y2={share * HEIGHT} />
        {/each}
        {#if shown}
          <rect class="cursor" x={at} y="0" width="1" height={HEIGHT} />
        {/if}
        {#if kind === "line"}
          <path class="line" d={path} />
        {:else}
          {#each points as point, index (point.day)}
            {#if point.up}
              <rect class="up" x={index + 0.12} width="0.76" y={y(point.up)} height={y(0) - y(point.up)} />
            {/if}
            {#if point.down}
              <rect class="down" x={index + 0.12} width="0.76" y={y(0)} height={y(-point.down) - y(0)} />
            {/if}
          {/each}
          <line class="zero" x1="0" x2={points.length} y1={y(0)} y2={y(0)} />
        {/if}
      </svg>
      {#if shown && kind === "line" && active.up !== null}
        <span class="dot" style:left={`${place}%`} style:top={`${y(active.up)}%`}></span>
      {/if}
      <input
        type="range"
        min="0"
        max={points.length - 1}
        step="1"
        bind:value={() => at, (value) => (chosen = value)}
        aria-labelledby={`${id}-title`}
        aria-valuetext={active === undefined ? "" : `${dayName(active.day, true)} : ${active.said}`}
        onpointermove={follow}
        onpointerleave={() => (chosen = null)}
        onfocus={(event) => (focused = event.currentTarget.matches(":focus-visible"))}
        onblur={() => {
          focused = false;
          chosen = null;
        }}
      />
      {#if shown}
        <p class="bubble" style:left={`${place}%`} style:transform={`translateX(-${place}%)`} aria-hidden="true" data-testid={`${testid}-bubble`}>
          <strong>{dayName(active.day, true)}</strong>
          <span>{active.said}</span>
        </p>
      {/if}
    </div>
  </div>
  <p class="ends" aria-hidden="true">
    <span>{dayName(points[0]?.day ?? "")}</span><span>{dayName(points.at(-1)?.day ?? "")}</span>
  </p>
</figure>

<style>
  figure {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
    margin: 0;
  }
  figcaption {
    color: var(--rcord-text-strong);
    font-size: 0.8125rem;
    font-weight: 600;
  }
  .frame {
    display: grid;
    grid-template-columns: 52px minmax(0, 1fr);
    gap: 8px;
  }
  .axis {
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    color: var(--rcord-text-muted);
    font-size: 0.6875rem;
    font-variant-numeric: tabular-nums;
    line-height: 1;
    text-align: right;
    white-space: nowrap;
  }
  .plot {
    position: relative;
    height: 120px;
    border-radius: 4px;
  }
  .plot.focused {
    outline: 2px solid var(--rcord-text-accent);
    outline-offset: 2px;
  }
  svg {
    display: block;
    width: 100%;
    height: 100%;
    overflow: visible;
  }
  .grid,
  .zero {
    stroke: var(--rcord-border-muted);
    stroke-width: 1;
    vector-effect: non-scaling-stroke;
  }
  .zero {
    stroke: var(--rcord-border-neutral);
  }
  .cursor {
    fill: var(--rcord-bg-selected);
  }
  .line {
    fill: none;
    stroke: var(--rcord-text-accent);
    stroke-linecap: round;
    stroke-linejoin: round;
    stroke-width: 2;
    vector-effect: non-scaling-stroke;
  }
  .up {
    fill: var(--rcord-text-accent);
  }
  .down {
    fill: var(--rcord-text-muted);
  }
  .dot {
    position: absolute;
    width: 8px;
    height: 8px;
    margin: -5px 0 0 -5px;
    border: 1px solid var(--rcord-bg-primary);
    border-radius: 50%;
    background-color: var(--rcord-text-accent);
    pointer-events: none;
  }
  .plot input {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    margin: 0;
    opacity: 0;
    cursor: crosshair;
    touch-action: pan-y;
  }
  .bubble {
    position: absolute;
    bottom: calc(100% + 6px);
    z-index: 1;
    display: flex;
    flex-direction: column;
    box-sizing: border-box;
    width: max-content;
    max-width: 100%;
    margin: 0;
    padding: 6px 10px;
    border: 1px solid var(--rcord-border-strong);
    border-radius: 6px;
    background-color: var(--rcord-bg-floating);
    color: var(--rcord-text-normal);
    font-size: 0.75rem;
    font-variant-numeric: tabular-nums;
    pointer-events: none;
  }
  .bubble strong {
    color: var(--rcord-text-strong);
  }
  .ends {
    display: flex;
    justify-content: space-between;
    margin: 0 0 0 60px;
    color: var(--rcord-text-muted);
    font-size: 0.6875rem;
  }
</style>
