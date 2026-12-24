<script lang="ts">
  import { onMount } from "svelte";
  import { CLIP_MIN_MS, clock, moveHandle } from "../lib/clips/timeline";
  import type { Range } from "../lib/clips/timeline";

  type Props = {
    duration: number;
    range: Range;
    playhead: number;
    bars: readonly number[];
    limit: number | null;
    onrange: (range: Range) => void;
    onseek: (at: number) => void;
    onthumbnails: (canvases: HTMLCanvasElement[]) => void;
  };

  type Grip = "start" | "end" | "seek";

  const THUMBNAILS = 10;
  const STEP_MS = 100;
  const LEAP_MS = 1_000;
  const PLOT_HEIGHT = 32;

  let { duration, range, playhead, bars, limit, onrange, onseek, onthumbnails }: Props = $props();

  let strip = $state<HTMLDivElement | null>(null);
  let grip = $state<Grip | null>(null);
  const canvases: HTMLCanvasElement[] = $state([]);

  const percent = (at: number): number => (duration <= 0 ? 0 : (Math.min(duration, Math.max(0, at)) / duration) * 100);
  const from = $derived(percent(range.start));
  const to = $derived(percent(range.end));
  const cap = $derived(limit === null || range.end - range.start <= limit ? null : percent(range.start + limit));
  const plot = $derived(
    bars
      .map((level, index) => {
        const height = Math.max(1, level * PLOT_HEIGHT);
        return `M${index * 3 + 1.5} ${(PLOT_HEIGHT - height) / 2}v${height.toFixed(1)}`;
      })
      .join(""),
  );

  onMount(() => onthumbnails([...canvases]));

  function timeAt(clientX: number): number {
    const box = strip?.getBoundingClientRect();
    return box === undefined || box.width === 0 ? 0 : (Math.min(1, Math.max(0, (clientX - box.left) / box.width)) * duration);
  }

  function apply(which: Grip, at: number): void {
    if (which === "seek") {
      onseek(at);
      return;
    }
    const next = moveHandle(range, which, at, duration);
    onrange(next);
    onseek(which === "start" ? next.start : next.end);
  }

  function press(event: PointerEvent, which: Grip): void {
    if (event.button !== 0) {
      return;
    }
    event.stopPropagation();
    grip = which;
    strip?.setPointerCapture(event.pointerId);
    if (which === "seek") {
      apply(which, timeAt(event.clientX));
    }
  }

  function drag(event: PointerEvent): void {
    if (grip !== null) {
      apply(grip, timeAt(event.clientX));
    }
  }

  function nudge(event: KeyboardEvent, which: "start" | "end"): void {
    const step = event.shiftKey ? LEAP_MS : STEP_MS;
    const at = which === "start" ? range.start : range.end;
    const targets: Record<string, number> = {
      ArrowLeft: at - step,
      ArrowDown: at - step,
      ArrowRight: at + step,
      ArrowUp: at + step,
      PageDown: at - LEAP_MS * 5,
      PageUp: at + LEAP_MS * 5,
      Home: which === "start" ? 0 : range.start + CLIP_MIN_MS,
      End: which === "start" ? range.end - CLIP_MIN_MS : duration,
    };
    const target = targets[event.key];
    if (target !== undefined) {
      event.preventDefault();
      event.stopPropagation();
      apply(which, target);
    }
  }
</script>

<div class="timeline" data-testid="clip-timeline">
  <div
    class="strip"
    role="group"
    aria-label="Frise du clip"
    bind:this={strip}
    onpointerdown={(event) => press(event, "seek")}
    onpointermove={drag}
    onpointerup={() => (grip = null)}
    onpointercancel={() => (grip = null)}
  >
    <div class="frames" aria-hidden="true">
      {#each { length: THUMBNAILS }, index (index)}
        <canvas bind:this={canvases[index]} data-testid="clip-thumbnail"></canvas>
      {/each}
    </div>
    <svg class="levels" viewBox={`0 0 ${Math.max(3, bars.length * 3)} ${PLOT_HEIGHT}`} preserveAspectRatio="none" aria-hidden="true" data-testid="clip-levels">
      <path d={plot} />
    </svg>
    <span class="shade" style:left="0" style:width={`${from}%`}></span>
    <span class="shade" style:left={`${to}%`} style:width={`${100 - to}%`}></span>
    {#if cap !== null}
      <span class="shade soft" style:left={`${cap}%`} style:width={`${to - cap}%`}></span>
    {/if}
    <span class="kept" style:left={`${from}%`} style:width={`${to - from}%`}></span>
    <span class="playhead" style:left={`${percent(playhead)}%`} data-testid="clip-playhead"></span>
    <span
      class="handle start"
      role="slider"
      tabindex="0"
      aria-label="Début du clip"
      aria-valuemin={0}
      aria-valuemax={Math.round(range.end - Math.min(CLIP_MIN_MS, duration))}
      aria-valuenow={Math.round(range.start)}
      aria-valuetext={clock(range.start)}
      data-testid="clip-handle-start"
      style:left={`${from}%`}
      onpointerdown={(event) => press(event, "start")}
      onkeydown={(event) => nudge(event, "start")}
    ></span>
    <span
      class="handle end"
      role="slider"
      tabindex="0"
      aria-label="Fin du clip"
      aria-valuemin={Math.round(range.start + Math.min(CLIP_MIN_MS, duration))}
      aria-valuemax={Math.round(duration)}
      aria-valuenow={Math.round(range.end)}
      aria-valuetext={clock(range.end)}
      data-testid="clip-handle-end"
      style:left={`${to}%`}
      onpointerdown={(event) => press(event, "end")}
      onkeydown={(event) => nudge(event, "end")}
    ></span>
  </div>
</div>

<style>
  .timeline {
    padding: 0 14px;
  }
  .strip {
    position: relative;
    height: 84px;
    border-radius: var(--rcord-radius-sm);
    background-color: var(--rcord-media-bg);
    cursor: pointer;
    touch-action: none;
    user-select: none;
  }
  .frames {
    display: flex;
    height: 52px;
    overflow: hidden;
    border-radius: var(--rcord-radius-sm) var(--rcord-radius-sm) 0 0;
  }
  .frames canvas {
    flex: 1;
    width: 0;
    min-width: 0;
    height: 100%;
    object-fit: cover;
  }
  .levels {
    position: absolute;
    right: 0;
    bottom: 0;
    left: 0;
    width: 100%;
    height: 32px;
  }
  .levels path {
    fill: none;
    stroke: var(--rcord-stage-text-muted);
    stroke-width: 2;
  }
  .shade {
    position: absolute;
    top: 0;
    bottom: 0;
    background-color: var(--rcord-stage-scrim);
    pointer-events: none;
  }
  .shade.soft {
    opacity: 0.6;
  }
  .kept {
    position: absolute;
    top: 0;
    bottom: 0;
    box-sizing: border-box;
    border-top: 2px solid var(--rcord-brand);
    border-bottom: 2px solid var(--rcord-brand);
    pointer-events: none;
  }
  .playhead {
    position: absolute;
    top: -4px;
    bottom: -4px;
    width: 2px;
    margin-left: -1px;
    background-color: var(--rcord-stage-text);
    pointer-events: none;
  }
  .handle {
    position: absolute;
    top: 0;
    bottom: 0;
    width: 12px;
    background-color: var(--rcord-brand);
    cursor: ew-resize;
    touch-action: none;
  }
  .handle::before {
    position: absolute;
    top: 0;
    bottom: 0;
    left: -8px;
    width: 28px;
    content: "";
  }
  .handle::after {
    position: absolute;
    top: 50%;
    left: 5px;
    width: 2px;
    height: 20px;
    margin-top: -10px;
    border-radius: 1px;
    background-color: var(--rcord-stage-text);
    content: "";
  }
  .handle.start {
    margin-left: -12px;
    border-radius: var(--rcord-radius-sm) 0 0 var(--rcord-radius-sm);
  }
  .handle.end {
    border-radius: 0 var(--rcord-radius-sm) var(--rcord-radius-sm) 0;
  }
  .handle:focus-visible {
    z-index: 1;
    outline: 2px solid var(--rcord-focus-ring);
    outline-offset: 2px;
  }
  @media (max-width: 767px) {
    .handle::before {
      left: -16px;
      width: 44px;
    }
  }
</style>
