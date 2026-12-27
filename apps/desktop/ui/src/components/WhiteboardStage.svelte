<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import {
    BOARD_COLORS,
    BOARD_HEIGHT,
    BOARD_WIDTH,
    LINE_WIDTH_MAX,
    TEXT_MAX_CHARS,
    clampPoint,
    nextItemId,
    paintItems,
    paintOp,
  } from "../lib/whiteboardModel";
  import type { BoardItem, DrawPhase, DrawnOp, Point, RemoteCursor, ShapeKind, Tool } from "../lib/whiteboardModel";
  import type { IconName } from "../lib/icons";
  import Icon from "./Icon.svelte";

  type Mode = Tool | ShapeKind | "text";

  type Props = {
    items: BoardItem[];
    version: number;
    author: string;
    canDraw?: boolean;
    background?: HTMLImageElement | null;
    backdrop?: string;
    cursors?: Record<string, RemoteCursor>;
    ondraw: (op: DrawnOp, phase: DrawPhase, delta: Point[]) => void;
    oncursor?: (point: Point) => void;
  };

  let {
    items,
    version,
    author,
    canDraw = true,
    background = null,
    backdrop = "#1e1f22",
    cursors = {},
    ondraw,
    oncursor,
  }: Props = $props();

  const MODES: ReadonlyArray<{ mode: Mode; icon: IconName; label: string }> = [
    { mode: "pen", icon: "pencil", label: "Pinceau" },
    { mode: "highlighter", icon: "sparkle", label: "Surligneur" },
    { mode: "eraser", icon: "trash", label: "Gomme" },
    { mode: "arrow", icon: "arrow-right", label: "Flèche" },
    { mode: "line", icon: "link", label: "Ligne" },
    { mode: "rect", icon: "grid", label: "Rectangle" },
    { mode: "ellipse", icon: "dot", label: "Ellipse" },
    { mode: "text", icon: "tag", label: "Texte" },
  ];

  let base = $state<HTMLCanvasElement | undefined>(undefined);
  let ink = $state<HTMLCanvasElement | undefined>(undefined);
  let mode = $state<Mode>("pen");
  let color = $state(BOARD_COLORS[2]);
  let width = $state(4);
  let textSize = $state(28);
  let draft = $state<DrawnOp | null>(null);
  let typing = $state<{ at: Point; left: number; top: number } | null>(null);
  let typed = $state("");
  let counter = 0;
  let frame = 0;
  let lastCursor = 0;

  function point(event: PointerEvent): Point {
    const box = ink?.getBoundingClientRect();
    if (box === undefined || box.width === 0 || box.height === 0) {
      return [0, 0];
    }
    return clampPoint(((event.clientX - box.left) / box.width) * BOARD_WIDTH, ((event.clientY - box.top) / box.height) * BOARD_HEIGHT);
  }

  function paintBase(): void {
    const context = base?.getContext("2d");
    if (context === undefined || context === null) {
      return;
    }
    context.fillStyle = backdrop;
    context.fillRect(0, 0, BOARD_WIDTH, BOARD_HEIGHT);
    if (background !== null && background.naturalWidth > 0) {
      const scale = Math.min(BOARD_WIDTH / background.naturalWidth, BOARD_HEIGHT / background.naturalHeight);
      const drawnWidth = background.naturalWidth * scale;
      const drawnHeight = background.naturalHeight * scale;
      context.drawImage(background, (BOARD_WIDTH - drawnWidth) / 2, (BOARD_HEIGHT - drawnHeight) / 2, drawnWidth, drawnHeight);
    }
  }

  function paintInk(): void {
    frame = 0;
    const context = ink?.getContext("2d");
    if (context === undefined || context === null) {
      return;
    }
    context.clearRect(0, 0, BOARD_WIDTH, BOARD_HEIGHT);
    paintItems(context, items, 1);
    if (draft !== null) {
      paintOp(context, draft, 1);
    }
  }

  function schedule(): void {
    if (frame === 0) {
      frame = requestAnimationFrame(paintInk);
    }
  }

  function freshId(): string {
    counter += 1;
    return nextItemId(author, counter);
  }

  function onDown(event: PointerEvent): void {
    if (!canDraw || event.button !== 0) {
      return;
    }
    const at = point(event);
    if (mode === "text") {
      const box = ink?.getBoundingClientRect();
      typing = {
        at,
        left: box === undefined ? 0 : event.clientX - box.left,
        top: box === undefined ? 0 : event.clientY - box.top,
      };
      typed = "";
      return;
    }
    ink?.setPointerCapture(event.pointerId);
    if (mode === "pen" || mode === "highlighter" || mode === "eraser") {
      draft = { kind: "stroke", id: freshId(), tool: mode, color, width, points: [at], done: false };
      ondraw(draft, "start", [at]);
    } else {
      draft = { kind: "shape", id: freshId(), shape: mode, color, width, from: at, to: at };
      ondraw(draft, "start", []);
    }
    schedule();
  }

  function onMove(event: PointerEvent): void {
    const at = point(event);
    const now = performance.now();
    if (oncursor !== undefined && now - lastCursor >= 100) {
      lastCursor = now;
      oncursor(at);
    }
    if (draft === null) {
      return;
    }
    if (draft.kind === "stroke") {
      const last = draft.points[draft.points.length - 1];
      if (last !== undefined && last[0] === at[0] && last[1] === at[1]) {
        return;
      }
      draft = { ...draft, points: [...draft.points, at] };
      ondraw(draft, "update", [at]);
    } else if (draft.kind === "shape") {
      draft = { ...draft, to: at };
      ondraw(draft, "update", []);
    }
    schedule();
  }

  function onUp(event: PointerEvent): void {
    if (draft === null) {
      return;
    }
    if (ink?.hasPointerCapture(event.pointerId)) {
      ink.releasePointerCapture(event.pointerId);
    }
    const finished: DrawnOp = draft.kind === "stroke" ? { ...draft, done: true } : draft;
    draft = null;
    ondraw(finished, "end", []);
    schedule();
  }

  function commitText(): void {
    const text = typed.trim();
    const spot = typing;
    typing = null;
    typed = "";
    if (spot === null || text === "") {
      return;
    }
    const op: DrawnOp = {
      kind: "text",
      id: freshId(),
      color,
      size: textSize,
      at: spot.at,
      text: Array.from(text).slice(0, TEXT_MAX_CHARS).join(""),
    };
    ondraw(op, "end", []);
    schedule();
  }

  function onTypingKey(event: KeyboardEvent): void {
    if (event.key === "Enter") {
      event.preventDefault();
      commitText();
    } else if (event.key === "Escape") {
      event.preventDefault();
      typing = null;
    }
  }

  export async function exportPng(): Promise<Blob> {
    paintBase();
    paintInk();
    const canvas = document.createElement("canvas");
    canvas.width = BOARD_WIDTH;
    canvas.height = BOARD_HEIGHT;
    const context = canvas.getContext("2d");
    if (context === null || base === undefined || ink === undefined) {
      throw new Error("Canvas indisponible");
    }
    context.drawImage(base, 0, 0);
    context.drawImage(ink, 0, 0);
    return new Promise((resolve, reject) => {
      canvas.toBlob((blob) => (blob === null ? reject(new Error("Export PNG impossible")) : resolve(blob)), "image/png");
    });
  }

  $effect(() => {
    void version;
    void items;
    schedule();
  });

  $effect(() => {
    void background;
    void backdrop;
    paintBase();
  });

  onMount(() => {
    paintBase();
    paintInk();
  });

  onDestroy(() => {
    if (frame !== 0) {
      cancelAnimationFrame(frame);
    }
  });
</script>

<div class="stage" data-testid="whiteboard-stage">
  <div class="toolbar" role="toolbar" aria-label="Outils de dessin">
    {#each MODES as entry (entry.mode)}
      <button
        type="button"
        class="icon-button tool"
        class:active={mode === entry.mode}
        aria-pressed={mode === entry.mode}
        title={entry.label}
        aria-label={entry.label}
        data-testid={`wb-tool-${entry.mode}`}
        disabled={!canDraw}
        onclick={() => (mode = entry.mode)}
      >
        <Icon name={entry.icon} size={16} />
      </button>
    {/each}
    <span class="divider" aria-hidden="true"></span>
    {#each BOARD_COLORS as swatch (swatch)}
      <button
        type="button"
        class="swatch"
        class:active={color === swatch}
        style:background={swatch}
        aria-pressed={color === swatch}
        title={`Couleur ${swatch}`}
        aria-label={`Couleur ${swatch}`}
        disabled={!canDraw}
        onclick={() => (color = swatch)}
      ></button>
    {/each}
    <input type="color" bind:value={color} aria-label="Couleur personnalisée" disabled={!canDraw} data-testid="wb-color" />
    <label class="size">
      <span class="sr-only">Épaisseur</span>
      <input type="range" class="rcord-range" min="1" max={LINE_WIDTH_MAX} bind:value={width} aria-label="Épaisseur du trait" disabled={!canDraw} />
      <span>{width}</span>
    </label>
    {#if mode === "text"}
      <label class="size">
        <span class="sr-only">Taille du texte</span>
        <input type="range" class="rcord-range" min="12" max="96" bind:value={textSize} aria-label="Taille du texte" />
        <span>{textSize}</span>
      </label>
    {/if}
  </div>
  <div class="surface">
    <canvas bind:this={base} width={BOARD_WIDTH} height={BOARD_HEIGHT} class="layer" aria-hidden="true"></canvas>
    <canvas
      bind:this={ink}
      width={BOARD_WIDTH}
      height={BOARD_HEIGHT}
      class="layer ink"
      class:locked={!canDraw}
      aria-label="Surface de dessin"
      data-testid="whiteboard-canvas"
      onpointerdown={onDown}
      onpointermove={onMove}
      onpointerup={onUp}
      onpointercancel={onUp}
    ></canvas>
    {#each Object.entries(cursors) as [id, cursor] (id)}
      <span
        class="cursor"
        style:left={`${(cursor.x / BOARD_WIDTH) * 100}%`}
        style:top={`${(cursor.y / BOARD_HEIGHT) * 100}%`}
        style:--cursor={cursor.color}
        data-testid="wb-cursor"
      >
        <span class="pointer" aria-hidden="true"></span>
        <span class="name">{cursor.name}</span>
      </span>
    {/each}
    {#if typing !== null}
      <input
        class="typing"
        data-rcord-protected="compose"
        style:left={`${typing.left}px`}
        style:top={`${typing.top}px`}
        style:color={color}
        bind:value={typed}
        maxlength={TEXT_MAX_CHARS}
        placeholder="Texte puis Entrée"
        aria-label="Texte à placer sur le tableau"
        data-testid="wb-text-input"
        onkeydown={onTypingKey}
        onblur={commitText}
      />
    {/if}
  </div>
</div>

<style>
  .stage {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-height: 0;
  }
  .toolbar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px;
  }
  .tool.active {
    color: var(--brand, #5865f2);
    background: color-mix(in srgb, var(--brand, #5865f2) 18%, transparent);
  }
  .divider {
    width: 1px;
    height: 20px;
    margin: 0 4px;
    background: var(--border-subtle, rgba(255, 255, 255, 0.12));
  }
  .swatch {
    width: 20px;
    height: 20px;
    padding: 0;
    border: 2px solid transparent;
    border-radius: 50%;
    cursor: pointer;
  }
  .swatch.active {
    border-color: var(--text-strong, #fff);
  }
  .size {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 0.8rem;
  }
  .surface {
    position: relative;
    width: 100%;
    aspect-ratio: 16 / 9;
    overflow: hidden;
    border-radius: var(--radius-md, 10px);
    box-shadow: inset 0 0 0 1px var(--border-subtle, rgba(255, 255, 255, 0.08));
  }
  .layer {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
  }
  .ink {
    cursor: crosshair;
    touch-action: none;
  }
  .ink.locked {
    cursor: default;
  }
  .cursor {
    position: absolute;
    pointer-events: none;
    transform: translate(-2px, -2px);
  }
  .pointer {
    display: block;
    width: 10px;
    height: 10px;
    border-radius: 50%;
    background: var(--cursor);
    box-shadow: 0 0 0 2px rgba(0, 0, 0, 0.4);
  }
  .name {
    display: inline-block;
    margin-top: 2px;
    padding: 1px 6px;
    border-radius: 6px;
    color: #0b0b0f;
    background: var(--cursor);
    font-size: 0.7rem;
    font-weight: 700;
    white-space: nowrap;
  }
  .typing {
    position: absolute;
    min-width: 160px;
    padding: 2px 6px;
    border: 1px dashed currentColor;
    background: rgba(0, 0, 0, 0.35);
    font-weight: 600;
  }
</style>
