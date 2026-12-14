<script lang="ts">
  import { onMount } from "svelte";
  import { ApiError, UnreachableError } from "../../../lib/api";
  import type { Id } from "../../../lib/api";
  import { findUci, fromFen, play, san as sanOf, toFen } from "../../../lib/games/chessRules";
  import {
    CLASS_META,
    CHESS_EXERCISE_STREAK,
    exerciseDueText,
    frenchSan,
    judge,
    moveLabel,
    retally,
  } from "../../../lib/games/chessReviewView";
  import { dismissExercise, listExercises, recordAttempt } from "../../../lib/games/chessReviewApi";
  import type { Exercise, ExerciseList } from "../../../lib/games/chessReviewApi";
  import { pieceKindName, squareIndex } from "../../../lib/games/chessView";
  import { chessSound, playGameSound } from "../../../lib/games/gameSounds";
  import { describe } from "../../../lib/store";
  import Icon from "../../Icon.svelte";
  import ClassBadge from "./ClassBadge.svelte";
  import ReviewBoard from "./ReviewBoard.svelte";
  import type { BoardArrow } from "./ReviewBoard.svelte";

  type Props = { onopen: (resultId: Id, ply: number) => void };
  type Filter = "due" | "all" | "mastered";
  type Practice = {
    exercise: Exercise;
    hint: 0 | 1 | 2;
    wrong: string | null;
    misses: number;
    done: "solved" | "skipped" | null;
    after: string | null;
    saving: boolean;
  };

  let { onopen }: Props = $props();

  let list = $state<ExerciseList | null>(null);
  let loading = $state(true);
  let failure = $state<string | null>(null);
  let filter = $state<Filter>("due");
  let practice = $state<Practice | null>(null);
  let removing = $state<string | null>(null);
  let note = $state<string | null>(null);

  const shown = $derived.by(() => {
    const entries = list?.exercises ?? [];
    const now = list?.now ?? 0;
    if (filter === "due") {
      return entries.filter((entry) => !entry.mastered && entry.dueAt <= now);
    }
    if (filter === "mastered") {
      return entries.filter((entry) => entry.mastered);
    }
    return entries;
  });
  const firstDue = $derived((list?.exercises ?? []).find((entry) => !entry.mastered && entry.dueAt <= (list?.now ?? 0)));
  const arrows = $derived.by((): BoardArrow[] => {
    if (practice === null) {
      return [];
    }
    const found: BoardArrow[] = [];
    const best = practice.exercise.lines[0]?.uci[0];
    if (best !== undefined && (practice.hint === 2 || practice.done !== null)) {
      const from = squareIndex(best.slice(0, 2));
      const to = squareIndex(best.slice(2, 4));
      if (from !== null && to !== null) {
        found.push({ from, to, tone: "best" });
      }
    }
    if (practice.wrong !== null && practice.done === null) {
      const from = squareIndex(practice.wrong.slice(0, 2));
      const to = squareIndex(practice.wrong.slice(2, 4));
      if (from !== null && to !== null) {
        found.push({ from, to, tone: "wrong" });
      }
    }
    return found;
  });
  const spotlight = $derived.by(() => {
    const best = practice?.exercise.lines[0]?.uci[0];
    return practice === null || practice.hint < 1 || practice.done !== null || best === undefined ? null : squareIndex(best.slice(0, 2));
  });

  function failureOf(value: unknown): string {
    if (value instanceof UnreachableError) {
      return "Exercices indisponibles hors ligne : reconnectez-vous puis réessayez.";
    }
    if (value instanceof ApiError && value.status === 404) {
      return "Cet exercice n'existe plus.";
    }
    return describe(value);
  }

  async function refresh(): Promise<void> {
    loading = list === null;
    try {
      list = await listExercises();
      failure = null;
    } catch (value) {
      failure = failureOf(value);
    } finally {
      loading = false;
    }
  }

  onMount(() => {
    void refresh();
    const onVisible = (): void => {
      if (document.visibilityState === "visible" && practice === null) {
        void refresh();
      }
    };
    document.addEventListener("visibilitychange", onVisible);
    return () => document.removeEventListener("visibilitychange", onVisible);
  });

  function keyOf(exercise: Exercise): string {
    return `${exercise.resultId}-${exercise.ply}`;
  }

  function begin(exercise: Exercise): void {
    note = null;
    practice = { exercise, hint: 0, wrong: null, misses: 0, done: null, after: null, saving: false };
  }

  function nextDue(): Exercise | undefined {
    const now = list?.now ?? 0;
    const current = practice === null ? null : keyOf(practice.exercise);
    return (list?.exercises ?? []).find((entry) => !entry.mastered && entry.dueAt <= now && keyOf(entry) !== current);
  }

  function replace(updated: Exercise): void {
    if (list === null) {
      return;
    }
    const before = list.exercises.find((entry) => keyOf(entry) === keyOf(updated)) ?? null;
    const exercises = list.exercises.map((entry) => (keyOf(entry) === keyOf(updated) ? updated : entry));
    list = { ...list, ...retally(list, list.now, before, updated), exercises };
  }

  async function finish(solved: boolean): Promise<void> {
    if (practice === null || practice.saving) {
      return;
    }
    const run = practice;
    const hinted = run.hint > 0 || run.misses > 0;
    practice = { ...run, saving: true, done: solved ? "solved" : "skipped" };
    try {
      const updated = await recordAttempt(run.exercise.resultId, run.exercise.ply, solved, hinted);
      if (updated !== null) {
        replace(updated);
        if (practice !== null) {
          practice = { ...practice, exercise: updated, saving: false };
        }
      }
      note = solved
        ? hinted
          ? "Résolu avec de l'aide : cet exercice reviendra demain."
          : updated?.mastered
            ? "Exercice maîtrisé : il ne reviendra plus dans vos exercices à faire."
            : `Résolu du premier coup : ${exerciseDueText(updated?.dueAt ?? 0, list?.now ?? 0).toLowerCase()}.`
        : "Exercice passé : il reste à faire.";
    } catch (value) {
      if (practice !== null) {
        practice = { ...practice, saving: false };
      }
      note = failureOf(value);
    }
  }

  function onMove(uci: string): void {
    if (practice === null || practice.done !== null) {
      return;
    }
    const verdict = judge(uci, practice.exercise.lines, practice.exercise.side);
    const position = fromFen(practice.exercise.fen);
    const move = position === null ? null : findUci(position, uci);
    if (verdict === "wrong" || position === null || move === null) {
      playGameSound("chess.illegal");
      practice = { ...practice, wrong: uci, misses: practice.misses + 1 };
      return;
    }
    playGameSound(chessSound(sanOf(position, move)));
    practice = { ...practice, wrong: null, after: toFen(play(position, move)) };
    void finish(true);
  }

  async function remove(exercise: Exercise): Promise<void> {
    const key = keyOf(exercise);
    if (removing !== key) {
      removing = key;
      return;
    }
    removing = null;
    try {
      await dismissExercise(exercise.resultId, exercise.ply);
      if (list !== null) {
        const before = list.exercises.find((entry) => keyOf(entry) === key) ?? null;
        const exercises = list.exercises.filter((entry) => keyOf(entry) !== key);
        list = { ...list, ...retally(list, list.now, before, null), exercises };
      }
      note = "Exercice retiré.";
    } catch (value) {
      note = failureOf(value);
    }
  }
</script>

<div class="exercises" data-testid="chess-exercises">
  {#if loading}
    <div class="state" role="status" data-testid="exercises-loading">
      <span class="spinner" aria-hidden="true"></span>
      <p>Chargement de vos exercices…</p>
    </div>
  {:else if failure !== null && list === null}
    <div class="state" role="alert" data-testid="exercises-error">
      <Icon name="alert" size={22} />
      <p>{failure}</p>
      <button type="button" class="button-primary ui-compact" onclick={() => void refresh()}>Réessayer</button>
    </div>
  {:else if practice !== null}
    {@const exercise = practice.exercise}
    {@const best = exercise.lines[0]}
    {@const piece = spotlight === null ? null : (fromFen(exercise.fen)?.squares[spotlight] ?? null)}
    <div class="practice" data-testid="exercise-practice" data-done={practice.done ?? ""}>
      <div class="practice-board">
        <ReviewBoard
          fen={practice.after ?? exercise.fen}
          flipped={exercise.side === "black"}
          last={null}
          badge={null}
          {arrows}
          {spotlight}
          interactive={practice.done === null}
          label={`Exercice : trait aux ${exercise.side === "white" ? "Blancs" : "Noirs"}, trouvez le meilleur coup`}
          onmove={onMove}
        />
      </div>
      <div class="practice-side">
        <p class="title">
          <ClassBadge cls={exercise.cls} size="md" />
          Trait aux {exercise.side === "white" ? "Blancs" : "Noirs"} : trouvez le meilleur coup
        </p>
        <p class="text">
          Contre {exercise.opponent}, vous aviez joué {moveLabel(exercise.moveNumber, exercise.side, exercise.playedSan)},
          classé « {CLASS_META[exercise.cls].label} ».
        </p>
        {#if practice.done === null && practice.wrong !== null}
          <p class="feedback bad" role="status" data-testid="exercise-feedback">Presque, réessayez.</p>
        {/if}
        {#if practice.done === "solved"}
          <p class="feedback good" role="status" data-testid="exercise-feedback">Bravo, c'est le bon coup !</p>
        {/if}
        {#if practice.done === null && practice.hint === 1 && piece !== null}
          <p class="text" data-testid="exercise-hint">Indice : jouez votre {pieceKindName(piece.kind)}.</p>
        {/if}
        {#if best !== undefined && (practice.hint === 2 || practice.done !== null)}
          <p class="text" data-testid="exercise-solution">
            Solution : <strong>{best.san.slice(0, 4).map(frenchSan).join(" ")}</strong>
          </p>
        {/if}
        <p class="streak" role="img" aria-label={`Série de réussites : ${Math.min(exercise.streak, CHESS_EXERCISE_STREAK)} sur ${CHESS_EXERCISE_STREAK}`}>
          {#each Array.from({ length: CHESS_EXERCISE_STREAK }, (_, position) => position) as position (position)}
            <span class="dot" class:on={position < exercise.streak} aria-hidden="true"></span>
          {/each}
        </p>
        <div class="actions">
          {#if practice.done === null}
            <button type="button" class="button-quiet ui-compact" data-testid="exercise-hint-button" disabled={practice.hint === 2} onclick={() => {
              if (practice !== null) {
                practice = { ...practice, hint: practice.hint === 0 ? 1 : 2 };
              }
            }}>
              <Icon name="help" size={14} />
              {practice.hint === 0 ? "Indice" : "Voir la solution"}
            </button>
            <button type="button" class="button-quiet ui-compact" data-testid="exercise-skip" disabled={practice.saving} onclick={() => void finish(false)}>Passer</button>
          {:else}
            {@const following = nextDue()}
            {#if following !== undefined}
              <button type="button" class="button-primary ui-compact" data-testid="exercise-next" disabled={practice.saving} onclick={() => begin(following)}>Exercice suivant</button>
            {/if}
          {/if}
          <button type="button" class="button-quiet ui-compact" data-testid="exercise-open-review" onclick={() => onopen(exercise.resultId, exercise.ply)}>Voir dans le bilan</button>
          <button type="button" class="button-quiet ui-compact" data-testid="exercise-list" onclick={() => {
            practice = null;
            void refresh();
          }}>Retour à la liste</button>
        </div>
        {#if note !== null}
          <p class="ui-hint" role="status" data-testid="exercise-note">{note}</p>
        {/if}
      </div>
    </div>
  {:else if list !== null}
    <div class="intro">
      <p class="lead">
        Vos erreurs, occasions manquées et gaffes des parties analysées deviennent des exercices. Chaque réussite espace la prochaine révision
        (1, 3, 7 puis 21 jours) ; un échec la ramène aussitôt.
      </p>
      <p class="stats" data-testid="exercises-stats">
        <strong>{list.due}</strong> à faire · {list.total} au total · {list.mastered} maîtrisé{list.mastered > 1 ? "s" : ""}
      </p>
      <div class="actions">
        {#if firstDue !== undefined}
          {@const first = firstDue}
          <button type="button" class="button-primary ui-compact" data-testid="exercises-start" onclick={() => begin(first)}>
            <Icon name="play" size={14} /> Commencer ({list.due})
          </button>
        {/if}
        <div class="filters" role="group" aria-label="Filtrer les exercices">
          <button type="button" class="ui-tab" aria-pressed={filter === "due"} data-testid="exercises-filter-due" onclick={() => (filter = "due")}>À faire</button>
          <button type="button" class="ui-tab" aria-pressed={filter === "all"} data-testid="exercises-filter-all" onclick={() => (filter = "all")}>Tous</button>
          <button type="button" class="ui-tab" aria-pressed={filter === "mastered"} data-testid="exercises-filter-mastered" onclick={() => (filter = "mastered")}>Maîtrisés</button>
        </div>
      </div>
    </div>
    {#if list.total === 0}
      <p class="ui-empty" data-testid="exercises-empty">
        Aucun exercice pour l'instant : ouvrez le bilan d'une de vos parties analysées, vos erreurs y deviendront des exercices.
      </p>
    {:else if shown.length === 0}
      <p class="ui-empty" data-testid="exercises-filter-empty">
        {filter === "due" ? "Rien à faire aujourd'hui : revenez demain pour la prochaine révision." : "Aucun exercice maîtrisé pour l'instant."}
      </p>
    {:else}
      <ul class="list" aria-label="Exercices" data-testid="exercises-list">
        {#each shown as exercise (keyOf(exercise))}
          <li class="item" data-testid="exercise-item" data-class={exercise.cls}>
            <ClassBadge cls={exercise.cls} size="md" />
            <div class="item-text">
              <p class="item-title">{moveLabel(exercise.moveNumber, exercise.side, exercise.playedSan)} contre {exercise.opponent}</p>
              <p class="item-meta">
                {exercise.mastered ? "Maîtrisé" : exerciseDueText(exercise.dueAt, list.now)}
                · {exercise.successes} réussite{exercise.successes > 1 ? "s" : ""} sur {exercise.attempts} essai{exercise.attempts > 1 ? "s" : ""}
                {#if exercise.opening !== null}
                  · {exercise.opening}
                {/if}
              </p>
            </div>
            <div class="item-actions">
              <button type="button" class="button-quiet ui-compact" data-testid="exercise-train" onclick={() => begin(exercise)}>S'entraîner</button>
              <button
                type="button"
                class="button-quiet ui-compact"
                class:danger={removing === keyOf(exercise)}
                data-testid="exercise-remove"
                onclick={() => void remove(exercise)}
              >
                {removing === keyOf(exercise) ? "Confirmer le retrait" : "Retirer"}
              </button>
            </div>
          </li>
        {/each}
      </ul>
      {#if list.exercises.length < list.total}
        <p class="ui-hint" data-testid="exercises-capped">{list.exercises.length} exercice{list.exercises.length > 1 ? "s" : ""} affiché{list.exercises.length > 1 ? "s" : ""} sur {list.total}, les plus urgents d'abord.</p>
      {/if}
    {/if}
    {#if note !== null}
      <p class="ui-hint" role="status" data-testid="exercise-note">{note}</p>
    {/if}
    {#if failure !== null}
      <p class="ui-hint" role="alert">{failure}</p>
    {/if}
  {/if}
</div>

<style>
  .exercises {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 12px;
    min-height: 0;
    padding: 16px;
    overflow-y: auto;
  }
  p {
    margin: 0;
  }
  .state {
    display: flex;
    flex: 1;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 12px;
    color: var(--rcord-text-normal);
    text-align: center;
  }
  .spinner {
    width: 28px;
    height: 28px;
    border: 3px solid var(--rcord-border-subtle);
    border-top-color: var(--rcord-text-accent);
    border-radius: 50%;
    animation: spin 0.8s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
  .intro {
    display: flex;
    flex-direction: column;
    gap: 8px;
    width: 100%;
    max-width: 820px;
    margin-inline: auto;
  }
  .lead {
    color: var(--rcord-text-normal);
    font-size: var(--rcord-font-size-sm);
    line-height: 1.5;
  }
  .stats {
    color: var(--rcord-text-muted);
    font-variant-numeric: tabular-nums;
  }
  .stats strong {
    color: var(--rcord-text-strong);
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  .filters {
    display: flex;
    gap: 2px;
  }
  .list {
    display: flex;
    flex-direction: column;
    gap: 6px;
    width: 100%;
    max-width: 820px;
    margin: 0 auto;
    padding: 0;
    list-style: none;
  }
  .item {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 10px 12px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-surface-raised);
  }
  .item-text {
    flex: 1;
    min-width: 0;
  }
  .item-title {
    color: var(--rcord-text-strong);
    font-weight: 600;
  }
  .item-meta {
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
    font-variant-numeric: tabular-nums;
  }
  .item-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .danger {
    color: var(--rcord-text-danger);
  }
  .practice {
    display: grid;
    grid-template-columns: minmax(0, min(100%, 100dvh - 180px)) minmax(280px, 380px);
    gap: 20px;
    align-items: start;
  }
  .practice-board {
    min-width: 0;
  }
  .practice-side {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .title {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--rcord-text-strong);
    font-weight: 700;
  }
  .text {
    color: var(--rcord-text-normal);
    font-size: var(--rcord-font-size-sm);
    line-height: 1.45;
  }
  .feedback {
    padding: 6px 10px;
    border-radius: var(--rcord-radius-sm);
    color: var(--rcord-text-strong);
    font-weight: 600;
  }
  .feedback.good {
    background-color: var(--rcord-bg-success-soft);
  }
  .feedback.bad {
    background-color: var(--rcord-bg-warning-soft);
  }
  .streak {
    display: flex;
    gap: 4px;
  }
  .dot {
    width: 10px;
    height: 10px;
    border: 1px solid var(--rcord-text-muted);
    border-radius: 50%;
  }
  .dot.on {
    border-color: var(--rcord-text-success);
    background-color: var(--rcord-text-success);
  }
  @media (max-width: 767px) {
    .exercises {
      padding: 8px;
    }
    .practice {
      grid-template-columns: minmax(0, 1fr);
    }
    .item {
      flex-wrap: wrap;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .spinner {
      animation-duration: 2s;
    }
  }
</style>
