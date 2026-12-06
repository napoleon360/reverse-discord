<script lang="ts">
  import { tick, untrack } from "svelte";
  import { COLUMNS, ROWS, describeColumn, isWinning, landingRow, nextColumn, parseConnect4, parseDisc } from "../../lib/games/connect4View";
  import { playGameSound } from "../../lib/games/gameSounds";
  import { countdown } from "../../lib/games/gameSync";
  import type { GameRecord, GameView } from "../../lib/games/gameSync";
  import TwoStepButton from "./TwoStepButton.svelte";

  type Props = {
    view: GameView;
    record: GameRecord;
    names: [string, string];
    compact: boolean;
    now: number;
    interactive: boolean;
    send: (payload: Record<string, unknown>) => boolean;
    announce: (text: string) => void;
  };

  const COLORS: [string, string] = ["rouges", "jaunes"];
  const COLOR_NAMES: [string, string] = ["Rouge", "Jaune"];
  const LOW_MS = 5_000;

  let { view, record, names, compact, now, interactive, send, announce }: Props = $props();

  let hover = $state<number | null>(null);
  let cursor = $state(3);
  let fresh = $state<string | null>(null);
  let columnButtons = $state<HTMLButtonElement[]>([]);
  let seen: { round: number; moves: number } | null = null;
  let warned = "";

  const board = $derived(parseConnect4(view.board));
  const you = $derived(view.you);
  const playing = $derived(view.phase === "playing" && board !== null && !board.over);
  const mine = $derived(playing && you !== null && board?.turn === you && interactive);
  const timerLeft = $derived(board === null ? null : countdown(board.timerMs, record, now, playing));
  const rowsTopDown = Array.from({ length: ROWS }, (_, index) => ROWS - 1 - index);
  const columns = Array.from({ length: COLUMNS }, (_, index) => index);

  function drop(column: number): void {
    if (board === null || !mine || board.full[column]) {
      if (board !== null && board.full[column] && mine) {
        playGameSound("illegal");
        announce(`La colonne ${column + 1} est pleine.`);
      }
      return;
    }
    send({ type: "drop", column });
  }

  async function focusColumn(column: number): Promise<void> {
    cursor = column;
    hover = column;
    await tick();
    columnButtons[column]?.focus();
  }

  function onKey(event: KeyboardEvent, column: number): void {
    if (board === null) {
      return;
    }
    if (event.key === "ArrowRight" || event.key === "ArrowLeft") {
      event.preventDefault();
      void focusColumn(nextColumn(board, column, event.key === "ArrowRight" ? 1 : -1));
    } else if (event.key === "Home" || event.key === "End") {
      event.preventDefault();
      void focusColumn(event.key === "Home" ? 0 : COLUMNS - 1);
    } else if (/^[1-7]$/.test(event.key)) {
      event.preventDefault();
      const target = Number(event.key) - 1;
      void focusColumn(target);
      drop(target);
    }
  }

  $effect(() => {
    const current = board;
    const round = view.round;
    const journal = record.journal;
    if (current === null) {
      return;
    }
    untrack(() => {
      const previous = seen;
      seen = { round, moves: journal.length };
      if (previous === null || previous.round !== round || journal.length <= previous.moves) {
        return;
      }
      const disc = parseDisc(journal[journal.length - 1]);
      if (disc === null) {
        return;
      }
      fresh = `${round}:${disc.column}:${disc.row}`;
      playGameSound("drop");
      const who = names[disc.seat] ?? "Un joueur";
      const winning = current.winning.length > 0 ? ", quatre alignés" : "";
      announce(`${who} (${COLOR_NAMES[disc.seat] ?? ""}) : colonne ${disc.column + 1}${disc.auto ? ", coup joué d'office" : ""}${winning}.`);
    });
  });

  $effect(() => {
    const left = timerLeft;
    if (left === null || !mine || left > LOW_MS || left === 0) {
      return;
    }
    const key = `${view.round}:${board?.moves ?? 0}`;
    if (warned !== key) {
      warned = key;
      untrack(() => playGameSound("low"));
    }
  });
</script>

{#if board !== null}
  <div class="connect4" class:compact data-testid="connect4" data-turn={board.turn} data-moves={board.moves} data-over={board.over}>
    {#if !compact}
      <div class="status">
        <p class="line" data-testid="connect4-status">
          {#if !playing}
            Coup {board.moves} sur 42
          {:else if mine}
            <strong>À vous de jouer</strong> : cliquez sur une colonne ou utilisez les touches 1 à 7.
          {:else if you === null}
            Au tour de {names[board.turn]} ({COLOR_NAMES[board.turn]})
          {:else}
            Au tour de {names[board.turn]}…
          {/if}
        </p>
        <span class="moves" data-testid="connect4-moves">Coup {board.moves + (playing ? 1 : 0)}</span>
        {#if playing && you !== null}
          <TwoStepButton
            label="Abandonner"
            confirmLabel="Confirmer l'abandon"
            testid="game-resign"
            disabled={!interactive}
            onconfirm={() => send({ type: "resign" })}
          />
        {/if}
      </div>
      {#if playing && timerLeft !== null && board.turnMs !== null}
        <div class="timer" class:low={timerLeft <= LOW_MS} data-testid="connect4-timer">
          <span class="bar" aria-hidden="true"><span class="fill" style:width={`${(timerLeft / board.turnMs) * 100}%`}></span></span>
          <span class="seconds">{Math.ceil(timerLeft / 1000)} s</span>
        </div>
      {/if}
      {#if playing && (board.strikes[0] > 0 || board.strikes[1] > 0)}
        <p class="ui-alert warning strike" role="status" data-testid="connect4-strike">
          {names[board.strikes[0] > 0 ? 0 : 1]} a dépassé son temps : un jeton a été joué d'office. Au prochain dépassement, la manche est perdue.
        </p>
      {/if}
    {/if}

    <div class="stagewrap">
      <div class="board">
        <div class="ghosts" aria-hidden="true">
          {#each columns as column (column)}
            <span class="ghost-slot">
              {#if mine && hover === column}
                {#if board.full[column]}
                  <span class="full-tag">Pleine</span>
                {:else}
                  <span class={`disc ghost seat${you}`} data-testid="connect4-ghost" data-column={column}></span>
                {/if}
              {/if}
            </span>
          {/each}
        </div>
        <div class="frame">
          <div class="grid" aria-hidden="true">
            {#each rowsTopDown as row (row)}
              {#each columns as column (column)}
                {@const seat = board.grid[column]?.[row] ?? null}
                {@const preview = mine && hover === column && landingRow(board, column) === row}
                <span class="cell" class:preview data-testid="connect4-cell" data-column={column} data-row={row} data-seat={seat ?? ""}>
                  {#if seat !== null}
                    <span
                      class={`disc seat${seat}`}
                      class:fall={fresh === `${view.round}:${column}:${row}`}
                      class:win={isWinning(board, column, row)}
                      class:dim={board.over && board.winning.length > 0 && !isWinning(board, column, row)}
                      class:last={board.last?.column === column && board.last?.row === row}
                      style:--fall={ROWS - row}
                      data-testid={isWinning(board, column, row) ? "connect4-winning" : undefined}
                    ></span>
                  {/if}
                </span>
              {/each}
            {/each}
          </div>
          {#if you !== null}
            <div class="columns" role="group" aria-label="Colonnes : choisissez où lâcher votre jeton">
              {#each columns as column (column)}
                <button
                  type="button"
                  class="column"
                  class:full={board.full[column]}
                  tabindex={cursor === column ? 0 : -1}
                  aria-disabled={!mine || board.full[column]}
                  aria-label={describeColumn(board, column, COLORS)}
                  data-testid="connect4-column"
                  data-column={column}
                  bind:this={columnButtons[column]}
                  onpointerenter={() => (hover = column)}
                  onpointerleave={() => (hover = hover === column ? null : hover)}
                  onfocus={() => {
                    cursor = column;
                    hover = column;
                  }}
                  onblur={() => (hover = null)}
                  onkeydown={(event) => onKey(event, column)}
                  onclick={() => drop(column)}
                ></button>
              {/each}
            </div>
          {:else}
            <ul class="sr-only" aria-label="Grille de Puissance 4">
              {#each columns as column (column)}
                <li>{describeColumn(board, column, COLORS)}</li>
              {/each}
            </ul>
          {/if}
        </div>
      </div>
    </div>
  </div>
{:else}
  <p class="ui-hint" role="status">Grille en cours de préparation…</p>
{/if}

<style>
  .connect4 {
    --rcord-game-frame: #1f4fbf;
    --rcord-game-frame-edge: #163a8c;
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
    min-height: 0;
    padding: 8px 12px 12px;
  }
  .connect4.compact {
    gap: 0;
    padding: 4px;
  }
  .status {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 12px;
    min-width: 0;
  }
  .line {
    flex: 1 1 240px;
    min-width: 0;
    margin: 0;
    color: var(--rcord-text-normal);
    font-size: var(--rcord-font-size-sm);
  }
  .line strong {
    color: var(--rcord-text-strong);
  }
  .moves {
    flex: none;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-sm);
    font-variant-numeric: tabular-nums;
  }
  .timer {
    display: flex;
    flex: none;
    align-items: center;
    gap: 8px;
  }
  .bar {
    flex: 1;
    height: 6px;
    overflow: hidden;
    border-radius: var(--rcord-radius-pill);
    background-color: var(--rcord-surface-inset);
  }
  .fill {
    display: block;
    height: 100%;
    border-radius: inherit;
    background-color: var(--rcord-text-accent);
  }
  .timer.low .fill {
    background-color: var(--rcord-danger);
  }
  .seconds {
    flex: none;
    min-width: 40px;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-sm);
    font-weight: var(--rcord-font-weight-semibold);
    font-variant-numeric: tabular-nums;
    text-align: right;
  }
  .timer.low .seconds {
    color: var(--rcord-text-danger);
  }
  .strike {
    flex: none;
  }
  .stagewrap {
    display: flex;
    flex: 1;
    align-items: center;
    justify-content: center;
    min-width: 0;
    min-height: 160px;
    container-type: size;
  }
  .compact .stagewrap {
    min-height: 0;
  }
  .board {
    display: grid;
    grid-template-rows: 1fr 6fr;
    width: min(100cqw, 100cqh, 620px);
    aspect-ratio: 1;
  }
  .ghosts {
    display: grid;
    grid-template-columns: repeat(7, 1fr);
    padding: 0 2.5%;
  }
  .ghost-slot {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .full-tag {
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
    font-weight: var(--rcord-font-weight-semibold);
  }
  .frame {
    position: relative;
    padding: 2.5%;
    border: 2px solid var(--rcord-game-frame-edge);
    border-radius: var(--rcord-radius-lg);
    background-color: var(--rcord-game-frame);
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(7, 1fr);
    grid-template-rows: repeat(6, 1fr);
    width: 100%;
    height: 100%;
  }
  .cell {
    position: relative;
    margin: 9%;
    border-radius: 50%;
    background-color: var(--rcord-surface-inset);
    box-shadow: inset 0 2px 3px var(--rcord-game-frame-edge);
  }
  .cell.preview {
    outline: 2px dashed var(--rcord-text-on-accent);
    outline-offset: -4px;
  }
  .disc {
    position: absolute;
    inset: 0;
    border: 3px solid var(--rcord-game-red-edge);
    border-radius: 50%;
    background-color: var(--rcord-game-red);
  }
  .disc.seat1 {
    border-color: var(--rcord-game-yellow-edge);
    background-color: var(--rcord-game-yellow);
    box-shadow: inset 0 0 0 5px var(--rcord-game-yellow), inset 0 0 0 8px var(--rcord-game-yellow-edge);
  }
  .disc.ghost {
    inset: 10%;
    opacity: 0.55;
  }
  .disc.last::after {
    position: absolute;
    top: 50%;
    left: 50%;
    width: 22%;
    height: 22%;
    border-radius: 50%;
    background-color: var(--rcord-game-frame-edge);
    content: "";
    transform: translate(-50%, -50%);
  }
  .disc.win {
    outline: 3px solid var(--rcord-text-on-accent);
    outline-offset: 2px;
    animation: glow 900ms ease-in-out infinite alternate;
  }
  .disc.dim {
    opacity: 0.45;
  }
  .disc.fall {
    animation: fall calc(160ms + var(--fall) * 28ms) cubic-bezier(0.33, 0, 0.67, 1);
  }
  .disc.fall.win {
    animation:
      fall calc(160ms + var(--fall) * 28ms) cubic-bezier(0.33, 0, 0.67, 1),
      glow 900ms ease-in-out calc(160ms + var(--fall) * 28ms) infinite alternate;
  }
  @keyframes fall {
    0% {
      transform: translateY(calc(var(--fall) * -122%));
    }
    72% {
      transform: translateY(0);
    }
    86% {
      transform: translateY(-9%);
    }
    100% {
      transform: translateY(0);
    }
  }
  @keyframes glow {
    from {
      outline-color: var(--rcord-text-on-accent);
    }
    to {
      outline-color: var(--rcord-game-frame-edge);
    }
  }
  .columns {
    position: absolute;
    inset: 0;
    display: grid;
    grid-template-columns: repeat(7, 1fr);
    padding: 0 2.5%;
  }
  .column {
    min-width: 0;
    margin: 0;
    padding: 0;
    border: 0;
    border-radius: var(--rcord-radius-md);
    background-color: transparent;
    cursor: pointer;
  }
  .column:hover:not([aria-disabled="true"]),
  .column:focus-visible {
    background-color: var(--rcord-state-hover);
  }
  .column:focus-visible {
    outline: 2px solid var(--rcord-focus-ring);
    outline-offset: -2px;
  }
  .column[aria-disabled="true"] {
    cursor: default;
  }
  .column.full:hover {
    cursor: not-allowed;
  }
  @media (prefers-reduced-motion: reduce) {
    .disc.fall,
    .disc.win,
    .disc.fall.win {
      animation: none;
    }
  }
</style>
