<script lang="ts">
  import {
    CLASS_META,
    curveArea,
    curveLine,
    curvePoints,
    evalText,
    moveLabel,
    plyAtX,
  } from "../../../lib/games/chessReviewView";
  import type { KeyMoment, MoveClass, ReviewPly } from "../../../lib/games/chessReviewView";
  import { tick } from "svelte";
  import { tabTarget } from "../../../lib/tabKeys";
  import ClassBadge from "./ClassBadge.svelte";

  type Props = {
    wins: number[];
    plies: ReviewPly[];
    moments: KeyMoment[];
    current: number;
    flipped: boolean;
    onjump: (index: number) => void;
  };

  let { wins, plies, moments, current, flipped, onjump }: Props = $props();

  const WIDTH = 600;
  const HEIGHT = 120;
  const MARKED: readonly MoveClass[] = ["brilliant", "great", "miss", "mistake", "blunder"];

  let hover = $state<number | null>(null);
  let focused = $state(false);
  let box = $state<HTMLDivElement | null>(null);
  let strip = $state<HTMLDivElement | null>(null);
  let roving = $state<number | null>(null);

  const points = $derived(curvePoints(wins, WIDTH, HEIGHT));
  const total = $derived(plies.length);
  const shown = $derived(hover ?? (focused ? current : null));
  const markers = $derived(
    plies.flatMap((ply, index) => {
      const moment = moments.some((entry) => entry.ply === ply.ply);
      if (ply.cls === null || (!MARKED.includes(ply.cls) && !moment)) {
        return [];
      }
      const point = points[index + 1];
      return point === undefined ? [] : [{ index, cls: ply.cls, x: point.x / WIDTH, y: flipped ? 1 - point.y / HEIGHT : point.y / HEIGHT }];
    }),
  );
  const cursorX = $derived(total === 0 ? 0 : ((current + 1) / total) * 100);
  const resting = $derived.by(() => {
    if (markers.length === 0) {
      return -1;
    }
    let found = 0;
    for (const [position, marker] of markers.entries()) {
      if (marker.index <= current) {
        found = position;
      }
    }
    return found;
  });
  const tabStop = $derived(roving !== null && roving < markers.length ? roving : resting);

  function describe(index: number): string {
    if (index < 0) {
      return "Position de départ";
    }
    const ply = plies[index];
    if (ply === undefined) {
      return "";
    }
    const cls = ply.cls === null ? "" : `, ${CLASS_META[ply.cls].label}`;
    return `${moveLabel(ply.moveNumber, ply.side, ply.san)}, ${evalText(ply.eval)}${cls}`;
  }

  function indexAt(clientX: number): number {
    if (box === null) {
      return current;
    }
    const rect = box.getBoundingClientRect();
    return plyAtX(clientX - rect.left, total, rect.width) - 1;
  }

  function onPointer(event: PointerEvent): void {
    if (total === 0) {
      return;
    }
    onjump(Math.max(-1, Math.min(total - 1, indexAt(event.clientX))));
  }

  async function onMarkerKey(event: KeyboardEvent, position: number): Promise<void> {
    const next = tabTarget(markers.length, position, event.key);
    if (next === null) {
      return;
    }
    event.preventDefault();
    event.stopPropagation();
    roving = next;
    await tick();
    strip?.querySelectorAll<HTMLButtonElement>("button")[next]?.focus();
  }

  function markerName(index: number): string {
    return `Aller au coup ${describe(index)}`;
  }

  function onKey(event: KeyboardEvent): void {
    const next =
      event.key === "ArrowLeft" || event.key === "ArrowDown"
        ? current - 1
        : event.key === "ArrowRight" || event.key === "ArrowUp"
          ? current + 1
          : event.key === "Home"
            ? -1
            : event.key === "End"
              ? total - 1
              : event.key === "PageDown"
                ? current - 10
                : event.key === "PageUp"
                  ? current + 10
                  : null;
    if (next === null) {
      return;
    }
    event.preventDefault();
    event.stopPropagation();
    onjump(Math.max(-1, Math.min(total - 1, next)));
  }
</script>

<div class="curve-wrap">
  <div
    class="curve"
    class:flipped
    role="slider"
    tabindex="0"
    aria-label="Courbe d'évaluation de la partie"
    aria-valuemin={0}
    aria-valuemax={total}
    aria-valuenow={current + 1}
    aria-valuetext={describe(current)}
    data-testid="review-curve"
    data-current={current}
    bind:this={box}
    onpointerdown={onPointer}
    onpointermove={(event) => (hover = total === 0 ? null : Math.max(-1, Math.min(total - 1, indexAt(event.clientX))))}
    onpointerleave={() => (hover = null)}
    onkeydown={onKey}
    onfocus={() => (focused = true)}
    onblur={() => (focused = false)}
  >
    <svg viewBox={`0 0 ${WIDTH} ${HEIGHT}`} preserveAspectRatio="none" aria-hidden="true" focusable="false">
      <rect class="black-side" x="0" y="0" width={WIDTH} height={HEIGHT} />
      <path class="white-side" d={curveArea(points, HEIGHT)} />
      <line class="middle" x1="0" y1={HEIGHT / 2} x2={WIDTH} y2={HEIGHT / 2} />
      <path class="trace" d={curveLine(points)} />
    </svg>
    <span class="cursor" style:left={`${cursorX}%`} aria-hidden="true" data-testid="review-curve-cursor"></span>
    {#if shown !== null}
      {@const left = total === 0 ? 0 : ((shown + 1) / total) * 100}
      <span class="tip" class:end={left > 70} style:left={`${left}%`} aria-hidden="true" data-testid="review-curve-tip">{describe(shown)}</span>
    {/if}
  </div>
  {#if markers.length > 0}
    <div class="markers" role="toolbar" aria-label="Coups marqués sur la courbe" data-testid="review-curve-markers" bind:this={strip}>
      {#each markers as marker, position (marker.index)}
        <button
          type="button"
          class="marker"
          class:active={marker.index === current}
          style:left={`clamp(var(--marker-half), ${marker.x * 100}%, calc(100% - var(--marker-half)))`}
          style:top={`clamp(var(--marker-half), ${marker.y * 100}%, calc(100% - var(--marker-half)))`}
          tabindex={position === tabStop ? 0 : -1}
          aria-label={markerName(marker.index)}
          aria-current={marker.index === current ? "step" : undefined}
          title={describe(marker.index)}
          data-index={marker.index}
          data-class={marker.cls}
          data-testid="review-curve-marker"
          onclick={() => {
            roving = position;
            onjump(marker.index);
          }}
          onfocus={() => (roving = position)}
          onpointerenter={() => (hover = marker.index)}
          onpointerleave={() => (hover = null)}
          onkeydown={(event) => void onMarkerKey(event, position)}
        >
          <ClassBadge cls={marker.cls} size="xs" spoken={false} />
        </button>
      {/each}
    </div>
  {/if}
</div>

<style>
  .curve-wrap {
    --marker-half: 10px;
    position: relative;
    padding: 0 8px;
  }
  .curve {
    position: relative;
    height: 96px;
    border-radius: var(--rcord-radius-sm);
    cursor: pointer;
    touch-action: pan-y;
  }
  .curve:focus-visible {
    outline: 2px solid var(--rcord-focus-ring);
    outline-offset: 3px;
  }
  .curve.flipped svg {
    transform: scaleY(-1);
  }
  svg {
    display: block;
    width: 100%;
    height: 100%;
    overflow: hidden;
    border-radius: var(--rcord-radius-sm);
    box-shadow: inset 0 0 0 1px var(--rcord-border-subtle);
  }
  .black-side {
    fill: var(--rcord-eval-black);
  }
  .white-side {
    fill: var(--rcord-eval-white);
  }
  .middle {
    stroke: var(--rcord-text-muted);
    stroke-width: 1;
    stroke-dasharray: 4 4;
    vector-effect: non-scaling-stroke;
  }
  .trace {
    fill: none;
    stroke: var(--rcord-text-accent);
    stroke-width: 1.5;
    vector-effect: non-scaling-stroke;
  }
  .cursor {
    position: absolute;
    top: -4px;
    bottom: -4px;
    width: 2px;
    margin-left: -1px;
    background-color: var(--rcord-text-accent);
    pointer-events: none;
  }
  .markers {
    position: absolute;
    top: 0;
    right: 8px;
    left: 8px;
    height: 96px;
    pointer-events: none;
  }
  .marker {
    position: absolute;
    z-index: 1;
    display: flex;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: none;
    cursor: pointer;
    pointer-events: auto;
    transform: translate(-50%, -50%);
  }
  .marker.active {
    z-index: 2;
    outline: 2px solid var(--rcord-text-strong);
    outline-offset: 1px;
  }
  .marker:focus-visible {
    z-index: 3;
    outline: 2px solid var(--rcord-focus-ring);
    outline-offset: 2px;
  }
  @media (pointer: coarse) {
    .marker::before {
      position: absolute;
      inset: -12px;
      content: "";
    }
  }
  .tip {
    position: absolute;
    bottom: calc(100% + 6px);
    z-index: 3;
    padding: 4px 8px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-sm);
    background-color: var(--rcord-surface-raised);
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-xs, 12px);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    pointer-events: none;
    transform: translateX(-50%);
  }
  .tip.end {
    transform: translateX(-90%);
  }
</style>
