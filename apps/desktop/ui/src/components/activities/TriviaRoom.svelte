<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { trapDepth } from "../../lib/a11y";
  import { sendGameAction } from "../../lib/activities";
  import type { ActivitySession } from "../../lib/activityState";
  import type { Id } from "../../lib/api";
  import { displayName } from "../../lib/format";
  import { gameMuted, playGameSound, setGameMuted, unlockGameAudio } from "../../lib/games/gameSounds";
  import { countdown, describeRejection, gameRecords, gameRejection } from "../../lib/games/gameSync";
  import { CHOICE_LETTERS, choiceFromKey, parseTriviaBoard, parseTriviaOptions, shareOf, successRate } from "../../lib/games/partyView";
  import { app, findUser } from "../../lib/store";
  import Icon from "../Icon.svelte";
  import PartyPodium from "./PartyPodium.svelte";
  import TriviaLobby from "./TriviaLobby.svelte";
  import TwoStepButton from "./TwoStepButton.svelte";

  type Props = { session: ActivitySession; compact: boolean };

  const STREAK_FROM = 3;
  const STREAK_DELAY_MS = 450;
  let { session, compact }: Props = $props();

  const mountedAt = Date.now();
  let root = $state<HTMLElement | null>(null);
  let now = $state(performance.now());
  let notice = $state<string | null>(null);
  let announcement = $state("");
  let stageKey: string | null = null;
  let lastBeep = -1;

  const record = $derived($gameRecords[session.session_id] ?? null);
  const view = $derived(record?.view.kind === "trivia" ? record.view : null);
  const board = $derived(view === null ? null : parseTriviaBoard(view.board));
  const options = $derived(parseTriviaOptions(view?.settings ?? {}));
  const question = $derived(board?.question ?? null);
  const selfId = $derived($app.user?.id ?? null);
  const online = $derived($app.gatewayStatus === "online");
  const hosting = $derived(session.host_id === selfId);
  const amPlayer = $derived(session.participants.some((entry) => entry.user_id === selfId && entry.role === "player"));
  const mine = $derived(board?.ranking.find((row) => row.userId === selfId) ?? null);
  const remaining = $derived(board === null || record === null ? null : countdown(board.deadlineMs, record, now, true));
  const seconds = $derived(remaining === null ? null : Math.ceil(remaining / 1000));
  const asking = $derived(view?.phase === "playing" && board?.stage === "question");
  const canAnswer = $derived(asking && amPlayer && question !== null && question.yourChoice === null && online);
  const nextLabel = $derived.by((): string => {
    if (board?.stage === "standings") {
      return "Question suivante";
    }
    if (question !== null && question.number >= question.total) {
      return "Voir les résultats";
    }
    return board?.solo ? "Question suivante" : "Voir le classement";
  });
  const asked = $derived(question?.number ?? 0);
  const totalAnswers = $derived(question?.reveal?.counts.reduce((sum, count) => sum + count, 0) ?? 0);
  const rows = $derived(
    (board?.ranking ?? []).map((row) => ({
      userId: row.userId,
      score: row.score,
      rank: row.rank,
      detail: `${row.correct}/${asked} · série ${row.bestStreak}`,
    })),
  );

  function nameOf(userId: Id | null): string {
    return userId === null ? "Joueur" : displayName(findUser($app, userId), userId);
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

  function pick(choice: number): void {
    if (canAnswer && question !== null && choice < question.choices.length) {
      if (send({ type: "answer", choice })) {
        playGameSound("trivia.lock");
      }
    }
  }

  function onKey(event: KeyboardEvent): void {
    if (!canAnswer || trapDepth() > 0 || event.ctrlKey || event.metaKey || event.altKey) {
      return;
    }
    const target = event.target instanceof HTMLElement ? event.target : null;
    if (target !== null && (target.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName))) {
      return;
    }
    const choice = choiceFromKey(event.key);
    if (choice !== null) {
      event.preventDefault();
      pick(choice);
    }
  }

  function tileState(index: number): string {
    if (question === null) {
      return "";
    }
    if (question.reveal !== null) {
      if (index === question.reveal.answer) {
        return "right";
      }
      return index === question.yourChoice ? "wrong" : "dim";
    }
    return index === question.yourChoice ? "locked" : "";
  }

  function onStage(phase: string): void {
    if (board === null) {
      return;
    }
    if (phase === "match_over") {
      const top = board.ranking[0]?.userId ?? null;
      announce(board.solo ? `Quiz terminé : ${mine?.correct ?? 0} bonne(s) réponse(s).` : `Quiz terminé : ${nameOf(top)} l'emporte.`);
      playGameSound(!board.solo && top === selfId ? "game.win" : "game.podium");
      return;
    }
    if (question === null) {
      return;
    }
    if (board.stage === "question") {
      announce(`Question ${question.number} sur ${question.total} : ${question.text}`);
      playGameSound(question.number === 1 ? "game.start" : "trivia.question");
    } else if (board.stage === "reveal" && question.reveal !== null) {
      const right = question.choices[question.reveal.answer] ?? "";
      const verdict =
        question.yourChoice === null ? "Pas de réponse." : question.yourChoice === question.reveal.answer ? `Bonne réponse, plus ${mine?.gain ?? 0} points.` : "Mauvaise réponse.";
      announce(`Réponse : ${right}. ${amPlayer ? verdict : ""}`);
      if (amPlayer) {
        const right = question.yourChoice !== null && question.yourChoice === question.reveal.answer;
        playGameSound(right ? "trivia.correct" : "trivia.wrong");
        if (right && (mine?.streak ?? 0) >= STREAK_FROM) {
          setTimeout(() => playGameSound("trivia.streak"), STREAK_DELAY_MS);
        }
      }
    } else if (board.stage === "standings") {
      playGameSound("trivia.leaderboard");
      announce(mine === null ? "Classement provisoire." : `Classement provisoire : vous êtes ${mine.rank === 1 ? "premier" : `${mine.rank}e`} avec ${mine.score} points.`);
    }
  }

  $effect(() => {
    const phase = view?.phase ?? "loading";
    const key = `${view?.match ?? 0}:${board?.source ?? ""}:${question?.number ?? 0}:${board?.stage ?? ""}:${phase}`;
    untrack(() => {
      if (stageKey !== null && stageKey !== key) {
        onStage(phase);
      }
      stageKey = key;
    });
  });

  $effect(() => {
    const left = seconds;
    if (left === null || !asking || left > 5 || left <= 0 || left === lastBeep) {
      return;
    }
    untrack(() => {
      lastBeep = left;
      playGameSound(left === 5 ? "game.timer_low" : "game.countdown_tick");
    });
  });

  $effect(() => {
    if (record !== null) {
      now = performance.now();
    }
  });

  $effect(() => {
    if (view?.phase !== "playing") {
      return;
    }
    const timer = setInterval(() => {
      now = performance.now();
    }, 250);
    return () => clearInterval(timer);
  });

  $effect(() => {
    const rejected = $gameRejection;
    if (rejected !== null && rejected.sessionId === session.session_id && rejected.at >= mountedAt) {
      untrack(() => {
        notice = describeRejection(rejected);
        playGameSound("ui.error");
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
    window.addEventListener("keydown", onKey);
    root?.addEventListener("pointerdown", unlock);
    return () => {
      window.removeEventListener("keydown", onKey);
      root?.removeEventListener("pointerdown", unlock);
    };
  });
</script>

<div
  class="room"
  class:compact
  bind:this={root}
  data-testid="trivia-room"
  data-phase={view?.phase ?? "loading"}
  data-stage={board?.stage ?? ""}
  data-question={question?.number ?? 0}
>
  <p class="sr-only" aria-live="polite" data-testid="trivia-announcer">{announcement}</p>

  {#if view === null || board === null || record === null}
    <p class="ui-hint state" role="status" data-testid="trivia-loading">
      {online ? "Chargement du quiz…" : "Quiz indisponible hors ligne : il reprendra dès la reconnexion."}
    </p>
  {:else}
    {#if !online}
      <p class="ui-alert warning banner" role="status" data-testid="trivia-offline">
        <Icon name="signal" size={16} />
        Connexion perdue : le quiz continue sur le serveur et reprendra ici exactement où il en est.
      </p>
    {/if}
    {#if notice !== null}
      <p class="ui-alert danger banner" role="alert" data-testid="trivia-notice">
        <Icon name="alert" size={16} />
        <span>{notice}</span>
      </p>
    {/if}

    {#if view.phase === "lobby"}
      <TriviaLobby {session} {board} {options} {selfId} {hosting} interactive={online} {compact} {send} {nameOf} />
    {:else}
      <header class="bar">
        <div class="where">
          {#if question !== null}
            <span class="count" data-testid="trivia-progress">Question {question.number} / {question.total}</span>
            {#if question.category !== null}
              <span class="ui-badge">{question.category}</span>
            {/if}
          {/if}
          {#if board.source === "review"}
            <span class="ui-badge accent">Révision</span>
          {:else if board.title !== null}
            <span class="ui-badge accent">{board.title}</span>
          {/if}
        </div>
        <div class="meta">
          {#if mine !== null}
            <span class="score" data-testid="trivia-my-score">{mine.score} pts</span>
            {#if mine.streak > 1}
              <span class="ui-badge success" data-testid="trivia-streak">Série de {mine.streak}</span>
            {/if}
          {/if}
          {#if seconds !== null && view.phase === "playing"}
            <span class="timer" class:low={asking && seconds <= 5} data-testid="trivia-timer">
              <Icon name="clock" size={14} />
              {seconds} s
            </span>
          {/if}
          <button
            type="button"
            class="icon-button"
            aria-pressed={$gameMuted}
            title={$gameMuted ? "Rétablir les sons" : "Couper les sons"}
            aria-label={$gameMuted ? "Rétablir les sons" : "Couper les sons"}
            data-testid="trivia-mute"
            onclick={() => setGameMuted(!$gameMuted)}
          >
            <Icon name={$gameMuted ? "volume-off" : "volume"} size={16} />
          </button>
        </div>
      </header>

      {#if asking && remaining !== null && board.limitMs > 0}
        <div class="progress" aria-hidden="true">
          <span style:width={`${Math.min(100, (remaining / board.limitMs) * 100)}%`}></span>
        </div>
      {/if}

      {#if view.phase === "playing" && question !== null && board.stage !== "standings"}
        <section class="question" aria-labelledby="trivia-question-text" data-testid="trivia-question">
          <h3 id="trivia-question-text">{question.text}</h3>
          <div class="tiles" role="group" aria-label="Choix de réponse">
            {#each question.choices as choice, index (index)}
              {@const status = tileState(index)}
              <button
                type="button"
                class={`tile tone${index} ${status}`}
                aria-pressed={question.yourChoice === index}
                aria-keyshortcuts={`${index + 1} ${CHOICE_LETTERS[index]}`}
                disabled={!canAnswer && question.yourChoice !== index && question.reveal === null}
                data-testid="trivia-choice"
                data-index={index}
                data-status={status}
                onclick={() => pick(index)}
              >
                <span class="letter" aria-hidden="true">{CHOICE_LETTERS[index]}</span>
                <span class="label">{choice}</span>
                {#if question.reveal !== null}
                  <span class="share" data-testid="trivia-share">{shareOf(question.reveal.counts[index] ?? 0, totalAnswers)} %</span>
                  <span class="bar-fill" style:width={`${shareOf(question.reveal.counts[index] ?? 0, totalAnswers)}%`} aria-hidden="true"></span>
                {/if}
                {#if status === "right"}
                  <Icon name="check" size={16} />
                {:else if status === "wrong"}
                  <Icon name="close" size={16} />
                {/if}
              </button>
            {/each}
          </div>
          {#if question.reveal === null}
            <p class="ui-hint status" data-testid="trivia-answered">
              {question.answered} / {question.players} réponse{question.players > 1 ? "s" : ""}
              {#if question.yourChoice !== null}
                · Réponse verrouillée
              {:else if amPlayer}
                · Touches 1 à 4 ou A à D
              {:else}
                · Vous regardez en spectateur
              {/if}
            </p>
          {:else}
            <div class="reveal" data-testid="trivia-reveal">
              {#if mine !== null && amPlayer}
                <p class="verdict" class:good={mine.lastCorrect}>
                  {#if question.yourChoice === null}
                    Pas de réponse cette fois.
                  {:else if mine.lastCorrect}
                    Bonne réponse : +{mine.gain} points{mine.bonus > 0 ? ` (dont ${mine.bonus} de série)` : ""}.
                  {:else}
                    Mauvaise réponse.
                  {/if}
                </p>
              {/if}
              {#if question.reveal.explanation !== ""}
                <p class="explanation">{question.reveal.explanation}</p>
              {/if}
              {#if question.reveal.source !== ""}
                <p class="ui-hint source">Source : {question.reveal.source}</p>
              {/if}
            </div>
          {/if}
        </section>
      {/if}

      {#if view.phase === "playing" && board.stage === "standings"}
        <section class="standings" aria-label="Classement provisoire" data-testid="trivia-standings">
          <h3>Classement après la question {question?.number ?? 0}</h3>
          <ol>
            {#each board.ranking as row (row.userId)}
              <li class:self={row.userId === selfId}>
                <span class="rank">{row.rank}</span>
                <span class="who">{nameOf(row.userId)}</span>
                {#if row.gain > 0}
                  <span class="gain">+{row.gain}</span>
                {/if}
                {#if row.streak > 1}
                  <span class="ui-badge success">Série {row.streak}</span>
                {/if}
                <span class="total">{row.score}</span>
              </li>
            {/each}
          </ol>
        </section>
      {/if}

      {#if view.phase === "playing"}
        <div class="controls">
          {#if hosting && board.stage !== "question"}
            <button type="button" class="button-primary ui-compact" disabled={!online} data-testid="trivia-next" onclick={() => send({ type: "next" })}>
              <Icon name="arrow-right" size={14} /> {nextLabel}
            </button>
          {/if}
          {#if hosting}
            <TwoStepButton label="Arrêter le quiz" confirmLabel="Confirmer l'arrêt" testid="trivia-stop" disabled={!online} onconfirm={() => send({ type: "stop" })} />
          {/if}
        </div>
      {/if}

      {#if view.phase === "match_over"}
        <section class="over" aria-label="Fin du quiz" data-testid="trivia-over">
          {#if !board.solo}
            <PartyPodium {rows} {selfId} {nameOf} testid="trivia-podium" />
          {/if}
          {#if mine !== null}
            <dl class="stats" data-testid="trivia-stats">
              <div><dt>Score</dt><dd>{mine.score}</dd></div>
              <div><dt>Taux de réussite</dt><dd>{successRate(mine.correct, asked)}</dd></div>
              <div><dt>Bonnes réponses</dt><dd>{mine.correct} / {asked}</dd></div>
              <div><dt>Meilleure série</dt><dd>{mine.bestStreak}</dd></div>
            </dl>
          {/if}
          {#if hosting}
            <div class="controls">
              <button type="button" class="button-primary ui-compact" disabled={!online} data-testid="trivia-rematch" onclick={() => send({ type: "rematch" })}>
                <Icon name="replay" size={14} /> {board.solo ? "Rejouer" : "Revanche"}
              </button>
              {#if board.review.enabled && board.review.count > 0}
                <button type="button" class="button-quiet ui-compact" disabled={!online} data-testid="trivia-review-start" onclick={() => send({ type: "review" })}>
                  Réviser les {board.review.count} erreur{board.review.count > 1 ? "s" : ""}
                </button>
              {/if}
              <button type="button" class="button-quiet ui-compact" disabled={!online} data-testid="trivia-lobby-back" onclick={() => send({ type: "lobby" })}>
                Retour aux réglages
              </button>
            </div>
          {/if}
        </section>
      {/if}
    {/if}
  {/if}
</div>

<style>
  .room {
    display: flex;
    flex-direction: column;
    gap: 10px;
    width: 100%;
    height: 100%;
    min-width: 0;
    min-height: 0;
    padding: 12px;
    overflow: auto;
    box-sizing: border-box;
  }
  .compact {
    gap: 6px;
    padding: 6px;
  }
  .state {
    margin: auto;
  }
  .banner {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0;
  }
  .bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .where,
  .meta {
    display: inline-flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .count,
  .score,
  .timer {
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-sm);
    font-variant-numeric: tabular-nums;
  }
  .score {
    color: var(--rcord-text-strong);
    font-weight: var(--rcord-font-weight-semibold);
  }
  .timer {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    min-width: 5ch;
  }
  .timer.low {
    color: var(--rcord-text-danger);
    font-weight: var(--rcord-font-weight-semibold);
  }
  .progress {
    height: 4px;
    overflow: hidden;
    border-radius: var(--rcord-radius-pill);
    background-color: var(--rcord-surface-inset);
  }
  .progress span {
    display: block;
    height: 100%;
    background-color: var(--rcord-accent);
    transition: width 250ms linear;
  }
  .question {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .question h3,
  .standings h3 {
    margin: 0;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-xl);
    line-height: var(--rcord-line-height-tight);
    overflow-wrap: anywhere;
  }
  .compact .question h3 {
    font-size: var(--rcord-font-size-md);
  }
  .tiles {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 8px;
  }
  .tile {
    position: relative;
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 56px;
    padding: 10px 12px;
    overflow: hidden;
    border: 2px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-md);
    color: var(--rcord-text-strong);
    background-color: var(--rcord-surface-raised);
    font: inherit;
    text-align: start;
    cursor: pointer;
    transition:
      border-color var(--rcord-motion-fast) var(--rcord-ease),
      background-color var(--rcord-motion-fast) var(--rcord-ease);
  }
  .tile:hover:not(:disabled) {
    border-color: var(--rcord-border-strong);
  }
  .tile:focus-visible {
    outline: 2px solid var(--rcord-focus-ring);
    outline-offset: 2px;
  }
  .tile:disabled {
    cursor: default;
  }
  .letter {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 28px;
    height: 28px;
    border-radius: var(--rcord-radius-sm);
    color: var(--rcord-text-on-accent);
    font-weight: var(--rcord-font-weight-bold);
  }
  .tone0 .letter {
    background-color: var(--rcord-accent);
  }
  .tone1 .letter {
    background-color: var(--rcord-coral);
  }
  .tone2 .letter {
    background-color: var(--rcord-emerald);
  }
  .tone3 .letter {
    background-color: var(--rcord-amber);
  }
  .label {
    position: relative;
    z-index: 1;
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .share {
    position: relative;
    z-index: 1;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-sm);
    font-variant-numeric: tabular-nums;
  }
  .bar-fill {
    position: absolute;
    inset: 0 auto 0 0;
    background-color: var(--rcord-bg-accent-faint);
  }
  .tile.locked {
    border-color: var(--rcord-accent);
    background-color: var(--rcord-bg-accent-soft);
  }
  .tile.right {
    border-color: var(--rcord-success);
    background-color: var(--rcord-bg-success-soft);
  }
  .tile.wrong {
    border-color: var(--rcord-danger);
    background-color: var(--rcord-bg-danger-soft);
  }
  .tile.dim {
    border-color: var(--rcord-border-faint);
  }
  .tile.dim .label {
    color: var(--rcord-text-muted);
  }
  .status,
  .verdict,
  .explanation,
  .source {
    margin: 0;
  }
  .reveal {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 10px 12px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-md);
  }
  .verdict {
    color: var(--rcord-text-danger);
    font-weight: var(--rcord-font-weight-semibold);
  }
  .verdict.good {
    color: var(--rcord-text-success);
  }
  .explanation {
    color: var(--rcord-text-normal);
  }
  .source {
    overflow-wrap: anywhere;
  }
  .standings {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .standings ol {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .standings li {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    padding: 6px 10px;
    border-radius: var(--rcord-radius-sm);
    background-color: var(--rcord-surface-raised);
  }
  .standings li.self {
    background-color: var(--rcord-bg-accent-faint);
  }
  .rank {
    width: 3ch;
    color: var(--rcord-text-muted);
    font-variant-numeric: tabular-nums;
  }
  .who {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    color: var(--rcord-text-strong);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .gain {
    color: var(--rcord-text-success);
    font-variant-numeric: tabular-nums;
  }
  .total {
    min-width: 5ch;
    color: var(--rcord-text-strong);
    font-weight: var(--rcord-font-weight-semibold);
    font-variant-numeric: tabular-nums;
    text-align: end;
  }
  .controls {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  .over {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .stats {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(140px, 1fr));
    gap: 8px;
    margin: 0;
  }
  .stats div {
    padding: 8px 10px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-md);
  }
  .stats dt {
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
  }
  .stats dd {
    margin: 0;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-lg);
    font-weight: var(--rcord-font-weight-semibold);
    font-variant-numeric: tabular-nums;
  }
  @media (max-width: 599px) {
    .tiles {
      grid-template-columns: minmax(0, 1fr);
    }
  }
</style>
