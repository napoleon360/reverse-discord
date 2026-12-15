<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { get } from "svelte/store";
  import { focusTrap } from "../../../lib/a11y";
  import { chessReview } from "../../../lib/activityState";
  import type { ChessReviewTarget } from "../../../lib/activityState";
  import { ApiError, UnreachableError, channelPermissions, sendDmMessage, sendMessage } from "../../../lib/api";
  import type { Id } from "../../../lib/api";
  import { saveBlob } from "../../../lib/download";
  import { chessPrefs } from "../../../lib/games/chessPrefs";
  import { findUci, fromFen, play, san as sanOf, toFen } from "../../../lib/games/chessRules";
  import {
    CLASS_META,
    MOTIF_LABELS,
    REVIEW_SPEEDS,
    claimReview,
    classIndices,
    copyPgnText,
    evalAt,
    evalText,
    failureText,
    frenchSan,
    moveLabel,
    nextHint,
    nextIndexOf,
    parseProgress,
    progressShare,
    progressText,
    readArrowPrefs,
    readReviewSpeed,
    releaseReview,
    retryFeedback,
    retryLines,
    retryable,
    reviewKey,
    reviewLink,
    reviewPgnName,
    startRetry,
    speedDelay,
    stepIndex,
    storeArrowPrefs,
    storeReviewSpeed,
    tourLabel,
    tryMove,
    winsOf,
  } from "../../../lib/games/chessReviewView";
  import type { ArrowPrefs, MoveClass, Progress, Report, Retry, ReviewSide, ReviewSpeed } from "../../../lib/games/chessReviewView";
  import { annotatedPgn, launchReview, readReview, resultFacts, reviewStatus } from "../../../lib/games/chessReviewApi";
  import type { ResultFacts } from "../../../lib/games/chessReviewApi";
  import { DEEP_JOINED, cutNotice, deepFailed, deepOffered, deepRefusal, deepRunning } from "../../../lib/games/deepReview";
  import { captures, parseFen, pieceKindName, squareIndex } from "../../../lib/games/chessView";
  import type { PieceKind } from "../../../lib/games/chessView";
  import { chessSound, playGameSound, preloadGame } from "../../../lib/games/gameSounds";
  import { onDispatch } from "../../../lib/panels";
  import { SEND_MESSAGES } from "../../../lib/permissions";
  import { CODE_FAILURES, app, describe } from "../../../lib/store";
  import Icon from "../../Icon.svelte";
  import ChessPiece from "../ChessPiece.svelte";
  import ChessExercises from "./ChessExercises.svelte";
  import ClassBadge from "./ClassBadge.svelte";
  import EvalBar from "./EvalBar.svelte";
  import EvalCurve from "./EvalCurve.svelte";
  import ReviewBoard from "./ReviewBoard.svelte";
  import type { BoardArrow } from "./ReviewBoard.svelte";
  import ReviewMoves from "./ReviewMoves.svelte";
  import ReviewSummary from "./ReviewSummary.svelte";

  type Props = { target: ChessReviewTarget; onclose: () => void };
  type VarMove = { san: string; uci: string; fen: string };
  type Variation = { kind: "line" | "explore"; baseFen: string; moves: VarMove[]; step: number; title: string };
  type Trial = { index: number; state: Retry; fen: string; after: string | null; wrong: string | null };
  type Failure = { text: string; action: "load" | "launch" | null };

  let { target, onclose }: Props = $props();

  const titleId = $props.id();
  const POLL_MS = 10_000;
  const STATUS_RETRIES = 3;
  const PERSONAL_QUEUE_FULL = "Vous avez déjà 4 bilans en attente ou en cours : attendez qu'un de vos bilans se termine, puis relancez celui-ci.";

  const VIEW_KEY = "rcord.chess.review.view";
  const owned = claimReview(() => sessionStorage, get(app).user?.id ?? null);

  function rememberedView(): "review" | "exercises" {
    try {
      return sessionStorage.getItem(VIEW_KEY) === "exercises" ? "exercises" : "review";
    } catch {
      return "review";
    }
  }

  let view = $state<"review" | "exercises">(untrack(() => (target.kind === "exercises" ? "exercises" : rememberedView())));
  let seenKind = untrack(() => target.kind);
  let phase = $state<"loading" | "waiting" | "ready" | "error">("loading");
  let report = $state<Report | null>(null);
  let progress = $state<Progress | null>(null);
  let facts = $state<ResultFacts | null>(null);
  let failure = $state<Failure | null>(null);
  let index = $state(-1);
  let flipped = $state(false);
  let playing = $state(false);
  let variation = $state<Variation | null>(null);
  let trial = $state<Trial | null>(null);
  let tour = $state<number | null>(null);
  let tab = $state<"summary" | "moves">("summary");
  let arrowPrefs = $state<ArrowPrefs>(readArrowPrefs());
  let speed = $state<ReviewSpeed>(readReviewSpeed());
  let note = $state<string | null>(null);
  let share = $state<"idle" | "checking" | "confirm" | "sending" | "sent">("idle");
  let pgnCache: { id: Id; text: string } | null = null;
  let dialog = $state<HTMLDivElement | null>(null);
  let loadToken = 0;

  const resultId = $derived(target.kind === "review" ? target.resultId : null);
  const targetKind = $derived(target.kind);
  const plies = $derived(report?.plies ?? []);
  const analysed = $derived(report !== null && report.analyzedPlies > 0);
  const deepActive = $derived(deepRunning(progress));
  const cut = $derived(report === null ? null : cutNotice(report));
  let deepNote = $state<string | null>(null);
  let deepBusy = $state(false);
  const wins = $derived(report === null ? [] : winsOf(report));
  const moments = $derived([...(report?.keyMoments ?? [])].sort((left, right) => left.ply - right.ply));
  const current = $derived(plies[index]);

  const fen = $derived.by(() => {
    if (trial !== null) {
      return trial.after ?? trial.fen;
    }
    if (variation !== null) {
      return variation.step < 0 ? variation.baseFen : (variation.moves[variation.step]?.fen ?? variation.baseFen);
    }
    if (report === null) {
      return "";
    }
    return index < 0 ? report.startFen : (current?.fen ?? report.startFen);
  });
  const shownEval = $derived(trial === null && variation === null && report !== null ? evalAt(report, index) : null);
  const material = $derived(fen === "" ? null : captures(parseFen(fen).squares));
  const lastMove = $derived.by(() => {
    if (trial !== null) {
      return null;
    }
    const uci = variation !== null ? (variation.moves[variation.step]?.uci ?? null) : (current?.uci ?? null);
    return uci === null ? null : squaresOf(uci);
  });
  const badge = $derived.by(() => {
    if (trial !== null || variation !== null || current === undefined || current.cls === null) {
      return null;
    }
    const squares = squaresOf(current.uci);
    return squares === null ? null : { square: squares.to, cls: current.cls };
  });
  const arrows = $derived.by((): BoardArrow[] => {
    const list: BoardArrow[] = [];
    const push = (uci: string | undefined, tone: BoardArrow["tone"]): void => {
      const squares = uci === undefined ? null : squaresOf(uci);
      if (squares !== null && !list.some((arrow) => arrow.from === squares.from && arrow.to === squares.to)) {
        list.push({ ...squares, tone });
      }
    };
    if (trial !== null) {
      const ply = plies[trial.index];
      if (ply !== undefined && (trial.state.hint === 2 || trial.state.solved)) {
        push(ply.best?.uci[0], "best");
      }
      if (trial.wrong !== null && !trial.state.solved) {
        push(trial.wrong, "wrong");
      }
      return list;
    }
    if (variation !== null) {
      if (variation.kind === "line") {
        push(variation.moves[variation.step + 1]?.uci, "best");
      }
      return list;
    }
    if (current !== undefined) {
      const best = current.best?.uci[0];
      if (arrowPrefs.best && best !== undefined && best !== current.uci) {
        push(best, "best");
      }
      if (arrowPrefs.played) {
        push(current.uci, "played");
      }
    }
    if (arrowPrefs.threat) {
      push(plies[index + 1]?.best?.uci[0], "threat");
    }
    return list;
  });
  const spotlight = $derived.by(() => {
    if (trial === null || trial.state.hint < 1 || trial.state.solved) {
      return null;
    }
    const best = plies[trial.index]?.best?.uci[0];
    return best === undefined ? null : squareIndex(best.slice(0, 2));
  });
  const boardLabel = $derived.by(() => {
    if (trial !== null) {
      const ply = plies[trial.index];
      return ply === undefined ? "Échiquier" : `Réessayez le coup ${moveLabel(ply.moveNumber, ply.side, ply.san)} : trouvez un meilleur coup pour les ${ply.side === "white" ? "Blancs" : "Noirs"}`;
    }
    if (variation !== null) {
      const move = variation.moves[variation.step];
      return move === undefined ? `${variation.title}, position de départ` : `${variation.title}, après ${frenchSan(move.san)}`;
    }
    return current === undefined ? "Échiquier, position de départ" : `Échiquier, position après ${moveLabel(current.moveNumber, current.side, current.san)}`;
  });
  const shareable = $derived(
    facts !== null &&
      facts.channelId !== null &&
      (facts.guildId !== null || $app.dms.find((dm) => dm.id === facts?.channelId)?.is_encrypted !== true),
  );
  const players = $derived.by(() => {
    const top: ReviewSide = flipped ? "white" : "black";
    const bottom: ReviewSide = flipped ? "black" : "white";
    return { top, bottom };
  });

  function squaresOf(uci: string): { from: number; to: number } | null {
    const from = squareIndex(uci.slice(0, 2));
    const to = squareIndex(uci.slice(2, 4));
    return from === null || to === null ? null : { from, to };
  }

  function fenBefore(at: number): string {
    if (report === null) {
      return "";
    }
    return at <= 0 ? report.startFen : (plies[at - 1]?.fen ?? report.startFen);
  }

  function explain(failureValue: unknown): Failure {
    if (failureValue instanceof UnreachableError) {
      return { text: "Bilan indisponible hors ligne : reconnectez-vous puis réessayez.", action: "load" };
    }
    if (failureValue instanceof ApiError) {
      if (failureValue.status === 403) {
        return { text: "Ce bilan ne vous est pas accessible : seuls les joueurs et les membres du salon de la partie peuvent l'ouvrir.", action: null };
      }
      if (failureValue.status === 503) {
        return { text: "Le serveur redémarre : réessayez dans un instant.", action: "load" };
      }
      if (failureValue.code === 40145) {
        return { text: CODE_FAILURES[40145] ?? describe(failureValue), action: "launch" };
      }
      if (failureValue.code === 40146) {
        return { text: PERSONAL_QUEUE_FULL, action: "launch" };
      }
      if (failureValue.code === 40144) {
        return { text: CODE_FAILURES[40144] ?? describe(failureValue), action: null };
      }
      if (failureValue.status === 429) {
        return { text: describe(failureValue), action: "load" };
      }
    }
    return { text: describe(failureValue), action: "load" };
  }

  function settle(next: Progress | null, found: Report | null): void {
    progress = next;
    if (found !== null) {
      const fresh = report === null;
      report = found;
      phase = "ready";
      failure = null;
      if (fresh) {
        const wanted = target.kind === "review" ? target.ply : null;
        index = wanted !== null && wanted >= 1 ? Math.min(found.plies.length - 1, wanted - 1) : -1;
        tab = wanted !== null && wanted >= 1 ? "moves" : "summary";
      }
      return;
    }
    if (next === null) {
      return;
    }
    if (next.status === "queued" || next.status === "running") {
      phase = "waiting";
    } else if (next.status === "failed") {
      phase = "error";
      failure = { text: failureText(next), action: "launch" };
    } else if (next.status === "engine_unavailable") {
      phase = "error";
      failure = { text: "Stockfish n'est pas installé sur ce serveur : le bilan n'a pas pu être préparé.", action: null };
    }
  }

  async function load(id: Id, launch: boolean): Promise<void> {
    const token = ++loadToken;
    if (report === null) {
      phase = "loading";
    }
    failure = null;
    try {
      const [state, found] = await Promise.all([
        readReview(id),
        facts !== null ? Promise.resolve(facts) : resultFacts(id).catch(() => null),
      ]);
      if (token !== loadToken) {
        return;
      }
      facts = found;
      if (state.report === null && launch && (state.progress === null || state.progress.status === "failed")) {
        const started = await launchReview(id, "quick");
        if (token !== loadToken) {
          return;
        }
        if (started?.status === "ready") {
          const again = await readReview(id);
          if (token === loadToken) {
            settle(again.progress, again.report);
          }
          return;
        }
        settle(started, null);
        return;
      }
      settle(state.progress, state.report);
      if (state.report === null && state.progress === null) {
        phase = "error";
        failure = { text: "Le bilan de cette partie n'a pas encore été demandé.", action: "launch" };
      }
    } catch (failureValue) {
      if (token !== loadToken) {
        return;
      }
      if (report === null) {
        phase = "error";
        failure = explain(failureValue);
      } else {
        note = explain(failureValue).text;
      }
    }
  }

  async function launchDeep(): Promise<void> {
    const id = resultId;
    if (id === null || deepBusy) {
      return;
    }
    deepBusy = true;
    deepNote = null;
    try {
      const started = await launchReview(id, "deep");
      if (id !== resultId) {
        return;
      }
      if (started !== null) {
        progress = started;
        if (started.profile !== "deep") {
          deepNote = DEEP_JOINED;
        } else if (started.status === "ready") {
          void load(id, false);
        }
      }
    } catch (failureValue) {
      if (id !== resultId) {
        return;
      }
      deepNote =
        deepRefusal({
          code: failureValue instanceof ApiError ? (failureValue.code ?? undefined) : undefined,
          status: failureValue instanceof ApiError ? failureValue.status : undefined,
          offline: failureValue instanceof UnreachableError,
        }) ?? describe(failureValue);
    } finally {
      deepBusy = false;
    }
  }

  function retryLoad(): void {
    if (resultId === null || failure === null) {
      return;
    }
    void load(resultId, failure.action === "launch");
  }

  function reset(): void {
    report = null;
    progress = null;
    facts = null;
    failure = null;
    index = -1;
    variation = null;
    trial = null;
    tour = null;
    playing = false;
    note = null;
    share = "idle";
    pgnCache = null;
  }

  $effect(() => {
    const kind = targetKind;
    if (kind !== seenKind) {
      seenKind = kind;
      showView(kind === "exercises" ? "exercises" : "review");
    }
  });

  function showView(next: "review" | "exercises"): void {
    view = next;
    if (next !== "exercises" || targetKind !== "review") {
      forgetView();
      return;
    }
    try {
      sessionStorage.setItem(VIEW_KEY, next);
    } catch {
      return;
    }
  }

  function forgetView(): void {
    try {
      sessionStorage.removeItem(VIEW_KEY);
    } catch {
      return;
    }
  }

  function close(): void {
    showView("review");
    onclose();
  }

  $effect(() => {
    if (phase !== "ready" || resultId === null) {
      return;
    }
    const id = resultId;
    const ply = index + 1;
    untrack(() => {
      chessReview.update((open) => (open?.kind === "review" && open.resultId === id && open.ply !== ply ? { ...open, ply } : open));
    });
  });

  $effect(() => {
    const id = resultId;
    if (id === null || !owned) {
      return;
    }
    untrack(() => {
      reset();
      void load(id, true);
    });
  });

  $effect(() => {
    if ((phase !== "waiting" && !deepActive) || resultId === null) {
      return;
    }
    const id = resultId;
    let misses = 0;
    const timer = setInterval(() => {
      void reviewStatus(id)
        .then((next) => {
          misses = 0;
          if (next !== null && id === resultId) {
            progress = next;
            if (next.status === "ready" || next.status === "engine_unavailable" || next.status === "failed") {
              void load(id, false);
            }
          }
        })
        .catch(() => {
          misses += 1;
          if (misses >= STATUS_RETRIES) {
            clearInterval(timer);
          }
        });
    }, POLL_MS);
    return () => clearInterval(timer);
  });

  $effect(() => {
    if (!playing) {
      return;
    }
    const delay = speedDelay(speed, variation !== null);
    const timer = setInterval(() => {
      if (!advance()) {
        playing = false;
      }
    }, delay);
    return () => clearInterval(timer);
  });

  onMount(() => {
    if (!owned) {
      forgetView();
      onclose();
      return;
    }
    preloadGame("chess");
    const stop = onDispatch((event, payload) => {
      const id = resultId;
      if (id === null) {
        return;
      }
      if (event === "CHESS_REVIEW_UPDATE") {
        const next = parseProgress(payload);
        if (next === null || next.resultId !== id) {
          return;
        }
        progress = next;
        if (next.status === "ready" || next.status === "engine_unavailable" || next.status === "failed") {
          void load(id, false);
        } else if (report === null) {
          phase = "waiting";
        }
      } else if (event === "READY" && report === null && phase !== "loading") {
        void load(id, false);
      }
    });
    return () => {
      stop();
      releaseReview(() => sessionStorage);
      if (get(app).user === null) {
        forgetView();
        onclose();
      }
    };
  });

  function sound(text: string): void {
    playGameSound(chessSound(text));
  }

  function leaveSide(): void {
    variation = null;
    trial = null;
  }

  function goTo(next: number, options: { sound?: boolean; keepTour?: boolean } = {}): void {
    if (report === null) {
      return;
    }
    const clamped = Math.max(-1, Math.min(plies.length - 1, next));
    leaveSide();
    if (!options.keepTour) {
      tour = null;
    }
    if (options.sound !== false && clamped === index + 1) {
      const ply = plies[clamped];
      if (ply !== undefined) {
        sound(ply.san);
      }
    }
    index = clamped;
  }

  function advance(): boolean {
    if (variation !== null) {
      if (variation.step >= variation.moves.length - 1) {
        return false;
      }
      const move = variation.moves[variation.step + 1];
      variation = { ...variation, step: variation.step + 1 };
      if (move !== undefined) {
        sound(move.san);
      }
      return true;
    }
    if (index >= plies.length - 1) {
      return false;
    }
    goTo(index + 1);
    return true;
  }

  function stepVariation(key: "first" | "prev" | "next" | "last"): void {
    if (variation === null) {
      return;
    }
    if (key === "next") {
      advance();
      return;
    }
    const step = key === "first" ? -1 : key === "last" ? variation.moves.length - 1 : Math.max(-1, variation.step - 1);
    variation = { ...variation, step };
  }

  function lineFrom(baseFen: string, ucis: readonly string[], title: string): Variation | null {
    let position = fromFen(baseFen);
    const moves: VarMove[] = [];
    for (const uci of ucis) {
      if (position === null) {
        break;
      }
      const move = findUci(position, uci);
      if (move === null) {
        break;
      }
      const text = sanOf(position, move);
      position = play(position, move);
      moves.push({ san: text, uci, fen: toFen(position) });
    }
    return moves.length === 0 ? null : { kind: "line", baseFen, moves, step: -1, title };
  }

  const followLine = $derived.by(() => {
    if (report === null) {
      return null;
    }
    if (trial !== null) {
      const ply = plies[trial.index];
      return ply?.best === null || ply === undefined ? null : { base: trial.fen, ucis: ply.best.uci, title: "Variante suggérée" };
    }
    if (current !== undefined && current.best !== null && current.best.uci[0] !== current.uci) {
      return { base: fenBefore(index), ucis: current.best.uci, title: `Variante suggérée au lieu de ${frenchSan(current.san)}` };
    }
    const next = plies[index + 1]?.best ?? null;
    return next === null ? null : { base: fen, ucis: next.uci, title: "Variante suggérée : la suite du moteur" };
  });

  function showLine(): void {
    if (followLine === null) {
      return;
    }
    const line = lineFrom(followLine.base, followLine.ucis, followLine.title);
    if (line === null) {
      return;
    }
    trial = null;
    variation = line;
    playing = true;
  }

  function backToGame(): void {
    playing = false;
    leaveSide();
  }

  function beginTrial(at: number = index): void {
    const ply = plies[at];
    if (!retryable(ply) || ply === undefined) {
      return;
    }
    playing = false;
    variation = null;
    index = at;
    trial = { index: at, state: startRetry(ply.ply), fen: fenBefore(at), after: null, wrong: null };
    flipped = ply.side === "black";
  }

  function hint(): void {
    if (trial !== null) {
      trial = { ...trial, state: nextHint(trial.state) };
    }
  }

  function onBoardMove(uci: string): void {
    if (report === null) {
      return;
    }
    if (trial !== null) {
      const ply = plies[trial.index];
      const position = fromFen(trial.fen);
      if (ply === undefined || position === null || trial.state.solved) {
        return;
      }
      const move = findUci(position, uci);
      const state = tryMove(trial.state, uci, retryLines(ply), ply.side);
      if (state.solved && move !== null) {
        sound(sanOf(position, move));
        trial = { ...trial, state, after: toFen(play(position, move)), wrong: null };
      } else {
        playGameSound("chess.illegal");
        trial = { ...trial, state, wrong: uci };
      }
      return;
    }
    if (variation === null && plies[index + 1]?.uci === uci) {
      goTo(index + 1);
      return;
    }
    const position = fromFen(fen);
    const move = position === null ? null : findUci(position, uci);
    if (position === null || move === null) {
      return;
    }
    const text = sanOf(position, move);
    const next: VarMove = { san: text, uci, fen: toFen(play(position, move)) };
    sound(text);
    playing = false;
    if (variation === null) {
      variation = { kind: "explore", baseFen: fen, moves: [next], step: 0, title: "Exploration libre" };
      return;
    }
    const kept = variation.moves.slice(0, variation.step + 1);
    variation = { kind: "explore", baseFen: variation.baseFen, moves: [...kept, next], step: kept.length, title: "Exploration libre" };
  }

  function variationLabels(entry: Variation): string[] {
    const base = fromFen(entry.baseFen);
    let number = base?.fullmove ?? 1;
    let side: ReviewSide = base?.turn ?? "white";
    return entry.moves.map((move, position) => {
      const label = side === "white" || position === 0 ? moveLabel(number, side, move.san) : frenchSan(move.san);
      if (side === "black") {
        number += 1;
      }
      side = side === "white" ? "black" : "white";
      return label;
    });
  }

  function jumpClass(cls: MoveClass, side: ReviewSide): void {
    const next = nextIndexOf(classIndices(plies, cls, side), index);
    if (next !== null) {
      playing = false;
      goTo(next, { sound: false });
    }
  }

  function startTour(): void {
    const first = moments[0];
    if (first === undefined) {
      return;
    }
    playing = false;
    tour = 0;
    goTo(first.ply - 1, { sound: false, keepTour: true });
  }

  function stepTour(delta: number): void {
    if (tour === null) {
      return;
    }
    const next = Math.max(0, Math.min(moments.length - 1, tour + delta));
    const moment = moments[next];
    if (moment === undefined) {
      return;
    }
    tour = next;
    goTo(moment.ply - 1, { sound: false, keepTour: true });
  }

  function toggleArrow(key: keyof ArrowPrefs): void {
    arrowPrefs = { ...arrowPrefs, [key]: !arrowPrefs[key] };
    storeArrowPrefs(arrowPrefs);
  }

  function chooseSpeed(next: ReviewSpeed): void {
    speed = next;
    storeReviewSpeed(next);
  }

  async function pgnText(): Promise<string | null> {
    if (resultId === null) {
      return null;
    }
    if (pgnCache !== null && pgnCache.id === resultId) {
      return pgnCache.text;
    }
    try {
      const text = await annotatedPgn(resultId);
      pgnCache = { id: resultId, text };
      return text;
    } catch (failureValue) {
      note = explain(failureValue).text;
      return null;
    }
  }

  async function copyPgn(): Promise<void> {
    const text = await pgnText();
    if (text === null) {
      return;
    }
    note = await copyPgnText(text, navigator.clipboard);
  }

  async function downloadPgn(): Promise<void> {
    const text = await pgnText();
    if (text === null || report === null) {
      return;
    }
    saveBlob(new Blob([text], { type: "application/x-chess-pgn" }), reviewPgnName(report.white.name, report.black.name, new Date()));
    note = "PGN annoté téléchargé.";
  }

  async function prepareShare(): Promise<void> {
    if (facts === null || facts.channelId === null) {
      return;
    }
    note = null;
    if (facts.guildId === null) {
      share = "confirm";
      return;
    }
    share = "checking";
    try {
      const access = await channelPermissions(facts.channelId);
      if ((access.permissions & SEND_MESSAGES) === 0) {
        share = "idle";
        note = "Vous ne pouvez pas publier dans le salon de cette partie.";
        return;
      }
      share = "confirm";
    } catch (failureValue) {
      share = "idle";
      note = explain(failureValue).text;
    }
  }

  async function confirmShare(): Promise<void> {
    if (facts === null || facts.channelId === null || resultId === null) {
      return;
    }
    share = "sending";
    try {
      if (facts.guildId === null) {
        await sendDmMessage(facts.channelId, reviewLink(resultId));
      } else {
        await sendMessage(facts.channelId, reviewLink(resultId));
      }
      share = "sent";
      note = "Bilan partagé dans le salon de la partie.";
    } catch (failureValue) {
      share = "idle";
      note = explain(failureValue).text;
    }
  }

  function typing(element: EventTarget | null): boolean {
    return (
      element instanceof HTMLElement &&
      (element.isContentEditable || element.tagName === "INPUT" || element.tagName === "TEXTAREA" || element.tagName === "SELECT")
    );
  }

  function onWindowKey(event: KeyboardEvent): void {
    if (event.defaultPrevented || dialog === null) {
      return;
    }
    const active = document.activeElement;
    if (active !== null && active !== document.body && !dialog.contains(active)) {
      return;
    }
    if (event.key === "Escape") {
      event.preventDefault();
      if (share === "confirm") {
        share = "idle";
      } else if (view === "review" && (variation !== null || trial !== null)) {
        backToGame();
      } else if (view === "review" && tour !== null) {
        tour = null;
      } else {
        close();
      }
      return;
    }
    if (view !== "review" || report === null || typing(event.target)) {
      return;
    }
    const key = reviewKey(event);
    if (key === null) {
      return;
    }
    if (key === "play" && event.target instanceof HTMLElement && (event.target.tagName === "BUTTON" || event.target.tagName === "A")) {
      return;
    }
    event.preventDefault();
    if (key === "flip") {
      flipped = !flipped;
      return;
    }
    if (trial !== null) {
      return;
    }
    if (key === "play") {
      playing = !playing;
      return;
    }
    playing = false;
    if (variation !== null) {
      stepVariation(key);
      return;
    }
    goTo(stepIndex(key, index, plies.length));
  }

  function clockAt(side: ReviewSide): string | null {
    for (let at = index; at >= 0; at -= 1) {
      const ply = plies[at];
      if (ply !== undefined && ply.side === side && ply.clockMs !== null) {
        const total = Math.max(0, Math.round(ply.clockMs / 1000));
        return `${Math.floor(total / 60)}:${String(total % 60).padStart(2, "0")}`;
      }
    }
    return null;
  }

  function coachFallback(cls: MoveClass): string {
    switch (cls) {
      case "book":
        return "Coup de théorie : il fait partie du répertoire des ouvertures.";
      case "brilliant":
        return "Une idée difficile à trouver, souvent un sacrifice, qui fonctionne.";
      case "great":
        return "Le seul coup qui garde l'avantage, ou presque.";
      case "best":
        return "C'est le coup que le moteur préfère.";
      case "excellent":
        return "Presque aussi fort que le meilleur coup.";
      case "good":
        return "Un coup correct, mais il existait plus précis.";
      case "inaccuracy":
        return "Ce coup laisse filer une partie de l'avantage.";
      case "mistake":
        return "Ce coup fait perdre un avantage important.";
      case "miss":
        return "Une occasion de gagner du matériel ou de mater a été manquée.";
      case "blunder":
        return "Ce coup fait basculer la partie : l'adversaire peut en profiter tout de suite.";
    }
  }
</script>

<svelte:window onkeydown={onWindowKey} />

{#snippet strip(side: ReviewSide)}
  {@const player = side === "white" ? report?.white : report?.black}
  {@const taken = material === null ? [] : side === "white" ? material.white : material.black}
  {@const lead = material === null ? 0 : side === "white" ? material.advantage : -material.advantage}
  {@const clock = clockAt(side)}
  <div class="strip" data-testid={`review-strip-${side}`}>
    <span class={`piece-dot ${side}`} aria-hidden="true"></span>
    <span class="strip-name">{#if player?.name}<span class="sr-only">{side === "white" ? "Blancs" : "Noirs"} :</span> {player.name}{:else}{side === "white" ? "Blancs" : "Noirs"}{/if}</span>
    <span class="taken" aria-label={taken.length === 0 ? undefined : `Pièces prises par les ${side === "white" ? "Blancs" : "Noirs"} : ${taken.map((kind: PieceKind) => pieceKindName(kind)).join(", ")}`} role={taken.length === 0 ? undefined : "img"}>
      {#each taken as kind, position (`${kind}-${position}`)}
        <span class="taken-piece" aria-hidden="true"><ChessPiece {kind} side={side === "white" ? "black" : "white"} /></span>
      {/each}
    </span>
    {#if lead > 0}
      <span class="lead" data-testid={`review-material-${side}`}>+{lead}</span>
    {/if}
    {#if clock !== null}
      <span class="clock" aria-label={`Pendule : ${clock}`}>{clock}</span>
    {/if}
  </div>
{/snippet}

{#snippet coach()}
  <section class="coach" aria-live="polite" data-testid="review-coach">
    {#if trial !== null}
      {@const ply = plies[trial.index]}
      {#if ply !== undefined}
        {@const bestSan = ply.best?.san[0] ?? ""}
        <p class="coach-title">
          <Icon name="graduation" size={16} />
          Réessayez {moveLabel(ply.moveNumber, ply.side, ply.san)}
        </p>
        <p class="coach-text">Trouvez un meilleur coup pour les {ply.side === "white" ? "Blancs" : "Noirs"}.</p>
        {#if trial.state.verdict !== null}
          <p class="feedback" class:good={trial.state.solved} class:bad={!trial.state.solved} role="status" data-testid="review-retry-feedback" data-verdict={trial.state.verdict}>
            {retryFeedback(trial.state, bestSan)}
          </p>
        {/if}
        {#if !trial.state.solved && trial.state.hint === 1 && spotlight !== null}
          {@const piece = parseFen(trial.fen).squares[spotlight] ?? null}
          <p class="coach-text" data-testid="review-hint-text">Indice : jouez {piece === null ? "la pièce mise en évidence" : `votre ${pieceKindName(piece.kind)}`}.</p>
        {/if}
        {#if !trial.state.solved && trial.state.hint === 2}
          <p class="coach-text" data-testid="review-hint-text">Solution : {frenchSan(bestSan)}.</p>
        {/if}
        <div class="coach-actions">
          {#if !trial.state.solved}
            <button type="button" class="button-quiet ui-compact" data-testid="review-hint" disabled={trial.state.hint === 2} onclick={hint}>
              <Icon name="help" size={14} />
              {trial.state.hint === 0 ? "Indice" : "Voir la solution"}
            </button>
          {:else}
            <button type="button" class="button-quiet ui-compact" data-testid="review-follow" onclick={showLine}>
              <Icon name="play" size={14} /> Voir la suite
            </button>
          {/if}
          <button type="button" class="button-primary ui-compact" data-testid="review-back" onclick={backToGame}>Revenir à la partie</button>
        </div>
      {/if}
    {:else if tour !== null && moments[tour] !== undefined}
      {@const moment = moments[tour]}
      <p class="coach-title" data-testid="review-tour-label">
        <Icon name="flag" size={16} />
        {tourLabel(tour, moments.length)}
      </p>
      <p class="coach-heading">{moment.title}</p>
      <p class="coach-text">{moment.text}</p>
      <div class="coach-actions">
        <button type="button" class="button-quiet ui-compact" disabled={tour === 0} onclick={() => stepTour(-1)}>Moment précédent</button>
        {#if tour < moments.length - 1}
          <button type="button" class="button-primary ui-compact" data-testid="review-tour-next" onclick={() => stepTour(1)}>Moment suivant</button>
        {:else}
          <button type="button" class="button-primary ui-compact" data-testid="review-tour-end" onclick={() => (tour = null)}>Terminer la visite</button>
        {/if}
        {#if retryable(current)}
          <button type="button" class="button-quiet ui-compact" data-testid="review-retry" onclick={() => beginTrial()}>
            <Icon name="replay" size={14} /> Réessayer ce coup
          </button>
        {/if}
      </div>
    {:else if current === undefined}
      <p class="coach-title"><Icon name="flag" size={16} /> Position de départ</p>
      <p class="coach-text">
        {#if report?.opening}
          Ouverture jouée : {report.opening.name} ({report.opening.eco}).
        {:else}
          Avancez coup par coup avec la flèche droite, ou ouvrez les moments clés.
        {/if}
      </p>
      <div class="coach-actions">
        {#if moments.length > 0}
          <button type="button" class="button-primary ui-compact" data-testid="review-tour" onclick={startTour}>
            <Icon name="flag" size={14} /> Moments clés ({moments.length})
          </button>
        {/if}
      </div>
    {:else}
      <p class="coach-title" data-testid="review-coach-title">
        {#if current.cls !== null}
          <ClassBadge cls={current.cls} size="md" spoken={false} />
        {/if}
        <span>
          {moveLabel(current.moveNumber, current.side, current.san)}
          {#if current.cls !== null}
            · {CLASS_META[current.cls].label}
          {/if}
        </span>
        {#if analysed}
          <span class="coach-eval" data-testid="review-coach-eval">{evalText(current.eval)}</span>
        {/if}
      </p>
      <p class="coach-text" data-testid="review-explanation">
        {current.explanation ?? (current.cls === null ? "Ce coup n'a pas été analysé." : coachFallback(current.cls))}
      </p>
      {#if current.best !== null && current.best.uci[0] !== current.uci && current.best.san[0] !== undefined}
        <p class="coach-text best-line">
          <span class="best-dot" aria-hidden="true"></span>
          Meilleur coup : <strong>{frenchSan(current.best.san[0])}</strong>
          <span class="muted">({evalText(current.best.eval)})</span>
        </p>
      {/if}
      {#if current.motifs.length > 0}
        <ul class="motifs" aria-label="Thèmes tactiques">
          {#each current.motifs as motif, position (`${motif.kind}-${position}`)}
            <li class="ui-badge">{MOTIF_LABELS[motif.kind] ?? motif.kind}</li>
          {/each}
        </ul>
      {/if}
      <div class="coach-actions">
        <button type="button" class="button-quiet ui-compact" data-testid="review-follow" disabled={followLine === null} onclick={showLine}>
          <Icon name="play" size={14} /> Voir la suite
        </button>
        {#if retryable(current)}
          <button type="button" class="button-primary ui-compact" data-testid="review-retry" onclick={() => beginTrial()}>
            <Icon name="replay" size={14} /> Réessayer ce coup
          </button>
        {/if}
        {#if moments.length > 0}
          <button type="button" class="button-quiet ui-compact" data-testid="review-tour" onclick={startTour}>
            <Icon name="flag" size={14} /> Moments clés
          </button>
        {/if}
      </div>
    {/if}
  </section>
{/snippet}

<div class="ui-overlay review-overlay rcord-chess-palette" data-board={$chessPrefs.theme}>
  <div
    class="ui-dialog review"
    role="dialog"
    aria-modal="true"
    aria-labelledby={titleId}
    data-testid="chess-review"
    data-phase={view === "exercises" ? "exercises" : phase}
    data-result={resultId ?? ""}
    data-ply={index + 1}
    data-flipped={flipped}
    bind:this={dialog}
    use:focusTrap
  >
    <header class="ui-dialog-head top">
      <span class="ui-dialog-mark" aria-hidden="true"><Icon name="graduation" size={20} /></span>
      <div class="ui-dialog-titles">
        <h2 class="ui-dialog-title" id={titleId}>{view === "exercises" ? "Mes exercices d'échecs" : "Bilan de la partie"}</h2>
        {#if view === "review" && report !== null}
          <p class="ui-dialog-subtitle">
            {report.white.name} contre {report.black.name} · {report.result}{report.opening !== null ? ` · ${report.opening.name}` : ""}
          </p>
        {/if}
      </div>
      <div class="views" role="group" aria-label="Affichage">
        {#if resultId !== null}
          <button type="button" class="ui-tab" aria-pressed={view === "review"} data-testid="review-view-review" onclick={() => showView("review")}>Bilan</button>
        {/if}
        <button type="button" class="ui-tab" aria-pressed={view === "exercises"} data-testid="review-view-exercises" onclick={() => showView("exercises")}>Mes exercices</button>
      </div>
      <button type="button" class="icon-button close" aria-label="Fermer le bilan" data-testid="review-close" onclick={close}>
        <Icon name="close" size={18} />
      </button>
    </header>

    {#if view === "exercises"}
      <ChessExercises onopen={(id, ply) => {
        showView("review");
        if (id !== resultId) {
          chessReview.set({ kind: "review", resultId: id, ply });
        } else if (report !== null) {
          goTo(ply - 1, { sound: false });
        }
      }} />
    {:else if phase === "loading"}
      <div class="state" role="status" data-testid="review-loading">
        <span class="spinner" aria-hidden="true"></span>
        <p>Chargement du bilan…</p>
      </div>
    {:else if phase === "waiting"}
      <div class="state" role="status" data-testid="review-progress" data-status={progress?.status ?? ""}>
        <p class="state-title">{progressText(progress)}</p>
        <div class="ui-meter progress-meter" aria-hidden="true">
          <span style:width={`${progressShare(progress)}%`}></span>
        </div>
        <p class="ui-hint">Vous pouvez fermer cette fenêtre : le bilan continue d'être préparé et se rouvre là où vous l'avez laissé.</p>
      </div>
    {:else if phase === "error" || report === null}
      <div class="state" role="alert" data-testid="review-error">
        <Icon name="alert" size={22} />
        <p class="state-title">{failure?.text ?? "Bilan indisponible."}</p>
        {#if failure?.action !== null && failure !== null}
          <button type="button" class="button-primary ui-compact" data-testid="review-error-retry" onclick={retryLoad}>
            {failure.action === "launch" ? "Relancer l'analyse" : "Réessayer"}
          </button>
        {/if}
      </div>
    {:else}
      <div class="body">
        <div class="stage">
          {#if !analysed}
            <p class="ui-alert warning" data-testid="review-no-engine">
              <Icon name="info" size={16} />
              <span>Stockfish n'est pas installé sur ce serveur : le bilan se limite à l'ouverture, aux coups joués et au PGN.{#if cut !== null}{" "}<span data-testid="review-cut">{cut}</span>{/if}</span>
            </p>
          {:else if report.analyzedPlies < report.totalPlies || report.truncated}
            <p class="ui-alert" data-testid="review-partial">
              <Icon name="info" size={16} />
              <span>Analyse partielle : {report.analyzedPlies} demi-coups sur {report.totalPlies} ont été évalués.{#if cut !== null}{" "}<span data-testid="review-cut">{cut}</span>{/if}</span>
            </p>
          {/if}
          {#if variation !== null}
            {@const labels = variationLabels(variation)}
            <div class="banner" role="region" aria-label={variation.title} data-testid="review-variation" data-kind={variation.kind}>
              <p class="banner-title">{variation.kind === "line" ? "Variante suggérée" : "Exploration libre"}</p>
              <ol class="crumbs" aria-label="Coups de la variante">
                {#each variation.moves as move, position (position)}
                  <li>
                    <button
                      type="button"
                      class="crumb"
                      aria-current={variation.step === position ? "step" : undefined}
                      data-testid="review-crumb"
                      onclick={() => {
                        playing = false;
                        if (variation !== null) {
                          variation = { ...variation, step: position };
                        }
                      }}
                    >
                      {labels[position] ?? frenchSan(move.san)}
                    </button>
                  </li>
                {/each}
              </ol>
              <button type="button" class="button-primary ui-compact" data-testid="review-back" onclick={backToGame}>Revenir à la partie</button>
            </div>
          {/if}
          {#if analysed}
            <div class="bar-mobile">
              <EvalBar evaluation={shownEval} {flipped} horizontal />
            </div>
          {/if}
          {@render strip(players.top)}
          <div class="board-row">
            {#if analysed}
              <div class="bar-desktop">
                <EvalBar evaluation={shownEval} {flipped} />
              </div>
            {/if}
            <div class="board-box">
              <ReviewBoard
                {fen}
                {flipped}
                last={lastMove}
                {badge}
                {arrows}
                {spotlight}
                interactive={trial === null ? true : !trial.state.solved}
                label={boardLabel}
                onmove={onBoardMove}
              />
            </div>
          </div>
          {@render strip(players.bottom)}
          <div class="controls" role="toolbar" aria-label="Navigation dans la partie">
            <button type="button" class="icon-button" aria-label="Début de la partie (Origine)" data-testid="review-first" disabled={trial !== null} onclick={() => (variation !== null ? stepVariation("first") : goTo(-1))}>
              <Icon name="skip-back" size={18} />
            </button>
            <button type="button" class="icon-button" aria-label="Coup précédent (flèche gauche)" data-testid="review-prev" disabled={trial !== null} onclick={() => {
              playing = false;
              if (variation !== null) {
                stepVariation("prev");
              } else {
                goTo(index - 1);
              }
            }}>
              <Icon name="chevron-left" size={18} />
            </button>
            <button type="button" class="icon-button play" aria-label={playing ? "Mettre en pause (Espace)" : "Lecture automatique (Espace)"} aria-pressed={playing} data-testid="review-play" disabled={trial !== null} onclick={() => (playing = !playing)}>
              <Icon name={playing ? "pause" : "play"} size={18} />
            </button>
            <button type="button" class="icon-button" aria-label="Coup suivant (flèche droite)" data-testid="review-next" disabled={trial !== null} onclick={() => {
              playing = false;
              advance();
            }}>
              <Icon name="chevron-right" size={18} />
            </button>
            <button type="button" class="icon-button" aria-label="Fin de la partie (Fin)" data-testid="review-last" disabled={trial !== null} onclick={() => (variation !== null ? stepVariation("last") : goTo(plies.length - 1, { sound: false }))}>
              <Icon name="skip-forward" size={18} />
            </button>
            <button type="button" class="icon-button" aria-label="Retourner l'échiquier (F)" aria-pressed={flipped} data-testid="review-flip" onclick={() => (flipped = !flipped)}>
              <Icon name="refresh" size={18} />
            </button>
          </div>
          <div class="toggles" role="group" aria-label="Flèches affichées">
            <button type="button" class="toggle" aria-pressed={arrowPrefs.best} data-testid="review-arrow-best" onclick={() => toggleArrow("best")}>
              <span class="swatch best" aria-hidden="true"></span> Meilleur coup
            </button>
            <button type="button" class="toggle" aria-pressed={arrowPrefs.played} data-testid="review-arrow-played" onclick={() => toggleArrow("played")}>
              <span class="swatch played" aria-hidden="true"></span> Coup joué
            </button>
            <button type="button" class="toggle" aria-pressed={arrowPrefs.threat} data-testid="review-arrow-threat" onclick={() => toggleArrow("threat")}>
              <span class="swatch threat" aria-hidden="true"></span> Menace
            </button>
          </div>
          <div class="toggles speeds" role="group" aria-labelledby={`${titleId}-speed`}>
            <span class="speeds-label" id={`${titleId}-speed`}>Vitesse de lecture</span>
            {#each REVIEW_SPEEDS as option (option.value)}
              <button type="button" class="toggle" aria-pressed={speed === option.value} data-testid={`review-speed-${option.value}`} onclick={() => chooseSpeed(option.value)}>{option.label}</button>
            {/each}
          </div>
        </div>

        <div class="panel">
          {#if deepActive}
            <div class="deep" role="status" data-testid="review-deep-progress" data-status={progress?.status ?? ""}>
              <p class="deep-text">
                <strong>Analyse approfondie</strong>
                <span>{progressText(progress)} Le bilan rapide reste affiché en attendant.</span>
              </p>
              <div class="ui-meter progress-meter" aria-hidden="true">
                <span style:width={`${progressShare(progress)}%`}></span>
              </div>
            </div>
          {:else if deepFailed(progress) && progress !== null}
            <div class="ui-alert danger deep" role="alert" data-testid="review-deep-failed">
              <span>L'analyse approfondie a échoué. {failureText(progress)} Le bilan affiché reste celui déjà calculé.</span>
              <button type="button" class="button-secondary ui-compact" data-testid="review-deep-retry" disabled={deepBusy} onclick={() => void launchDeep()}>
                Relancer l'analyse approfondie
              </button>
            </div>
          {:else if analysed && deepOffered(report, progress)}
            <div class="deep" data-testid="review-deep-offer">
              <p class="deep-text">
                <strong>Analyse approfondie</strong>
                <span>Stockfish réanalyse la partie plus en profondeur ; cela prend environ quatre fois plus de temps.</span>
              </p>
              <button type="button" class="button-secondary ui-compact" data-testid="review-deep" disabled={deepBusy} onclick={() => void launchDeep()}>
                <Icon name="sparkle" size={14} />
                {deepBusy ? "Demande en cours…" : "Lancer l'analyse approfondie"}
              </button>
            </div>
          {/if}
          {#if deepNote !== null}
            <p class="ui-alert warning" role="alert" data-testid="review-deep-note">
              <Icon name="info" size={16} />
              <span>{deepNote}</span>
            </p>
          {/if}
          {#if analysed && plies.length > 0}
            <EvalCurve {wins} {plies} moments={moments} current={index} {flipped} onjump={(next) => {
              playing = false;
              goTo(next, { sound: false });
            }} />
          {:else if plies.length > 0}
            <p class="ui-hint curve-empty">La courbe d'évaluation demande le moteur d'analyse.</p>
          {/if}
          {#if plies.length === 0}
            <p class="ui-empty" data-testid="review-empty">Aucun coup à analyser : la partie s'est arrêtée avant le premier coup.</p>
          {:else}
            {@render coach()}
          {/if}
          <div class="ui-tabs panel-tabs" role="group" aria-label="Contenu du panneau">
            <button type="button" class="ui-tab" aria-pressed={tab === "summary"} data-testid="review-tab-summary" onclick={() => (tab = "summary")}>Synthèse</button>
            <button type="button" class="ui-tab" aria-pressed={tab === "moves"} data-testid="review-tab-moves" onclick={() => (tab = "moves")}>Coups</button>
          </div>
          {#if tab === "summary"}
            <ReviewSummary {report} {facts} onclass={jumpClass} />
          {:else}
            <ReviewMoves {plies} current={index} onjump={(next) => {
              playing = false;
              goTo(next, { sound: false });
            }} />
          {/if}
          <div class="exports" role="group" aria-label="Exporter et partager">
            <button type="button" class="button-quiet ui-compact" data-testid="review-copy-pgn" onclick={() => void copyPgn()}>
              <Icon name="copy" size={14} /> Copier le PGN annoté
            </button>
            <button type="button" class="button-quiet ui-compact" data-testid="review-download-pgn" onclick={() => void downloadPgn()}>
              <Icon name="download" size={14} /> Télécharger le PGN
            </button>
            {#if shareable}
              {#if share === "confirm" || share === "sending"}
                <span class="confirm" data-testid="review-share-confirm">
                  <span>Publier ce bilan dans le salon de la partie ?</span>
                  <button type="button" class="button-primary ui-compact" disabled={share === "sending"} data-testid="review-share-send" onclick={() => void confirmShare()}>Publier</button>
                  <button type="button" class="button-quiet ui-compact" disabled={share === "sending"} onclick={() => (share = "idle")}>Annuler</button>
                </span>
              {:else}
                <button type="button" class="button-quiet ui-compact" disabled={share === "checking" || share === "sent"} data-testid="review-share" onclick={() => void prepareShare()}>
                  <Icon name="megaphone" size={14} /> Partager le bilan dans le salon
                </button>
              {/if}
            {/if}
          </div>
          {#if note !== null}
            <p class="ui-hint note" role="status" data-testid="review-note">{note}</p>
          {/if}
        </div>
      </div>
    {/if}
  </div>
</div>

<style>
  .review-overlay {
    padding: 0;
  }
  .review {
    width: 100vw;
    height: 100dvh;
    max-height: 100dvh;
    border: 0;
    border-radius: 0;
    background-color: var(--rcord-surface-main);
    -webkit-backdrop-filter: none;
    backdrop-filter: none;
  }
  .top {
    gap: 12px;
  }
  .ui-dialog-titles {
    flex: 1;
    min-width: 0;
  }
  .ui-dialog-subtitle {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .views {
    display: flex;
    gap: 2px;
  }
  .close {
    flex: none;
  }
  .state {
    display: flex;
    flex: 1;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 12px;
    padding: 24px;
    color: var(--rcord-text-normal);
    text-align: center;
  }
  .state p {
    margin: 0;
  }
  .state-title {
    color: var(--rcord-text-strong);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }
  .progress-meter {
    width: min(360px, 100%);
  }
  .progress-meter > span {
    transition: width 150ms cubic-bezier(0.2, 0, 0, 1);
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
  .body {
    display: grid;
    flex: 1;
    grid-template-columns: minmax(0, 1fr) minmax(340px, 420px);
    min-height: 0;
  }
  .deep {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    padding: 8px 10px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-surface-raised);
  }
  .deep .progress-meter {
    flex-basis: 100%;
    width: 100%;
  }
  .deep-text {
    display: flex;
    flex: 1 1 14rem;
    flex-direction: column;
    min-width: 0;
    margin: 0;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-sm);
  }
  .deep-text strong {
    color: var(--rcord-text-strong);
  }
  @media (max-width: 767px) {
    .deep button {
      min-height: 44px;
    }
  }
  .stage {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    min-width: 0;
    min-height: 0;
    padding: 12px 16px;
    overflow-y: auto;
  }
  .stage > :global(*) {
    width: min(100%, 100dvh - 252px);
  }
  .panel {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-width: 0;
    min-height: 0;
    padding: 12px 16px 16px;
    overflow-y: auto;
    border-left: 1px solid var(--rcord-border-subtle);
    background-color: var(--rcord-surface-raised);
    --review-moves-height: 320px;
  }
  .board-row {
    display: flex;
    gap: 8px;
  }
  .bar-desktop {
    display: flex;
    flex: none;
  }
  .bar-mobile {
    display: none;
  }
  .board-box {
    flex: 1;
    min-width: 0;
  }
  .strip {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 28px;
    color: var(--rcord-text-strong);
    font-weight: 600;
  }
  .strip-name {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .piece-dot {
    flex: none;
    width: 12px;
    height: 12px;
    border: 1px solid var(--rcord-text-muted);
    border-radius: 50%;
  }
  .piece-dot.white {
    background-color: var(--rcord-eval-white);
  }
  .piece-dot.black {
    background-color: var(--rcord-eval-black);
  }
  .taken {
    display: inline-flex;
    flex-wrap: wrap;
    align-items: center;
    min-width: 0;
  }
  .taken[role="img"] {
    padding: 1px 9px 1px 4px;
    border-radius: var(--rcord-radius-pill);
    background-color: var(--rcord-board-light);
  }
  .taken-piece {
    width: 18px;
    height: 18px;
    margin-right: -5px;
  }
  .lead {
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-sm);
    font-variant-numeric: tabular-nums;
  }
  .clock {
    margin-left: auto;
    padding: 2px 8px;
    border-radius: var(--rcord-radius-sm);
    background-color: var(--rcord-surface-inset);
    font-variant-numeric: tabular-nums;
  }
  .controls {
    display: flex;
    justify-content: center;
    gap: 4px;
  }
  .controls .play {
    background-color: var(--rcord-bg-accent-soft);
  }
  .toggles {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 6px;
  }
  .toggle {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 30px;
    padding: 4px 10px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-pill);
    background-color: transparent;
    color: var(--rcord-text-muted);
    font: inherit;
    font-size: var(--rcord-font-size-xs);
    font-weight: 600;
    cursor: pointer;
  }
  .speeds {
    align-items: center;
  }
  .speeds-label {
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-sm);
  }
  .toggle[aria-pressed="true"] {
    border-color: var(--rcord-border-strong);
    background-color: var(--rcord-bg-accent-soft);
    color: var(--rcord-text-strong);
  }
  .toggle:focus-visible,
  .crumb:focus-visible {
    outline: 2px solid var(--rcord-focus-ring);
    outline-offset: 2px;
  }
  .toggle[aria-pressed="false"] .swatch {
    opacity: 0.45;
  }
  .swatch {
    width: 14px;
    height: 4px;
    border-radius: 2px;
  }
  .swatch.best {
    background-color: var(--rcord-review-best);
  }
  .swatch.played {
    background-color: var(--rcord-review-played);
  }
  .swatch.threat {
    background-color: var(--rcord-review-threat);
  }
  .banner {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    padding: 8px 12px;
    border: 1px solid var(--rcord-border-subtle);
    border-left: 4px solid var(--rcord-review-best);
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-surface-raised);
  }
  .banner-title {
    margin: 0;
    color: var(--rcord-text-strong);
    font-weight: 700;
  }
  .crumbs {
    display: flex;
    flex: 1;
    flex-wrap: wrap;
    gap: 2px;
    min-width: 0;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .crumb {
    min-height: 28px;
    padding: 2px 6px;
    border: 0;
    border-radius: var(--rcord-radius-sm);
    background: none;
    color: var(--rcord-text-normal);
    font: inherit;
    font-weight: 600;
    cursor: pointer;
  }
  .crumb[aria-current="step"] {
    background-color: var(--rcord-bg-accent-soft);
    color: var(--rcord-text-strong);
  }
  .coach {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 12px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-surface-inset);
  }
  .coach p {
    margin: 0;
  }
  .coach-title {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--rcord-text-strong);
    font-weight: 700;
  }
  .coach-heading {
    color: var(--rcord-text-strong);
    font-weight: 600;
  }
  .coach-eval {
    margin-left: auto;
    padding: 2px 8px;
    border-radius: var(--rcord-radius-sm);
    background-color: var(--rcord-surface-raised);
    font-variant-numeric: tabular-nums;
  }
  .coach-text {
    color: var(--rcord-text-normal);
    font-size: var(--rcord-font-size-sm);
    line-height: 1.45;
  }
  .best-line {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .best-dot {
    width: 10px;
    height: 10px;
    border-radius: 50%;
    background-color: var(--rcord-review-best);
  }
  .muted {
    color: var(--rcord-text-muted);
  }
  .motifs {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .coach-actions,
  .exports {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .feedback {
    padding: 6px 10px;
    border-radius: var(--rcord-radius-sm);
    font-weight: 600;
  }
  .feedback.good {
    background-color: var(--rcord-bg-success-soft);
    color: var(--rcord-text-strong);
  }
  .feedback.bad {
    background-color: var(--rcord-bg-warning-soft);
    color: var(--rcord-text-strong);
  }
  .confirm {
    display: inline-flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-sm);
  }
  .panel-tabs {
    padding: 0;
    border-bottom: 0;
  }
  .curve-empty {
    text-align: center;
  }
  .note {
    margin: 0;
  }
  @media (max-width: 1023px) {
    .body {
      grid-template-columns: minmax(0, 1fr) minmax(300px, 360px);
    }
  }
  @media (max-width: 767px) {
    .body {
      display: flex;
      flex-direction: column;
      overflow-y: auto;
    }
    .stage,
    .panel {
      flex: 0 0 auto;
      min-height: auto;
      overflow: visible;
    }
    .stage {
      padding: 8px;
    }
    .stage > :global(*) {
      box-sizing: border-box;
      width: 100%;
    }
    .panel {
      border-left: 0;
      border-top: 1px solid var(--rcord-border-subtle);
    }
    .bar-desktop {
      display: none;
    }
    .bar-mobile {
      display: block;
    }
    .views .ui-tab {
      min-height: 44px;
      padding: 6px 8px;
    }
    .top .ui-dialog-mark {
      display: none;
    }
    .toggle,
    .crumb {
      min-height: 44px;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .spinner {
      animation-duration: 2s;
    }
    .progress-meter > span {
      transition: none;
    }
  }
</style>
