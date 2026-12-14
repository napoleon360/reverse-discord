<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { sendGameAction } from "../../lib/activities";
  import { chessReview } from "../../lib/activityState";
  import type { ActivitySession } from "../../lib/activityState";
  import { sessionResult } from "../../lib/games/chessReviewApi";
  import { lookUpResult } from "../../lib/games/chessReviewView";
  import type { Id } from "../../lib/api";
  import { displayName } from "../../lib/format";
  import { gameMuted, playGameSound, setGameMuted, unlockGameAudio } from "../../lib/games/gameSounds";
  import {
    countdown,
    describeRejection,
    endingText,
    gameRecords,
    gameRejection,
    roundNumber,
    scoreText,
    seriesLabel,
  } from "../../lib/games/gameSync";
  import type { GameView } from "../../lib/games/gameSync";
  import { app, findUser } from "../../lib/store";
  import Icon from "../Icon.svelte";
  import GameLobby from "./GameLobby.svelte";

  type Props = { session: ActivitySession; compact: boolean };

  const loadConnect4 = () => import("./Connect4Board.svelte");
  const loadChess = () => import("./ChessBoard.svelte");

  let { session, compact }: Props = $props();

  const mountedAt = Date.now();
  let root = $state<HTMLElement | null>(null);
  let now = $state(performance.now());
  let notice = $state<string | null>(null);
  let announcement = $state("");
  const OUTCOME_DELAY_MS = 700;
  const REVIEW_LOOKUPS = 5;
  const REVIEW_LOOKUP_MS = 1_000;
  let phaseKey: string | null = null;
  let reviewId = $state<Id | null>(null);
  let reviewLookup = $state<"idle" | "searching" | "missing" | "unreachable">("idle");
  let reviewKey: string | null = null;

  const record = $derived($gameRecords[session.session_id] ?? null);
  const view = $derived(record?.view ?? null);
  const selfId = $derived($app.user?.id ?? null);
  const online = $derived($app.gatewayStatus === "online");
  const hosting = $derived(session.host_id === selfId);
  const names = $derived.by((): [string, string] => {
    const seats = view?.seats ?? [];
    const bot = view?.bot ?? null;
    const label = (seat: number): string => (bot !== null && bot.seat === seat ? bot.label : nameOf(seats[seat] ?? null));
    return [label(0), label(1)];
  });
  const whiteSeat = $derived(view?.kind === "chess" && typeof view.board?.white === "number" ? view.board.white : null);
  const turnSeat = $derived.by((): number | null => {
    const board = view?.board ?? null;
    if (view === null || view.phase !== "playing" || board === null || board.over === true) {
      return null;
    }
    if (view.kind === "connect4") {
      return typeof board.turn === "number" ? board.turn : null;
    }
    if (whiteSeat === null) {
      return null;
    }
    return board.turn === "white" ? whiteSeat : 1 - whiteSeat;
  });
  const nextRoundMs = $derived(
    record === null || view?.next_round_ms === null ? null : countdown(view?.next_round_ms, record, now, true),
  );

  $effect(() => {
    const over = view !== null && view.kind === "chess" && view.phase === "match_over" && view.options.announce;
    const key = over && view !== null ? `${session.session_id}:${view.match}` : null;
    untrack(() => {
      if (key === reviewKey) {
        return;
      }
      reviewKey = key;
      reviewId = null;
      reviewLookup = "idle";
      if (key !== null && view !== null) {
        void findReview(key, view.match);
      }
    });
  });

  async function findReview(key: string, match: number): Promise<void> {
    reviewLookup = "searching";
    const found = await lookUpResult(
      () => sessionResult(session.session_id, match),
      () => reviewKey === key,
      () => new Promise((resolve) => setTimeout(resolve, REVIEW_LOOKUP_MS)),
      REVIEW_LOOKUPS,
    );
    if (found === null) {
      return;
    }
    reviewId = found.id;
    reviewLookup = found.outcome === "found" ? "idle" : found.outcome;
  }

  function retryReview(): void {
    const key = reviewKey;
    const match = view?.match;
    if (key !== null && match !== undefined && reviewLookup !== "searching") {
      void findReview(key, match);
    }
  }

  function nameOf(userId: Id | null): string {
    if (userId === null) {
      return "Joueur";
    }
    return displayName(findUser($app, userId), userId);
  }

  function sideOf(seat: number): string {
    if (whiteSeat === null) {
      return seat === 0 ? "Rouge" : "Jaune";
    }
    return seat === whiteSeat ? "Blancs" : "Noirs";
  }

  function announce(text: string): void {
    announcement = "";
    void Promise.resolve().then(() => {
      announcement = text;
    });
  }

  function send(payload: Record<string, unknown>): boolean {
    notice = null;
    unlockGameAudio();
    if (!online || !sendGameAction(session.session_id, payload)) {
      notice = "Connexion perdue : l'action n'a pas été envoyée. Réessayez dès la reconnexion.";
      return false;
    }
    return true;
  }

  function roundHeadline(current: GameView): string {
    const result = current.result;
    if (result === null) {
      return "";
    }
    if (result.aborted) {
      return "Partie annulée";
    }
    if (result.winner === null) {
      return current.series_rounds > 1 ? `Manche ${current.rounds.length} : nulle` : "Partie nulle";
    }
    const winner = `${names[result.winner]}${current.kind === "chess" ? ` (${sideOf(result.winner)})` : ""}`;
    return current.series_rounds > 1 ? `Manche ${current.rounds.length} : ${winner} gagne` : `${winner} gagne`;
  }

  function matchHeadline(current: GameView): string {
    const concluded = current.concluded;
    if (concluded === null) {
      return "";
    }
    if (concluded.aborted) {
      return "Partie annulée";
    }
    const series = current.series_rounds > 1;
    if (concluded.winner === null) {
      return series ? "Série nulle" : "Partie nulle";
    }
    const tally = `${scoreText(current.score[concluded.winner])} à ${scoreText(current.score[1 - concluded.winner])}`;
    return series ? `${names[concluded.winner]} remporte la série ${tally}` : `${names[concluded.winner]} remporte la partie`;
  }

  function outcomeSound(current: GameView): void {
    const round = current.result;
    if (round !== null && !round.aborted) {
      if (current.kind === "chess") {
        playGameSound("chess.game_end");
      } else {
        playGameSound(round.winner === null ? "connect4.round_end" : "connect4.win_line");
      }
    }
    if (current.phase !== "match_over") {
      return;
    }
    const result = current.concluded ?? current.result;
    const verdict =
      result === null || result.aborted || result.winner === null
        ? "game.draw"
        : current.you === null || current.you === result.winner
          ? "game.win"
          : "game.lose";
    setTimeout(() => playGameSound(verdict), round === null ? 0 : OUTCOME_DELAY_MS);
  }

  function onPhase(current: GameView): void {
    if (current.phase === "playing") {
      const starter =
        current.kind === "chess" && whiteSeat !== null ? `${names[whiteSeat]} a les Blancs` : `${names[current.starter]} commence`;
      announce(`Manche ${roundNumber(current)} : ${starter}.`);
      playGameSound("game.start");
      return;
    }
    if (current.phase === "round_over" || current.phase === "match_over") {
      const reason = current.result === null ? "" : ` (${endingText(current.result.reason)})`;
      const match = current.phase === "match_over" && current.series_rounds > 1 ? ` ${matchHeadline(current)}.` : "";
      announce(`${roundHeadline(current)}${reason}.${match}`);
      outcomeSound(current);
    }
  }

  $effect(() => {
    const current = view;
    if (current === null) {
      return;
    }
    const key = `${current.match}:${current.round}:${current.phase}`;
    untrack(() => {
      if (phaseKey !== null && phaseKey !== key) {
        onPhase(current);
      }
      phaseKey = key;
    });
  });

  $effect(() => {
    if (record !== null) {
      now = performance.now();
    }
  });

  $effect(() => {
    const phase = view?.phase;
    if (phase !== "playing" && phase !== "round_over") {
      return;
    }
    const timer = setInterval(() => {
      now = performance.now();
    }, 100);
    return () => clearInterval(timer);
  });

  $effect(() => {
    const rejected = $gameRejection;
    if (rejected !== null && rejected.sessionId === session.session_id && rejected.at >= mountedAt) {
      untrack(() => {
        notice = describeRejection(rejected);
        playGameSound(view?.kind === "chess" ? "chess.illegal" : "connect4.full");
      });
    }
  });

  $effect(() => {
    if (record === null && online) {
      untrack(() => sendGameAction(session.session_id, { type: "sync" }));
    }
  });

  onMount(() => {
    const unlock = () => unlockGameAudio();
    root?.addEventListener("pointerdown", unlock);
    root?.addEventListener("keydown", unlock);
    return () => {
      root?.removeEventListener("pointerdown", unlock);
      root?.removeEventListener("keydown", unlock);
    };
  });
</script>

<div
  class="room"
  class:compact
  bind:this={root}
  data-testid="game-room"
  data-kind={view?.kind ?? ""}
  data-phase={view?.phase ?? "loading"}
  data-rev={record?.rev ?? 0}
  data-seat={view?.you ?? ""}
>
  <p class="sr-only" aria-live="polite" data-testid="game-announcer">{announcement}</p>

  {#if view === null || record === null}
    <p class="ui-hint state" role="status" data-testid="game-loading">
      {online ? "Chargement de la partie…" : "Partie indisponible hors ligne : elle reprendra dès la reconnexion."}
    </p>
  {:else}
    {#if !online}
      <p class="ui-alert warning banner" role="status" data-testid="game-offline">
        <Icon name="signal" size={16} />
        Connexion perdue : la partie continue sur le serveur et reprendra ici exactement où elle en est.
      </p>
    {/if}
    {#if notice !== null}
      <p class="ui-alert danger banner" role="alert" data-testid="game-notice">
        <Icon name="alert" size={16} />
        <span>{notice}</span>
      </p>
    {/if}

    {#if view.phase === "lobby"}
      <GameLobby {session} {view} {selfId} {hosting} interactive={online} {send} {nameOf} {compact} />
    {:else}
      {#if !compact}
        <header class="scoreboard" data-testid="game-scoreboard">
          {#each [0, 1] as seat (seat)}
            <div
              class="contender"
              class:turn={turnSeat === seat}
              class:right={seat === 1}
              data-testid="game-contender"
              data-seat={seat}
              data-turn={turnSeat === seat}
            >
              {#if view.kind === "connect4"}
                <span class={`chip seat${seat}`} aria-hidden="true"></span>
              {:else}
                <span class="ui-badge" class:dark={whiteSeat !== seat}>{sideOf(seat)}</span>
              {/if}
              <span class="who">
                <span class="name">{#if view.bot?.seat === seat}<span class="bot-mark" data-testid="game-bot-mark"><Icon name="bot" size={14} /></span>{/if}{names[seat]}{view.you === seat ? " (vous)" : ""}</span>
                {#if view.bot?.seat === seat && view.thinking && view.phase === "playing"}
                  <span class="turn-tag" data-testid="game-bot-thinking">Réfléchit…</span>
                {:else if turnSeat === seat}
                  <span class="turn-tag">{view.you === seat ? "À vous de jouer" : "Au trait"}</span>
                {/if}
              </span>
              <span class="points" data-testid="game-score">
                {scoreText(view.score[seat] ?? 0)}<span class="sr-only"> point(s)</span>
              </span>
            </div>
            {#if seat === 0}
              <div class="series">
                <span>{seriesLabel(view.options.series)}</span>
                {#if view.series_rounds > 1}
                  <span class="round" data-testid="game-round">Manche {roundNumber(view)}</span>
                {/if}
              </div>
            {/if}
          {/each}
          <button
            type="button"
            class="mute"
            aria-pressed={$gameMuted}
            title={$gameMuted ? "Rétablir les sons" : "Couper les sons"}
            data-testid="game-mute"
            onclick={() => setGameMuted(!$gameMuted)}
          >
            <Icon name={$gameMuted ? "volume-off" : "volume"} size={16} />
            <span class="sr-only">{$gameMuted ? "Rétablir les sons" : "Couper les sons"}</span>
          </button>
        </header>
      {/if}

      {#if (view.phase === "round_over" || view.phase === "match_over") && view.result !== null}
        <section class="outcome" class:compact aria-label="Résultat" data-testid="game-outcome" data-phase={view.phase}>
          <div class="lines">
            <p class="headline" data-testid="game-outcome-headline">
              {view.phase === "match_over" && view.series_rounds > 1 ? matchHeadline(view) : roundHeadline(view)}
            </p>
            {#if !compact}
              <p class="detail">
                {endingText(view.result.reason)}
                {#if view.phase === "round_over" && nextRoundMs !== null}
                  · manche suivante dans {Math.ceil(nextRoundMs / 1000)} s
                {/if}
              </p>
            {/if}
          </div>
          {#if view.phase === "match_over" && !compact}
            <div class="actions">
              {#if view.you !== null}
                {@const mine = view.rematch[view.you] === true}
                {@const theirs = view.rematch[1 - view.you] === true}
                {#if theirs && !mine}
                  <span class="ui-badge accent" data-testid="game-rematch-offered">{names[1 - view.you]} propose une revanche</span>
                {/if}
                {#if mine}
                  <span class="ui-badge" data-testid="game-rematch-waiting">En attente de {names[1 - view.you]}…</span>
                  <button
                    type="button"
                    class="button-quiet ui-compact"
                    disabled={!online}
                    data-testid="game-rematch-cancel"
                    onclick={() => send({ type: "rematch_cancel" })}
                  >
                    Retirer la demande
                  </button>
                {:else}
                  <button
                    type="button"
                    class="button-primary ui-compact"
                    disabled={!online}
                    data-testid="game-rematch"
                    onclick={() => send({ type: "rematch" })}
                  >
                    <Icon name="replay" size={14} />
                    {theirs ? "Accepter la revanche" : "Revanche"}
                  </button>
                {/if}
              {/if}
              {#if view.kind === "chess" && view.options.announce}
                <button
                  type="button"
                  class="button-quiet ui-compact"
                  disabled={reviewId === null}
                  data-testid="game-review"
                  onclick={() => {
                    if (reviewId !== null) {
                      chessReview.set({ kind: "review", resultId: reviewId, ply: null });
                    }
                  }}
                >
                  <Icon name="graduation" size={14} />
                  {view.series_rounds > 1 ? "Bilan de la dernière manche" : "Bilan de la partie"}
                </button>
                {#if reviewLookup === "missing" || reviewLookup === "unreachable"}
                  <span class="ui-hint" data-testid="game-review-missing" data-reason={reviewLookup}>
                    {reviewLookup === "missing"
                      ? "Bilan indisponible : la partie n'a pas été archivée."
                      : "Bilan introuvable pour l'instant : le serveur ne répond pas."}
                  </span>
                  <button type="button" class="button-quiet ui-compact" data-testid="game-review-retry" onclick={retryReview}>
                    <Icon name="refresh" size={14} /> Réessayer
                  </button>
                {/if}
                {#if view.you !== null}
                  <button type="button" class="button-quiet ui-compact" data-testid="game-exercises" onclick={() => chessReview.set({ kind: "exercises" })}>
                    Mes exercices
                  </button>
                {/if}
              {:else if view.kind === "chess"}
                <span class="ui-hint" data-testid="game-review-unpublished">Partie non publiée dans le salon : pas de bilan.</span>
              {/if}
              {#if hosting}
                <button
                  type="button"
                  class="button-quiet ui-compact"
                  disabled={!online}
                  data-testid="game-to-lobby"
                  onclick={() => send({ type: "lobby" })}
                >
                  Changer les options
                </button>
              {/if}
            </div>
          {/if}
        </section>
      {/if}

      <div class="arena">
        {#if view.kind === "connect4"}
          {#await loadConnect4() then loaded}
            {@const Connect4Board = loaded.default}
            <Connect4Board {view} {record} {names} {compact} {now} interactive={online} {send} {announce} />
          {:catch}
            <p class="ui-hint lazy-offline state" role="status" data-testid="lazy-offline">
              Puissance 4 indisponible hors ligne : reconnectez-vous puis réessayez.
            </p>
          {/await}
        {:else}
          {#await loadChess() then loaded}
            {@const ChessBoard = loaded.default}
            <ChessBoard sessionId={session.session_id} {view} {record} {names} {compact} {now} interactive={online} {send} {announce} />
          {:catch}
            <p class="ui-hint lazy-offline state" role="status" data-testid="lazy-offline">
              Échecs indisponibles hors ligne : reconnectez-vous puis réessayez.
            </p>
          {/await}
        {/if}
      </div>
    {/if}
  {/if}
</div>

<style>
  .room {
    --rcord-game-red: #e5484d;
    --rcord-game-red-edge: #a8262b;
    --rcord-game-yellow: #f5c518;
    --rcord-game-yellow-edge: #b98d00;
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }
  .state {
    margin: auto;
    padding: 24px;
    text-align: center;
  }
  .banner {
    flex: none;
    margin: 8px 12px 0;
  }
  .scoreboard {
    display: flex;
    flex: none;
    align-items: center;
    gap: 12px;
    min-width: 0;
    padding: 8px 12px;
    border-bottom: 1px solid var(--rcord-border-subtle);
  }
  .contender {
    display: flex;
    flex: 1 1 0;
    align-items: center;
    gap: 8px;
    min-width: 0;
    padding: 4px 8px;
    border: 1px solid transparent;
    border-radius: var(--rcord-radius-md);
  }
  .contender.right {
    flex-direction: row-reverse;
    text-align: right;
  }
  .contender.turn {
    border-color: var(--rcord-border-strong);
    background-color: var(--rcord-state-hover);
  }
  .chip {
    flex: none;
    width: 18px;
    height: 18px;
    border: 2px solid var(--rcord-game-red-edge);
    border-radius: 50%;
    background-color: var(--rcord-game-red);
  }
  .chip.seat1 {
    border-color: var(--rcord-game-yellow-edge);
    background-color: var(--rcord-game-yellow);
    box-shadow: inset 0 0 0 3px var(--rcord-game-yellow), inset 0 0 0 5px var(--rcord-game-yellow-edge);
  }
  .ui-badge.dark {
    background-color: var(--rcord-text-strong);
    color: var(--rcord-surface-raised);
  }
  .who {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }
  .name {
    overflow: hidden;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-sm);
    font-weight: var(--rcord-font-weight-semibold);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .bot-mark {
    display: inline-flex;
    margin-right: 4px;
    color: var(--rcord-text-muted);
    vertical-align: -2px;
  }
  .turn-tag {
    color: var(--rcord-text-accent);
    font-size: var(--rcord-font-size-xs);
    font-weight: var(--rcord-font-weight-semibold);
  }
  .points {
    flex: none;
    min-width: 28px;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-lg);
    font-weight: var(--rcord-font-weight-bold);
    font-variant-numeric: tabular-nums;
    text-align: center;
  }
  .series {
    display: flex;
    flex: none;
    flex-direction: column;
    align-items: center;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
    text-align: center;
  }
  .round {
    color: var(--rcord-text-normal);
    font-weight: var(--rcord-font-weight-semibold);
  }
  .mute {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 32px;
    height: 32px;
    border: 0;
    border-radius: var(--rcord-radius-md);
    background-color: transparent;
    color: var(--rcord-text-muted);
    cursor: pointer;
    transition: background-color var(--rcord-transition);
  }
  .mute:hover,
  .mute[aria-pressed="true"] {
    background-color: var(--rcord-state-hover);
    color: var(--rcord-text-strong);
  }
  .outcome {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 16px;
    padding: 8px 12px;
    border-bottom: 1px solid var(--rcord-border-subtle);
    background-color: var(--rcord-bg-accent-faint);
  }
  .outcome.compact {
    padding: 4px 8px;
  }
  .lines {
    display: flex;
    flex: 1 1 220px;
    flex-direction: column;
    min-width: 0;
  }
  .outcome.compact .lines {
    flex-basis: auto;
  }
  .headline {
    margin: 0;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-md);
    font-weight: var(--rcord-font-weight-bold);
  }
  .outcome.compact .headline {
    font-size: var(--rcord-font-size-sm);
  }
  .detail {
    margin: 0;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-sm);
    font-variant-numeric: tabular-nums;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  .arena {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }
  @media (max-width: 767px) {
    .scoreboard {
      gap: 6px;
      padding: 6px 8px;
    }
    .series {
      display: none;
    }
    .mute {
      width: 44px;
      height: 44px;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .mute {
      transition: none;
    }
  }
</style>
