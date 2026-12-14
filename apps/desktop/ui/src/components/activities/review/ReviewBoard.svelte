<script lang="ts">
  import "../../../lib/games/chessPalette.css";
  import { chessPrefs } from "../../../lib/games/chessPrefs";
  import { fromFen, inCheck, kingSquare, legalMoves, moveUci } from "../../../lib/games/chessRules";
  import type { Move } from "../../../lib/games/chessRules";
  import {
    FILES,
    arrowPath,
    boardPoint,
    lightSquare,
    pieceKindName,
    pieceLabel,
    squareName,
    stepSquare,
  } from "../../../lib/games/chessView";
  import type { PieceKind } from "../../../lib/games/chessView";
  import type { MoveClass } from "../../../lib/games/chessReviewView";
  import ChessPiece from "../ChessPiece.svelte";
  import ClassBadge from "./ClassBadge.svelte";

  export type BoardArrow = { from: number; to: number; tone: "best" | "played" | "threat" | "wrong" };

  type Props = {
    fen: string;
    flipped: boolean;
    last: { from: number; to: number } | null;
    badge: { square: number; cls: MoveClass } | null;
    arrows: BoardArrow[];
    spotlight: number | null;
    interactive: boolean;
    label: string;
    onmove?: (uci: string) => void;
  };

  let { fen, flipped, last, badge, arrows, spotlight, interactive, label, onmove }: Props = $props();

  const uid = $props.id();

  let selected = $state<number | null>(null);
  let focusSquare = $state(12);
  let keyboard = $state(false);
  let pending = $state<{ from: number; to: number; choices: Move[] } | null>(null);
  let pressed: number | null = null;
  let grid = $state<HTMLDivElement | null>(null);
  let lastPointer = 0;

  const position = $derived(fromFen(fen));
  const squares = $derived(position?.squares ?? new Array(64).fill(null));
  const moves = $derived(interactive && position !== null ? legalMoves(position) : []);
  const targets = $derived(selected === null ? [] : moves.filter((move) => move.from === selected).map((move) => move.to));
  const ranksShown = $derived(flipped ? [0, 1, 2, 3, 4, 5, 6, 7] : [7, 6, 5, 4, 3, 2, 1, 0]);
  const filesShown = $derived(flipped ? [7, 6, 5, 4, 3, 2, 1, 0] : [0, 1, 2, 3, 4, 5, 6, 7]);
  const checkSquare = $derived(position !== null && inCheck(position) ? kingSquare(position.squares, position.turn) : null);
  const badgePoint = $derived(badge === null ? null : boardPoint(badge.square, flipped));

  $effect(() => {
    void fen;
    selected = null;
    pending = null;
  });

  function cellId(square: number): string {
    return `review-${uid}-${square}`;
  }

  function cellLabel(square: number): string {
    const piece = squares[square] ?? null;
    const parts = [squareName(square), piece === null ? "vide" : pieceLabel(piece)];
    if (selected === square) {
      parts.push("choisie");
    }
    if (targets.includes(square)) {
      parts.push("coup possible");
    }
    if (spotlight === square) {
      parts.push("indice");
    }
    return parts.join(", ");
  }

  function choose(square: number): void {
    if (!interactive || position === null) {
      return;
    }
    if (selected !== null && targets.includes(square)) {
      const from = selected;
      const choices = moves.filter((move) => move.from === from && move.to === square);
      selected = null;
      if (choices.length > 1) {
        pending = { from, to: square, choices };
        return;
      }
      const move = choices[0];
      if (move !== undefined) {
        onmove?.(moveUci(move));
      }
      return;
    }
    const piece = squares[square] ?? null;
    selected = piece !== null && piece.side === position.turn && selected !== square ? square : null;
  }

  function promote(kind: PieceKind): void {
    const move = pending?.choices.find((choice) => choice.promotion === kind);
    pending = null;
    if (move !== undefined) {
      onmove?.(moveUci(move));
    }
  }

  function squareAt(event: PointerEvent): number | null {
    if (grid === null) {
      return null;
    }
    const box = grid.getBoundingClientRect();
    const column = Math.floor(((event.clientX - box.left) / box.width) * 8);
    const row = Math.floor(((event.clientY - box.top) / box.height) * 8);
    if (column < 0 || column > 7 || row < 0 || row > 7) {
      return null;
    }
    const file = filesShown[column] ?? 0;
    const rank = ranksShown[row] ?? 0;
    return rank * 8 + file;
  }

  function onPointerDown(event: PointerEvent): void {
    lastPointer = performance.now();
    keyboard = false;
    if (!interactive || event.button !== 0) {
      return;
    }
    const square = squareAt(event);
    pressed = square;
    if (square !== null) {
      focusSquare = square;
      choose(square);
    }
  }

  function onPointerUp(event: PointerEvent): void {
    const square = squareAt(event);
    const from = pressed;
    pressed = null;
    if (!interactive || square === null || from === null || square === from || selected !== from) {
      return;
    }
    choose(square);
  }

  function onBoardKey(event: KeyboardEvent): void {
    if (!interactive || !keyboard) {
      return;
    }
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      event.stopPropagation();
      choose(focusSquare);
    } else if (event.key === "Escape" && (selected !== null || pending !== null)) {
      event.preventDefault();
      event.stopPropagation();
      selected = null;
      pending = null;
    } else if (["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight", "Home", "End"].includes(event.key)) {
      event.preventDefault();
      event.stopPropagation();
      focusSquare = stepSquare(focusSquare, event.key, flipped);
    }
  }
</script>

<div class="frame">
  <div
    class="board"
    class:keyboard
    class:interactive
    role="grid"
    tabindex={interactive ? 0 : -1}
    aria-label={interactive ? `${label}. Flèches pour choisir une case, Entrée pour jouer, Échap pour annuler.` : label}
    aria-activedescendant={interactive && keyboard ? cellId(focusSquare) : undefined}
    bind:this={grid}
    data-testid="review-board"
    data-fen={fen}
    data-interactive={interactive}
    onpointerdown={onPointerDown}
    onpointerup={onPointerUp}
    oncontextmenu={(event) => event.preventDefault()}
    onkeydown={onBoardKey}
    onfocus={() => {
      keyboard = performance.now() - lastPointer > 400;
    }}
    onblur={() => {
      keyboard = false;
    }}
  >
    {#each ranksShown as rank (rank)}
      <div class="rank" role="row">
        {#each filesShown as file (file)}
          {@const square = rank * 8 + file}
          {@const piece = squares[square] ?? null}
          <div
            class="square"
            class:light={lightSquare(square)}
            class:last={last !== null && (last.from === square || last.to === square)}
            class:selected={selected === square}
            class:spot={spotlight === square}
            class:check={checkSquare === square}
            class:focused={interactive && keyboard && focusSquare === square}
            role="gridcell"
            id={cellId(square)}
            aria-label={cellLabel(square)}
            aria-selected={selected === square}
            data-square={squareName(square)}
            data-piece={piece === null ? "" : `${piece.side[0]}${piece.kind}`}
          >
            {#if piece !== null}
              <span class="piece-slot" aria-hidden="true"><ChessPiece kind={piece.kind} side={piece.side} /></span>
            {/if}
            {#if interactive && targets.includes(square)}
              <span class="hint" class:capture={piece !== null} aria-hidden="true"></span>
            {/if}
          </div>
        {/each}
      </div>
    {/each}
  </div>

  {#if $chessPrefs.coordinates}
    <div class="coords" aria-hidden="true">
      {#each ranksShown as rank, row (rank)}
        <span class="coord rank-label" class:on-light={lightSquare(rank * 8 + (filesShown[0] ?? 0))} style:top={`${row * 12.5 + 0.4}%`}>{rank + 1}</span>
      {/each}
      {#each filesShown as file, column (file)}
        <span class="coord file-label" class:on-light={lightSquare((ranksShown[7] ?? 0) * 8 + file)} style:left={`${(column + 1) * 12.5 - 0.5}%`}>{FILES[file]}</span>
      {/each}
    </div>
  {/if}

  <svg class="arrows" viewBox="0 0 8 8" aria-hidden="true" data-testid="review-arrows" data-count={arrows.length}>
    <defs>
      {#each ["best", "played", "threat", "wrong"] as tone (tone)}
        <marker id={`review-head-${uid}-${tone}`} class={`head ${tone}`} viewBox="0 0 4 4" refX="2" refY="2" markerWidth="2.4" markerHeight="2.4" orient="auto">
          <path d="M0 0L4 2L0 4z" />
        </marker>
      {/each}
    </defs>
    {#each arrows as arrow (`${arrow.tone}-${arrow.from}-${arrow.to}`)}
      {@const segments = arrowPath({ from: arrow.from, to: arrow.to, color: "green" }, flipped)}
      {#each segments as segment, index (index)}
        {@const final = index === segments.length - 1}
        {@const length = Math.hypot(segment.x2 - segment.x1, segment.y2 - segment.y1) || 1}
        {@const trim = final ? 0.3 : 0}
        <line
          class={`shaft ${arrow.tone}`}
          data-arrow={arrow.tone}
          x1={segment.x1}
          y1={segment.y1}
          x2={segment.x2 - ((segment.x2 - segment.x1) / length) * trim}
          y2={segment.y2 - ((segment.y2 - segment.y1) / length) * trim}
          marker-end={final ? `url(#review-head-${uid}-${arrow.tone})` : undefined}
        />
      {/each}
    {/each}
  </svg>

  {#if badge !== null && badgePoint !== null}
    <span
      class="badge-slot"
      style:left={`${((badgePoint.x + 0.5) / 8) * 100}%`}
      style:top={`${((badgePoint.y - 0.5) / 8) * 100}%`}
      data-testid="review-board-badge"
      data-class={badge.cls}
      data-square={squareName(badge.square)}
    >
      <ClassBadge cls={badge.cls} size="board" />
    </span>
  {/if}

  {#if pending !== null}
    <div class="promotion" role="group" aria-label="Choisir la pièce de promotion" data-testid="review-promotion">
      {#each ["q", "r", "b", "n"] as const as kind (kind)}
        {@const side = squares[pending.from]?.side ?? "white"}
        <button type="button" class="promote" aria-label={`Promouvoir en ${pieceKindName(kind)}`} onclick={() => promote(kind)}>
          <ChessPiece {kind} {side} />
        </button>
      {/each}
      <button type="button" class="button-quiet ui-compact" onclick={() => (pending = null)}>Annuler</button>
    </div>
  {/if}
</div>

<style>
  .frame {
    position: relative;
    width: 100%;
    aspect-ratio: 1;
    container-type: inline-size;
  }
  .board {
    display: grid;
    grid-template-columns: repeat(8, minmax(0, 1fr));
    grid-template-rows: repeat(8, minmax(0, 1fr));
    width: 100%;
    height: 100%;
    overflow: hidden;
    border-radius: var(--rcord-radius-sm);
    touch-action: manipulation;
    user-select: none;
  }
  .board.interactive {
    cursor: pointer;
  }
  .board:focus-visible {
    outline: 3px solid var(--rcord-focus-ring);
    outline-offset: 2px;
  }
  .rank {
    display: contents;
  }
  .square {
    position: relative;
    background-color: var(--rcord-board-dark);
  }
  .square.light {
    background-color: var(--rcord-board-light);
  }
  .square.last::before,
  .square.selected::before,
  .square.spot::before {
    position: absolute;
    inset: 0;
    content: "";
  }
  .square.last::before {
    background-color: var(--rcord-board-last);
  }
  .square.selected::before {
    background-color: var(--rcord-board-selected);
  }
  .square.spot::before {
    background-color: var(--rcord-review-hint);
  }
  .square.check {
    background-image: radial-gradient(circle, var(--rcord-board-check) 0%, transparent 72%);
  }
  .square.focused {
    box-shadow: inset 0 0 0 3px var(--rcord-board-focus);
  }
  .piece-slot {
    position: absolute;
    inset: 4%;
    z-index: 1;
  }
  .hint {
    position: absolute;
    top: 50%;
    left: 50%;
    z-index: 2;
    width: 30%;
    height: 30%;
    border-radius: 50%;
    background-color: var(--rcord-board-hint);
    pointer-events: none;
    transform: translate(-50%, -50%);
  }
  .hint.capture {
    width: 92%;
    height: 92%;
    border: 0.8cqw solid var(--rcord-board-hint);
    background-color: transparent;
  }
  .coords {
    position: absolute;
    inset: 0;
    z-index: 1;
    pointer-events: none;
  }
  .coord {
    position: absolute;
    color: var(--rcord-board-light);
    font-size: max(9px, 1.6cqw);
    font-weight: 700;
    line-height: 1;
  }
  .coord.on-light {
    color: var(--rcord-board-dark);
  }
  .rank-label {
    left: 0.5%;
  }
  .file-label {
    bottom: 0.4%;
    transform: translateX(-100%);
  }
  .arrows {
    position: absolute;
    inset: 0;
    z-index: 3;
    width: 100%;
    height: 100%;
    pointer-events: none;
  }
  .shaft {
    stroke-width: 0.17;
    stroke-linecap: round;
  }
  .shaft.best,
  .head.best {
    stroke: var(--rcord-review-best);
    fill: var(--rcord-review-best);
  }
  .shaft.played,
  .head.played {
    stroke: var(--rcord-review-played);
    fill: var(--rcord-review-played);
  }
  .shaft.threat,
  .head.threat,
  .shaft.wrong,
  .head.wrong {
    stroke: var(--rcord-review-threat);
    fill: var(--rcord-review-threat);
  }
  .shaft.wrong {
    stroke-dasharray: 0.25 0.18;
  }
  .head path {
    stroke: none;
  }
  .badge-slot {
    position: absolute;
    z-index: 4;
    width: 5.6%;
    height: 5.6%;
    transform: translate(-60%, -40%);
    pointer-events: none;
  }
  .promotion {
    position: absolute;
    inset: auto 8px 8px;
    z-index: 5;
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    align-items: center;
    justify-content: center;
    padding: 8px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-surface-raised);
  }
  .promote {
    width: 44px;
    height: 44px;
    padding: 4px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-sm);
    background-color: var(--rcord-surface-inset);
    cursor: pointer;
  }
  .promote:focus-visible {
    outline: 2px solid var(--rcord-focus-ring);
    outline-offset: 2px;
  }
</style>
