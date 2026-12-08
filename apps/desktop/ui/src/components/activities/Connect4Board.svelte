<script lang="ts">
  import { tick, untrack } from "svelte";
  import { COLUMNS, ROWS, describeColumn, isWinning, landingRow, nextColumn, parseConnect4, parseDisc } from "../../lib/games/connect4View";
  import { countdownTick, playGameSound } from "../../lib/games/gameSounds";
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
        playGameSound("connect4.full");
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
      playGameSound("connect4.drop");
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
    untrack(() => countdownTick(`connect4:${key}`, left));
    if (warned !== key) {
      warned = key;
      untrack(() => playGameSound("game.timer_low"));
    }
  });

  $effect(() => {
    const column = hover;
    if (column !== null && mine) {
      untrack(() => playGameSound("connect4.hover"));
    }
  });
</script>

{#if board !== null}
  <div
    class="connect4"
    class:compact
    data-testid="connect4"
    data-turn={board.turn}
    data-moves={board.moves}
    data-over={board.over}
    data-you={you ?? ""}
  >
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
                <span
                  class="cell"
                  class:preview
                  class:lit={mine && hover === column}
                  data-testid="connect4-cell"
                  data-column={column}
                  data-row={row}
                  data-seat={seat ?? ""}
                >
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
            <div class="columns" class:live={mine} data-seat={you} role="group" aria-label="Colonnes : choisissez où lâcher votre jeton">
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
    --c4-frame: color-mix(in srgb, var(--rcord-accent) 62%, var(--rcord-surface-stage));
    --c4-frame-hi: color-mix(in srgb, var(--c4-frame) 76%, var(--rcord-text-on-accent));
    --c4-frame-lo: color-mix(in srgb, var(--c4-frame) 68%, var(--rcord-surface-stage));
    --c4-frame-edge: color-mix(in srgb, var(--c4-frame) 42%, var(--rcord-surface-stage));
    --c4-gloss: color-mix(in srgb, var(--rcord-text-on-accent) 22%, transparent);
    --c4-shade: var(--rcord-overlay);
    --c4-red-hi: color-mix(in srgb, var(--rcord-game-red) 50%, var(--rcord-text-on-accent));
    --c4-yellow-hi: color-mix(in srgb, var(--rcord-game-yellow) 45%, var(--rcord-text-on-accent));
    --c4-mark: var(--rcord-text-on-accent);
    --c4-mark-edge: var(--rcord-surface-stage);
    --c4-glow: color-mix(in srgb, var(--rcord-warning) 85%, transparent);
    --c4-light: color-mix(in srgb, var(--rcord-text-on-accent) 20%, transparent);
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
    transition: width 240ms linear;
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
    width: min(100cqw, 96cqh, 620px);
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
    padding: 2px 6px;
    border-radius: var(--rcord-radius-pill);
    background-color: var(--rcord-surface-raised);
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
    font-weight: var(--rcord-font-weight-semibold);
  }
  .frame {
    position: relative;
    padding: 2.5%;
    border: 2px solid var(--c4-frame-edge);
    border-radius: 18px 18px 10px 10px;
    background:
      linear-gradient(180deg, var(--c4-gloss), transparent 18%),
      linear-gradient(160deg, var(--c4-frame-hi), var(--c4-frame) 42%, var(--c4-frame-lo));
    box-shadow:
      inset 0 2px 0 var(--c4-gloss),
      inset 0 -5px 0 var(--c4-frame-lo),
      0 7px 0 var(--c4-frame-edge),
      0 18px 32px var(--c4-shade);
  }
  .compact .frame {
    border-radius: 10px;
    box-shadow:
      inset 0 2px 0 var(--c4-gloss),
      0 3px 0 var(--c4-frame-edge);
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
    box-shadow:
      inset 0 5px 7px var(--c4-shade),
      inset 0 -1px 0 var(--c4-gloss),
      0 0 0 2px var(--c4-frame-edge),
      0 2px 0 var(--c4-gloss);
    transition: background-color 120ms ease-out;
  }
  .cell.lit {
    background-color: var(--rcord-surface-raised);
  }
  .cell.preview::after {
    position: absolute;
    inset: 12%;
    border: 2px dashed var(--c4-mark);
    border-radius: 50%;
    background-color: var(--rcord-game-red);
    content: "";
    opacity: 0.4;
  }
  .connect4[data-you="1"] .cell.preview::after {
    background-color: var(--rcord-game-yellow);
  }
  .disc {
    position: absolute;
    inset: 0;
    border: 2px solid var(--rcord-game-red-edge);
    border-radius: 50%;
    background: radial-gradient(circle at 34% 28%, var(--c4-red-hi) 0 14%, var(--rcord-game-red) 46%, var(--rcord-game-red-edge) 100%);
    box-shadow:
      inset 0 -4px 6px var(--c4-shade),
      inset 0 3px 3px var(--c4-gloss),
      0 3px 4px var(--c4-shade);
  }
  .disc.seat1 {
    border-color: var(--rcord-game-yellow-edge);
    background: radial-gradient(circle at 34% 28%, var(--c4-yellow-hi) 0 14%, var(--rcord-game-yellow) 46%, var(--rcord-game-yellow-edge) 100%);
  }
  .disc.seat1::before {
    position: absolute;
    inset: 18%;
    border: 3px solid var(--rcord-game-yellow-edge);
    border-radius: 50%;
    content: "";
  }
  .disc.ghost {
    inset: 10%;
    opacity: 0.6;
    animation: hover 1.4s ease-in-out infinite alternate;
  }
  .disc.last::after {
    position: absolute;
    top: 50%;
    left: 50%;
    width: 24%;
    height: 24%;
    border-radius: 50%;
    background-color: var(--c4-mark);
    box-shadow: 0 0 0 2px var(--c4-mark-edge);
    content: "";
    transform: translate(-50%, -50%);
  }
  .disc.win {
    z-index: 1;
    outline: 3px solid var(--c4-mark);
    outline-offset: 2px;
    animation: glow 900ms ease-in-out infinite alternate;
  }
  .disc.dim {
    filter: saturate(0.45);
    opacity: 0.5;
  }
  .disc.fall {
    z-index: 2;
    animation: fall calc(220ms + var(--fall) * 40ms) linear;
  }
  .disc.fall.win {
    animation:
      fall calc(220ms + var(--fall) * 40ms) linear,
      glow 900ms ease-in-out calc(220ms + var(--fall) * 40ms) infinite alternate;
  }
  @keyframes fall {
    0% {
      transform: translateY(calc(var(--fall) * -122%));
      animation-timing-function: cubic-bezier(0.55, 0, 1, 0.45);
    }
    62% {
      transform: translateY(0);
      animation-timing-function: cubic-bezier(0, 0.55, 0.45, 1);
    }
    76% {
      transform: translateY(-14%);
      animation-timing-function: cubic-bezier(0.55, 0, 1, 0.45);
    }
    86% {
      transform: translateY(0);
      animation-timing-function: cubic-bezier(0, 0.55, 0.45, 1);
    }
    93% {
      transform: translateY(-4%);
      animation-timing-function: cubic-bezier(0.55, 0, 1, 0.45);
    }
    100% {
      transform: translateY(0);
    }
  }
  @keyframes glow {
    from {
      box-shadow:
        inset 0 -4px 6px var(--c4-shade),
        0 0 4px 1px var(--c4-glow);
    }
    to {
      box-shadow:
        inset 0 -4px 6px var(--c4-shade),
        0 0 18px 7px var(--c4-glow);
    }
  }
  @keyframes hover {
    from {
      transform: translateY(-6%);
    }
    to {
      transform: translateY(6%);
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
    border-radius: 14px;
    background-color: transparent;
    cursor: pointer;
    transition: background-color 120ms ease-out;
  }
  .columns.live .column:hover:not([aria-disabled="true"]),
  .columns.live .column:focus-visible {
    background: linear-gradient(180deg, var(--c4-light), transparent 85%);
    box-shadow: inset 0 0 0 1px var(--c4-gloss);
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
    .disc.fall.win,
    .disc.ghost {
      animation: none;
    }
    .disc.win {
      box-shadow:
        inset 0 -4px 6px var(--c4-shade),
        0 0 12px 4px var(--c4-glow);
    }
    .cell,
    .column,
    .fill {
      transition: none;
    }
  }
</style>
