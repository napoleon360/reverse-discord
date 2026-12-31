<script lang="ts">
  import { onDestroy, onMount, untrack } from "svelte";
  import { trapDepth } from "../../lib/a11y";
  import { SKETCH_BACKGROUNDS, SKETCH_FLUSH_MS, SketchInk, chunkStroke, packOps } from "../../lib/games/partyView";
  import { shownKeys } from "../../lib/modKeys";
  import { BOARD_COLORS, BOARD_HEIGHT, BOARD_WIDTH, POINTS_PER_STROKE, clampPoint, nextItemId, paintOp } from "../../lib/whiteboardModel";
  import type { Point, StrokeOp } from "../../lib/whiteboardModel";
  import Icon from "../Icon.svelte";
  import TwoStepButton from "./TwoStepButton.svelte";

  type Props = {
    entries: Record<string, unknown>[];
    round: number;
    author: string;
    canDraw: boolean;
    compact: boolean;
    send: (ops: Record<string, unknown>[]) => boolean;
  };

  type Draft = { stroke: StrokeOp; pending: Point[] };
  type Pending = { op: StrokeOp; at: number };

  const WIDTH_MIN = 2;
  const WIDTH_MAX = 40;
  const SNAPSHOT_WIDTH = 960;
  const SNAPSHOT_HEIGHT = 540;
  const CONFIRM_WAIT_MS = 4_000;

  let { entries, round, author, canDraw, compact, send }: Props = $props();

  const ink = new SketchInk();
  let base = $state<HTMLCanvasElement | undefined>(undefined);
  let layer = $state<HTMLCanvasElement | undefined>(undefined);
  let tool = $state<"pen" | "eraser">("pen");
  let color = $state(BOARD_COLORS[1]);
  let width = $state(6);
  let background = $state("#ffffff");
  let draft: Draft | null = null;
  let local: Pending[] = [];
  let done = $state<string[]>([]);
  let undone = $state<string[]>([]);
  let counter = 0;
  let frame = 0;
  let flusher: ReturnType<typeof setInterval> | null = null;

  function point(event: PointerEvent): Point {
    const box = layer?.getBoundingClientRect();
    if (box === undefined || box.width === 0 || box.height === 0) {
      return [0, 0];
    }
    return clampPoint(((event.clientX - box.left) / box.width) * BOARD_WIDTH, ((event.clientY - box.top) / box.height) * BOARD_HEIGHT);
  }

  function paint(): void {
    frame = 0;
    const back = base?.getContext("2d");
    const front = layer?.getContext("2d");
    if (back === undefined || back === null || front === undefined || front === null) {
      return;
    }
    back.fillStyle = ink.background;
    back.fillRect(0, 0, BOARD_WIDTH, BOARD_HEIGHT);
    front.clearRect(0, 0, BOARD_WIDTH, BOARD_HEIGHT);
    for (const op of ink.visible()) {
      paintOp(front, op, 1);
    }
    const now = performance.now();
    local = local.filter(
      (entry) => ink.pointsOf(entry.op.id) < entry.op.points.length && !ink.hidden.has(entry.op.id) && now - entry.at < CONFIRM_WAIT_MS,
    );
    for (const entry of local) {
      paintOp(front, entry.op, 1);
    }
    if (draft !== null) {
      paintOp(front, draft.stroke, 1);
    }
  }

  function schedule(): void {
    if (frame === 0) {
      frame = requestAnimationFrame(paint);
    }
  }

  function ship(ops: Record<string, unknown>[]): boolean {
    for (const batch of packOps(ops)) {
      if (!send(batch)) {
        return false;
      }
    }
    return true;
  }

  function flush(final: boolean): void {
    if (draft === null) {
      return;
    }
    const { stroke } = draft;
    const points = draft.pending.splice(0, draft.pending.length);
    const chunks = chunkStroke({ kind: "stroke", id: stroke.id, tool: stroke.tool, color: stroke.color, width: stroke.width }, points, final);
    if (chunks.length > 0) {
      ship(chunks);
    }
  }

  function stopFlusher(): void {
    if (flusher !== null) {
      clearInterval(flusher);
      flusher = null;
    }
  }

  function onDown(event: PointerEvent): void {
    if (!canDraw || draft !== null || (event.pointerType === "mouse" && event.button !== 0)) {
      return;
    }
    event.preventDefault();
    layer?.setPointerCapture(event.pointerId);
    counter += 1;
    const at = point(event);
    draft = {
      stroke: { kind: "stroke", id: nextItemId(author, counter), tool, color, width, points: [at], done: false },
      pending: [at],
    };
    stopFlusher();
    flusher = setInterval(() => flush(false), SKETCH_FLUSH_MS);
    schedule();
  }

  function onMove(event: PointerEvent): void {
    if (draft === null) {
      return;
    }
    const samples = typeof event.getCoalescedEvents === "function" ? event.getCoalescedEvents() : [];
    for (const sample of samples.length > 0 ? samples : [event]) {
      if (draft.stroke.points.length >= POINTS_PER_STROKE) {
        break;
      }
      const at = point(sample);
      const last = draft.stroke.points[draft.stroke.points.length - 1];
      if (last !== undefined && last[0] === at[0] && last[1] === at[1]) {
        continue;
      }
      draft.stroke.points.push(at);
      draft.pending.push(at);
    }
    schedule();
  }

  function onUp(event: PointerEvent): void {
    if (draft === null) {
      return;
    }
    if (layer?.hasPointerCapture(event.pointerId)) {
      layer.releasePointerCapture(event.pointerId);
    }
    stopFlusher();
    flush(true);
    const finished: StrokeOp = { ...draft.stroke, done: true };
    local = [...local, { op: finished, at: performance.now() }];
    done = [...done, finished.id];
    undone = [];
    draft = null;
    schedule();
  }

  function cancel(): void {
    stopFlusher();
    if (draft !== null) {
      flush(true);
      draft = null;
    }
  }

  function undo(): void {
    const id = done[done.length - 1];
    if (!canDraw || id === undefined) {
      return;
    }
    if (ship([{ kind: "remove", id }])) {
      done = done.slice(0, -1);
      undone = [...undone, id];
    }
  }

  function redo(): void {
    const id = undone[undone.length - 1];
    if (!canDraw || id === undefined) {
      return;
    }
    if (ship([{ kind: "restore", id }])) {
      undone = undone.slice(0, -1);
      done = [...done, id];
    }
  }

  function wipe(): void {
    if (canDraw && ship([{ kind: "clear" }])) {
      done = [];
      undone = [];
    }
  }

  function paintBackground(swatch: string): void {
    if (canDraw && swatch !== background) {
      ship([{ kind: "background", color: swatch }]);
    }
  }

  function resize(step: number): void {
    width = Math.min(WIDTH_MAX, Math.max(WIDTH_MIN, width + step));
  }

  function typingInField(target: EventTarget | null): boolean {
    const element = target instanceof HTMLElement ? target : null;
    return element !== null && (element.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(element.tagName));
  }

  function onKey(event: KeyboardEvent): void {
    if (!canDraw || trapDepth() > 0 || typingInField(event.target) || event.altKey) {
      return;
    }
    const key = event.key.toLowerCase();
    const command = event.ctrlKey || event.metaKey;
    if (command && key === "z") {
      event.preventDefault();
      if (event.shiftKey) {
        redo();
      } else {
        undo();
      }
    } else if (command && key === "y") {
      event.preventDefault();
      redo();
    } else if (command) {
      return;
    } else if (key === "b" || key === "p") {
      tool = "pen";
    } else if (key === "e") {
      tool = "eraser";
    } else if (key === "[") {
      resize(-2);
    } else if (key === "]") {
      resize(2);
    }
  }

  export function snapshot(): string | null {
    paint();
    if (base === undefined || layer === undefined) {
      return null;
    }
    const canvas = document.createElement("canvas");
    canvas.width = SNAPSHOT_WIDTH;
    canvas.height = SNAPSHOT_HEIGHT;
    const context = canvas.getContext("2d");
    if (context === null) {
      return null;
    }
    context.drawImage(base, 0, 0, SNAPSHOT_WIDTH, SNAPSHOT_HEIGHT);
    context.drawImage(layer, 0, 0, SNAPSHOT_WIDTH, SNAPSHOT_HEIGHT);
    try {
      return canvas.toDataURL("image/png");
    } catch {
      return null;
    }
  }

  $effect(() => {
    const journal = entries;
    const turn = round;
    untrack(() => {
      if (turn !== ink.round) {
        local = [];
        done = [];
        undone = [];
        cancel();
      }
      if (ink.sync(journal, turn)) {
        background = ink.background;
      }
      schedule();
    });
  });

  $effect(() => {
    if (!canDraw) {
      untrack(cancel);
    }
  });

  onMount(() => {
    window.addEventListener("keydown", onKey);
    paint();
    return () => window.removeEventListener("keydown", onKey);
  });

  onDestroy(() => {
    stopFlusher();
    if (frame !== 0) {
      cancelAnimationFrame(frame);
    }
  });
</script>

<div class="sketch" class:compact data-testid="sketch-canvas-root">
  {#if canDraw}
    <div class="toolbar" role="toolbar" aria-label="Outils de dessin" data-testid="sketch-tools">
      <div class="group">
        <button
          type="button"
          class="icon-button tool"
          aria-pressed={tool === "pen"}
          title="Crayon (B)"
          aria-label="Crayon (B)"
          data-testid="sketch-tool-pen"
          onclick={() => (tool = "pen")}
        >
          <Icon name="pencil" size={16} />
        </button>
        <button
          type="button"
          class="icon-button tool"
          aria-pressed={tool === "eraser"}
          title="Gomme (E)"
          aria-label="Gomme (E)"
          data-testid="sketch-tool-eraser"
          onclick={() => (tool = "eraser")}
        >
          <Icon name="trash" size={16} />
        </button>
      </div>
      <div class="group swatches" role="group" aria-label="Couleur du trait">
        {#each BOARD_COLORS as swatch (swatch)}
          <button
            type="button"
            class="swatch"
            class:active={color === swatch}
            style:background-color={swatch}
            aria-pressed={color === swatch}
            aria-label={`Couleur ${swatch}`}
            title={`Couleur ${swatch}`}
            onclick={() => {
              color = swatch;
              tool = "pen";
            }}
          ></button>
        {/each}
      </div>
      <label class="group size">
        <span class="sr-only">Épaisseur du trait</span>
        <input
          type="range"
          class="rcord-range"
          min={WIDTH_MIN}
          max={WIDTH_MAX}
          step="2"
          bind:value={width}
          aria-label="Épaisseur du trait ([ et ])"
          data-testid="sketch-width"
        />
        <span class="value">{width}</span>
      </label>
      <div class="group swatches" role="group" aria-label="Couleur du fond">
        {#each SKETCH_BACKGROUNDS as swatch (swatch)}
          <button
            type="button"
            class="swatch square"
            class:active={background === swatch}
            style:background-color={swatch}
            aria-pressed={background === swatch}
            aria-label={`Fond ${swatch}`}
            title={`Fond ${swatch}`}
            data-testid="sketch-background"
            onclick={() => paintBackground(swatch)}
          ></button>
        {/each}
      </div>
      <div class="group">
        <button
          type="button"
          class="icon-button"
          title={`Annuler (${shownKeys("Ctrl+Z")})`}
          aria-label={`Annuler (${shownKeys("Ctrl+Z")})`}
          disabled={done.length === 0}
          data-testid="sketch-undo"
          onclick={undo}
        >
          <Icon name="arrow-left" size={16} />
        </button>
        <button
          type="button"
          class="icon-button"
          title={`Rétablir (${shownKeys("Ctrl+Maj+Z")})`}
          aria-label={`Rétablir (${shownKeys("Ctrl+Maj+Z")})`}
          disabled={undone.length === 0}
          data-testid="sketch-redo"
          onclick={redo}
        >
          <Icon name="arrow-right" size={16} />
        </button>
        <TwoStepButton label="Tout effacer" confirmLabel="Confirmer l'effacement" testid="sketch-clear" onconfirm={wipe} />
      </div>
    </div>
  {/if}
  <div class="surface">
    <canvas bind:this={base} width={BOARD_WIDTH} height={BOARD_HEIGHT} class="layer" aria-hidden="true"></canvas>
    <canvas
      bind:this={layer}
      width={BOARD_WIDTH}
      height={BOARD_HEIGHT}
      class="layer ink"
      class:drawing={canDraw}
      class:erasing={canDraw && tool === "eraser"}
      aria-label={canDraw ? "Surface de dessin : dessinez au doigt, au stylet ou à la souris" : "Dessin en cours"}
      data-testid="sketch-canvas"
      onpointerdown={onDown}
      onpointermove={onMove}
      onpointerup={onUp}
      onpointercancel={onUp}
    ></canvas>
  </div>
</div>

<style>
  .sketch {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
    min-height: 0;
  }
  .toolbar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  .group {
    display: inline-flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px;
  }
  .swatch {
    width: 22px;
    height: 22px;
    padding: 0;
    border: 2px solid var(--rcord-border-subtle);
    border-radius: 50%;
    cursor: pointer;
  }
  .swatch.square {
    border-radius: var(--rcord-radius-xs);
  }
  .swatch.active {
    border-color: var(--rcord-text-strong);
    box-shadow: 0 0 0 2px var(--rcord-focus-ring);
  }
  .swatch:focus-visible {
    outline: 2px solid var(--rcord-focus-ring);
    outline-offset: 2px;
  }
  .size {
    gap: 6px;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
  }
  .value {
    min-width: 2ch;
    font-variant-numeric: tabular-nums;
  }
  .surface {
    position: relative;
    width: 100%;
    aspect-ratio: 16 / 9;
    overflow: hidden;
    border-radius: var(--rcord-radius-md);
    box-shadow: inset 0 0 0 1px var(--rcord-border-subtle);
  }
  .compact .surface {
    border-radius: var(--rcord-radius-sm);
  }
  .layer {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
  }
  .ink {
    touch-action: none;
    user-select: none;
    -webkit-user-select: none;
  }
  .ink.drawing {
    cursor: crosshair;
  }
  .ink.erasing {
    cursor: cell;
  }
</style>
