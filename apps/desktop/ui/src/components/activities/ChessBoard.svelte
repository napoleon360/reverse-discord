<script lang="ts">
  import { tick, untrack } from "svelte";
  import { idSegment, request } from "../../lib/api";
  import type { Id } from "../../lib/api";
  import { saveBlob } from "../../lib/download";
  import { BOARD_THEMES, chessPrefs, updateChessPrefs } from "../../lib/games/chessPrefs";
  import type { BoardTheme } from "../../lib/games/chessPrefs";
  import {
    PREMOVES_MAX,
    PROMOTIONS,
    START_FEN,
    applyUci,
    arrowPath,
    boardPoint,
    captures,
    displaySan,
    legalTargets,
    lightSquare,
    markColor,
    moveRows,
    moveUci,
    needsPromotion,
    parseFen,
    parsePlies,
    pgnFileName,
    pieceKindName,
    pieceLabel,
    premoveTargets,
    sideName,
    spokenSan,
    squareIndex,
    squareName,
    stepSquare,
    toggleArrow,
    toggleHighlight,
  } from "../../lib/games/chessView";
  import type { Arrow, Highlight, MarkColor, PieceKind, Side, Squares } from "../../lib/games/chessView";
  import { chessSound, countdownTick, gameMuted, playGameSound, setGameMuted } from "../../lib/games/gameSounds";
  import { countdown, formatClock, gameRejection } from "../../lib/games/gameSync";
  import type { GameRecord, GameView } from "../../lib/games/gameSync";
  import Icon from "../Icon.svelte";
  import RcordSegmented from "../RcordSegmented.svelte";
  import RcordSwitch from "../RcordSwitch.svelte";
  import ChessPiece from "./ChessPiece.svelte";
  import TwoStepButton from "./TwoStepButton.svelte";

  type Props = {
    sessionId: Id;
    view: GameView;
    record: GameRecord;
    names: [string, string];
    compact: boolean;
    now: number;
    interactive: boolean;
    send: (payload: Record<string, unknown>) => boolean;
    announce: (text: string) => void;
  };
  type Pending = { uci: string; premove: boolean };
  type Drag = { from: number; pointerId: number; x: number; y: number; left: number; top: number; moved: boolean; reselect: boolean };
  type Clock = { white_ms: number; black_ms: number; running: Side | null };

  const LOW_MS = 10_000;
  const PENDING_MS = 2_000;
  const CLAIMS: Record<string, string> = {
    repetition: "Réclamer la nulle (triple répétition)",
    fifty_moves: "Réclamer la nulle (règle des 50 coups)",
  };
  const NAV_KEYS = ["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown", "Home", "End"];

  let { sessionId, view, record, names, compact, now, interactive, send, announce }: Props = $props();

  let root = $state<HTMLElement | null>(null);
  let grid = $state<HTMLElement | null>(null);
  let moveList = $state<HTMLElement | null>(null);
  let flipOverride = $state(false);
  let cursor = $state<number | null>(null);
  let selected = $state<number | null>(null);
  let drag = $state<Drag | null>(null);
  let hoverSquare = $state<number | null>(null);
  let pending = $state<{ rev: number; moves: Pending[] }>({ rev: -1, moves: [] });
  let promotion = $state<{ from: number; to: number } | null>(null);
  let arrows = $state<Arrow[]>([]);
  let highlights = $state<Highlight[]>([]);
  let focusSquare = $state(12);
  let settingsOpen = $state(false);
  let exportNote = $state<string | null>(null);
  let exportBusy = $state(false);
  let markStart: { square: number; color: MarkColor } | null = null;
  let seen: { round: number; length: number } | null = null;
  let lowWarned = "";
  let noteTimer: ReturnType<typeof setTimeout> | null = null;
  let lastRound = -1;
  let keyboard = $state(false);
  let lastPointer = 0;

  const raw = $derived<Record<string, unknown>>(view.board ?? {});
  const fen = $derived(typeof raw.fen === "string" ? raw.fen : START_FEN);
  const startFen = $derived(typeof raw.start_fen === "string" ? raw.start_fen : START_FEN);
  const whiteSeat = $derived(typeof raw.white === "number" ? raw.white : 0);
  const mySide = $derived<Side | null>(view.you === null ? null : view.you === whiteSeat ? "white" : "black");
  const flipped = $derived((mySide === "black") !== flipOverride);
  const plies = $derived(parsePlies(record.journal));
  const live = $derived(parseFen(fen));
  const over = $derived(raw.over === true || view.phase !== "playing");
  const legal = $derived(Array.isArray(raw.legal) ? raw.legal.filter((entry): entry is string => typeof entry === "string") : []);
  const serverPremoves = $derived(
    Array.isArray(raw.premoves) ? raw.premoves.filter((entry): entry is string => typeof entry === "string") : [],
  );
  const optimistic = $derived(pending.rev === record.rev ? pending.moves : []);
  const queued = $derived([...serverPremoves, ...optimistic.filter((entry) => entry.premove).map((entry) => entry.uci)]);
  const historyFen = $derived(cursor === null ? null : cursor < 0 ? startFen : (plies[cursor]?.fen ?? fen));
  const shownFen = $derived(historyFen ?? fen);
  const squares = $derived.by((): Squares => {
    if (historyFen !== null) {
      return parseFen(historyFen).squares;
    }
    let board = live.squares;
    for (const uci of serverPremoves) {
      board = applyUci(board, uci);
    }
    for (const entry of optimistic) {
      board = applyUci(board, entry.uci);
    }
    return board;
  });
  const canPlay = $derived(mySide !== null && !over && interactive && cursor === null);
  const myTurn = $derived(canPlay && live.turn === mySide && optimistic.length === 0);
  const targets = $derived.by((): number[] => {
    if (selected === null || !canPlay || mySide === null) {
      return [];
    }
    if (myTurn) {
      return legalTargets(legal, selected);
    }
    return $chessPrefs.premoves ? premoveTargets(squares, selected, mySide) : [];
  });
  const lastMove = $derived.by((): { from: number; to: number } | null => {
    const uci = cursor === null ? null : cursor >= 0 ? (plies[cursor]?.uci ?? null) : null;
    if (cursor === null) {
      const last = raw.last as { from?: unknown; to?: unknown } | null | undefined;
      const from = typeof last?.from === "string" ? squareIndex(last.from) : null;
      const to = typeof last?.to === "string" ? squareIndex(last.to) : null;
      return from === null || to === null ? null : { from, to };
    }
    if (uci === null) {
      return null;
    }
    const from = squareIndex(uci.slice(0, 2));
    const to = squareIndex(uci.slice(2, 4));
    return from === null || to === null ? null : { from, to };
  });
  const checkSquare = $derived.by((): number | null => {
    if (cursor === null) {
      return typeof raw.check === "string" ? squareIndex(raw.check) : null;
    }
    const san = cursor >= 0 ? (plies[cursor]?.san ?? "") : "";
    if (!san.includes("+") && !san.includes("#")) {
      return null;
    }
    const position = parseFen(historyFen ?? fen);
    const king = position.squares.findIndex((piece) => piece?.kind === "k" && piece.side === position.turn);
    return king === -1 ? null : king;
  });
  const premoveSquares = $derived(
    new Set(
      queued.flatMap((uci) => [squareIndex(uci.slice(0, 2)), squareIndex(uci.slice(2, 4))]).filter((square): square is number => square !== null),
    ),
  );
  const material = $derived(captures(squares));
  const clock = $derived.by((): Clock | null => {
    const value = raw.clock as Record<string, unknown> | null | undefined;
    if (typeof value !== "object" || value === null || typeof value.white_ms !== "number" || typeof value.black_ms !== "number") {
      return null;
    }
    const running = value.running === "white" || value.running === "black" ? value.running : null;
    return { white_ms: value.white_ms, black_ms: value.black_ms, running };
  });
  const firstMoveMs = $derived(over || typeof raw.first_move_ms !== "number" ? null : countdown(raw.first_move_ms, record, now, true));
  const bottom = $derived<Side>(flipped ? "black" : "white");
  const top = $derived<Side>(bottom === "white" ? "black" : "white");
  const rows = $derived(moveRows(plies));
  const currentPly = $derived(cursor ?? plies.length - 1);
  const ranksShown = $derived(flipped ? [0, 1, 2, 3, 4, 5, 6, 7] : [7, 6, 5, 4, 3, 2, 1, 0]);
  const filesShown = $derived(flipped ? [7, 6, 5, 4, 3, 2, 1, 0] : [0, 1, 2, 3, 4, 5, 6, 7]);
  const opponent = $derived<Side | null>(mySide === null ? null : mySide === "white" ? "black" : "white");
  let offerHeard = "";
  const drawOffer = $derived(raw.draw_offer === "white" || raw.draw_offer === "black" ? raw.draw_offer : null);
  const takeback = $derived(raw.takeback === "white" || raw.takeback === "black" ? raw.takeback : null);
  const claim = $derived(typeof raw.claim === "string" ? raw.claim : null);

  function seatOf(side: Side): number {
    return side === "white" ? whiteSeat : 1 - whiteSeat;
  }

  function nameFor(side: Side): string {
    return names[seatOf(side)] ?? sideName(side);
  }

  function clockOf(side: Side): number | null {
    if (clock === null) {
      return null;
    }
    const value = side === "white" ? clock.white_ms : clock.black_ms;
    return countdown(value, record, now, clock.running === side && !over);
  }

  function cellId(square: number): string {
    return `chess-${sessionId}-${square}`;
  }

  function cellLabel(square: number): string {
    const piece = squares[square] ?? null;
    const parts = [squareName(square)];
    parts.push(piece === null ? "vide" : pieceLabel(piece));
    if (selected === square) {
      parts.push("choisie");
    }
    if (targets.includes(square)) {
      parts.push(myTurn ? "coup possible" : "coup anticipé possible");
    }
    if (checkSquare === square) {
      parts.push("en échec");
    }
    return parts.join(", ");
  }

  function squareAt(clientX: number, clientY: number): number | null {
    if (grid === null) {
      return null;
    }
    const rect = grid.getBoundingClientRect();
    const x = Math.floor(((clientX - rect.left) / rect.width) * 8);
    const y = Math.floor(((clientY - rect.top) / rect.height) * 8);
    if (x < 0 || x > 7 || y < 0 || y > 7) {
      return null;
    }
    const file = flipped ? 7 - x : x;
    const rank = flipped ? y : 7 - y;
    return rank * 8 + file;
  }

  function place(clientX: number, clientY: number): { left: number; top: number } {
    const rect = grid?.getBoundingClientRect();
    if (rect === undefined || rect.width === 0) {
      return { left: 0, top: 0 };
    }
    return {
      left: Math.min(100, Math.max(0, ((clientX - rect.left) / rect.width) * 100)),
      top: Math.min(100, Math.max(0, ((clientY - rect.top) / rect.height) * 100)),
    };
  }

  function dispatch(from: number, to: number, kind: PieceKind | null): void {
    const premove = !myTurn;
    selected = null;
    promotion = null;
    if (premove && queued.length >= PREMOVES_MAX) {
      playGameSound("chess.illegal");
      announce("Cinq coups anticipés au plus.");
      return;
    }
    const uci = moveUci(from, to, kind);
    if (send({ type: premove ? "premove" : "move", uci })) {
      pending = { rev: record.rev, moves: [...optimistic, { uci, premove }] };
      if (premove) {
        playGameSound("chess.premove");
        announce(`Coup anticipé ${squareName(from)}–${squareName(to)} en file.`);
      }
    }
  }

  function commit(from: number, to: number): void {
    if (!targets.includes(to)) {
      selected = null;
      return;
    }
    if (needsPromotion(squares, from, to)) {
      if ($chessPrefs.autoQueen || !myTurn) {
        dispatch(from, to, "q");
      } else {
        promotion = { from, to };
        selected = null;
        void tick().then(() => root?.querySelector<HTMLButtonElement>("[data-testid='chess-promotion'] button")?.focus());
      }
      return;
    }
    dispatch(from, to, null);
  }

  function cancelPremoves(): boolean {
    if (queued.length === 0) {
      return false;
    }
    send({ type: "premove_cancel" });
    pending = { rev: -1, moves: [] };
    selected = null;
    announce("Coups anticipés annulés.");
    return true;
  }

  function activate(square: number): void {
    if (!canPlay) {
      return;
    }
    if (selected !== null && selected !== square && targets.includes(square)) {
      commit(selected, square);
      return;
    }
    const piece = squares[square] ?? null;
    if (piece !== null && piece.side === mySide) {
      selected = selected === square ? null : square;
      if (selected !== null) {
        announce(`${pieceLabel(piece)} en ${squareName(square)} choisi.`);
      }
      return;
    }
    selected = null;
  }

  function onPointerDown(event: PointerEvent): void {
    lastPointer = performance.now();
    keyboard = false;
    if (grid !== null && document.activeElement !== grid) {
      grid.focus({ preventScroll: true });
    }
    const square = squareAt(event.clientX, event.clientY);
    if (square === null) {
      return;
    }
    if (event.button === 2) {
      event.preventDefault();
      if (cancelPremoves()) {
        markStart = null;
        return;
      }
      selected = null;
      markStart = { square, color: markColor(event) };
      return;
    }
    if (event.button !== 0) {
      return;
    }
    arrows = [];
    highlights = [];
    promotion = null;
    focusSquare = square;
    if (!canPlay) {
      selected = null;
      return;
    }
    if (selected !== null && selected !== square && targets.includes(square)) {
      commit(selected, square);
      return;
    }
    const piece = squares[square] ?? null;
    if (piece !== null && piece.side === mySide) {
      const reselect = selected === square;
      selected = square;
      const spot = place(event.clientX, event.clientY);
      drag = { from: square, pointerId: event.pointerId, x: event.clientX, y: event.clientY, ...spot, moved: false, reselect };
      grid?.setPointerCapture(event.pointerId);
      event.preventDefault();
      return;
    }
    selected = null;
  }

  function onPointerMove(event: PointerEvent): void {
    if (drag === null || event.pointerId !== drag.pointerId) {
      return;
    }
    const moved = drag.moved || Math.hypot(event.clientX - drag.x, event.clientY - drag.y) > 4;
    drag = { ...drag, ...place(event.clientX, event.clientY), moved };
    hoverSquare = moved ? squareAt(event.clientX, event.clientY) : null;
  }

  function onPointerUp(event: PointerEvent): void {
    const square = squareAt(event.clientX, event.clientY);
    if (event.button === 2) {
      const start = markStart;
      markStart = null;
      if (start === null || square === null) {
        return;
      }
      if (square === start.square) {
        highlights = toggleHighlight(highlights, { square, color: start.color });
      } else {
        arrows = toggleArrow(arrows, { from: start.square, to: square, color: start.color });
      }
      return;
    }
    if (drag === null || event.pointerId !== drag.pointerId) {
      return;
    }
    const current = drag;
    drag = null;
    hoverSquare = null;
    if (grid?.hasPointerCapture(event.pointerId) === true) {
      grid.releasePointerCapture(event.pointerId);
    }
    if (current.moved) {
      if (square !== null && square !== current.from) {
        commit(current.from, square);
      }
      return;
    }
    if (current.reselect) {
      selected = null;
    }
  }

  function onPointerCancel(): void {
    drag = null;
    hoverSquare = null;
    markStart = null;
  }

  function escape(): boolean {
    if (promotion !== null) {
      promotion = null;
      return true;
    }
    if (cancelPremoves()) {
      return true;
    }
    if (selected !== null || arrows.length > 0 || highlights.length > 0) {
      selected = null;
      arrows = [];
      highlights = [];
      return true;
    }
    return false;
  }

  function onBoardKey(event: KeyboardEvent): void {
    if (NAV_KEYS.includes(event.key) && keyboard) {
      event.preventDefault();
      event.stopPropagation();
      focusSquare = stepSquare(focusSquare, event.key, flipped);
      return;
    }
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      activate(focusSquare);
      return;
    }
    if (event.key === "Escape" && escape()) {
      event.preventDefault();
      event.stopPropagation();
    }
  }

  function goTo(index: number | null): void {
    if (index === null || index >= plies.length - 1) {
      cursor = null;
    } else {
      cursor = Math.max(-1, index);
    }
    selected = null;
    promotion = null;
  }

  function step(delta: number): void {
    goTo(currentPly + delta);
  }

  function flip(): void {
    flipOverride = !flipOverride;
    announce(`Échiquier retourné : les ${sideName(flipped ? "black" : "white")} sont en bas.`);
  }

  function editable(target: EventTarget | null): boolean {
    const element = target as HTMLElement | null;
    return element !== null && (element.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(element.tagName));
  }

  function onWindowKey(event: KeyboardEvent): void {
    if (compact || root === null || editable(event.target) || event.ctrlKey || event.metaKey || event.altKey) {
      return;
    }
    const target = event.target as Node | null;
    const inside = target !== null && root.contains(target);
    if (!inside && target !== document.body) {
      return;
    }
    if (event.key === "x" || event.key === "X") {
      event.preventDefault();
      flip();
    } else if (event.key === "Escape" && inside && escape()) {
      event.preventDefault();
      event.stopPropagation();
    } else if (event.key === "ArrowLeft" || event.key === "ArrowRight") {
      event.preventDefault();
      step(event.key === "ArrowLeft" ? -1 : 1);
    } else if (event.key === "ArrowUp" || event.key === "Home") {
      event.preventDefault();
      goTo(-1);
    } else if (event.key === "ArrowDown" || event.key === "End") {
      event.preventDefault();
      goTo(null);
    }
  }

  function note(text: string): void {
    exportNote = text;
    if (noteTimer !== null) {
      clearTimeout(noteTimer);
    }
    noteTimer = setTimeout(() => {
      exportNote = null;
    }, 4_000);
  }

  async function fetchPgn(): Promise<string | null> {
    try {
      const body = await request<{ pgn?: unknown }>("GET", `/activities/${idSegment(sessionId)}/pgn`);
      return typeof body?.pgn === "string" ? body.pgn : null;
    } catch {
      return null;
    }
  }

  async function exportPgn(download: boolean): Promise<void> {
    if (exportBusy) {
      return;
    }
    exportBusy = true;
    const pgn = await fetchPgn();
    exportBusy = false;
    if (pgn === null) {
      note("PGN indisponible pour le moment : réessayez dans un instant.");
      return;
    }
    if (download) {
      saveBlob(new Blob([pgn], { type: "application/x-chess-pgn" }), pgnFileName(nameFor("white"), nameFor("black"), new Date()));
      note("PGN téléchargé.");
      return;
    }
    await copy(pgn, "PGN copié dans le presse-papiers.");
  }

  async function copy(text: string, done: string): Promise<void> {
    try {
      await navigator.clipboard.writeText(text);
      note(done);
    } catch {
      note("Copie refusée par le navigateur.");
    }
  }

  function leadOf(side: Side): number {
    return side === "white" ? material.advantage : -material.advantage;
  }

  $effect(() => {
    const round = view.round;
    if (round !== lastRound) {
      lastRound = round;
      untrack(() => {
        cursor = null;
        selected = null;
        promotion = null;
        pending = { rev: -1, moves: [] };
        arrows = [];
        highlights = [];
        focusSquare = mySide === "black" ? 52 : 12;
      });
    }
  });

  $effect(() => {
    const journal = record.journal;
    const round = view.round;
    untrack(() => {
      const previous = seen;
      seen = { round, length: journal.length };
      if (previous === null || previous.round !== round) {
        return;
      }
      if (journal.length < previous.length) {
        playGameSound("chess.move");
        announce("Coup repris : la position précédente est rétablie.");
        if (cursor !== null && cursor >= journal.length) {
          cursor = null;
        }
        return;
      }
      if (journal.length === previous.length) {
        return;
      }
      const ply = parsePlies(journal.slice(-1))[0];
      if (ply === undefined) {
        return;
      }
      playGameSound(chessSound(ply.san));
      announce(`${sideName(ply.color)} : ${spokenSan(ply.san)}${ply.premove ? " (coup anticipé)" : ""}.`);
    });
  });

  $effect(() => {
    const waiting = pending;
    if (waiting.moves.length === 0 || waiting.rev !== record.rev) {
      return;
    }
    const timer = setTimeout(() => {
      if (pending === waiting) {
        pending = { rev: -1, moves: [] };
        send({ type: "sync" });
      }
    }, PENDING_MS);
    return () => clearTimeout(timer);
  });

  $effect(() => {
    const rejected = $gameRejection;
    if (rejected !== null && rejected.sessionId === sessionId) {
      untrack(() => {
        pending = { rev: -1, moves: [] };
        selected = null;
      });
    }
  });

  $effect(() => {
    const incoming = mySide !== null && !over && (drawOffer === opponent || takeback === opponent);
    const key = incoming ? `${drawOffer ?? ""}:${takeback ?? ""}:${plies.length}` : "";
    if (key !== "" && key !== offerHeard) {
      untrack(() => playGameSound("chess.offer"));
    }
    offerHeard = key;
  });

  $effect(() => {
    if (mySide === null || clock === null || clock.running !== mySide || over) {
      return;
    }
    const left = clockOf(mySide);
    if (left !== null && left > 0 && left <= LOW_MS) {
      const key = `${view.match}:${view.round}`;
      untrack(() => countdownTick(`chess:${key}`, left));
      if (lowWarned !== key) {
        lowWarned = key;
        untrack(() => playGameSound("game.timer_low"));
      }
    }
  });

  $effect(() => {
    const index = currentPly;
    const list = moveList;
    if (list === null || compact) {
      return;
    }
    untrack(() => {
      void tick().then(() => {
        const item = list.querySelector<HTMLElement>(`[data-index="${index}"]`);
        if (item === null || list.scrollHeight <= list.clientHeight) {
          return;
        }
        const frame = list.getBoundingClientRect();
        const box = item.getBoundingClientRect();
        if (box.top < frame.top) {
          list.scrollTop -= frame.top - box.top;
        } else if (box.bottom > frame.bottom) {
          list.scrollTop += box.bottom - frame.bottom;
        }
      });
    });
  });
</script>

<svelte:window onkeydown={onWindowKey} />

{#snippet bar(side: Side)}
  {@const seat = seatOf(side)}
  {@const left = clockOf(side)}
  {@const taken = side === "white" ? material.white : material.black}
  {@const lead = leadOf(side)}
  {@const running = clock !== null && clock.running === side && !over}
  {@const turn = !over && live.turn === side}
  <div class="player" class:turn data-testid="chess-player" data-side={side}>
    <span class={`swatch ${side}`} aria-hidden="true"></span>
    <span class="who">
      <span class="name">{names[seat]}{view.you === seat ? " (vous)" : ""}</span>
      {#if !compact}
        <span class="taken" role="img" aria-label={`Pièces prises par les ${sideName(side)} : ${taken.length === 0 ? "aucune" : taken.map(pieceKindName).join(", ")}${lead > 0 ? `, avance de ${lead}` : ""}`} data-testid="chess-captured">
          {#each taken as kind, index (index)}
            <span class="mini" aria-hidden="true"><ChessPiece {kind} side={side === "white" ? "black" : "white"} /></span>
          {/each}
          {#if lead > 0}
            <span class="lead" data-testid="chess-advantage">+{lead}</span>
          {/if}
        </span>
      {/if}
    </span>
    {#if firstMoveMs !== null && turn && plies.filter((ply) => ply.color === side).length === 0}
      <span class="first" data-testid="chess-first-move" title="Premier coup à jouer avant la fin du compte à rebours, sinon la partie est annulée">
        Premier coup : {Math.ceil(firstMoveMs / 1000)} s
      </span>
    {/if}
    {#if left !== null}
      <span class="clock" class:running class:low={left <= LOW_MS} data-testid="chess-clock" data-side={side} role="timer" aria-label={`Pendule des ${sideName(side)} : ${formatClock(left)}`}>
        {formatClock(left)}
      </span>
    {:else if turn}
      <span class="ui-badge accent">Au trait</span>
    {/if}
  </div>
{/snippet}

<div
  class="chess"
  class:compact
  bind:this={root}
  data-board={$chessPrefs.theme}
  data-testid="chess"
  data-fen={shownFen}
  data-live={cursor === null}
  data-flipped={flipped}
  data-side={mySide ?? ""}
  data-turn={live.turn}
  data-plies={plies.length}
  data-premoves={queued.length}
>
  <div class="main">
    <div class="column" class:coords={$chessPrefs.coordinates && !compact}>
      {@render bar(top)}
      <div class="framed">
      {#if $chessPrefs.coordinates && !compact}
        <span class="ranks" aria-hidden="true">
          {#each ranksShown as rank (rank)}
            <span>{rank + 1}</span>
          {/each}
        </span>
      {/if}
      <div class="board-wrap">
        <div
          class="board"
          class:keyboard
          role="grid"
          tabindex="0"
          aria-label={`Échiquier, ${mySide === null ? "vue spectateur" : `vous jouez les ${sideName(mySide)}`}. Flèches pour choisir une case, Entrée pour jouer, Échap pour annuler, X pour retourner.`}
          aria-activedescendant={cellId(focusSquare)}
          bind:this={grid}
          data-testid="chess-board"
          onpointerdown={onPointerDown}
          onpointermove={onPointerMove}
          onpointerup={onPointerUp}
          onpointercancel={onPointerCancel}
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
                {@const mark = highlights.find((entry) => entry.square === square)}
                <div
                  class="square"
                  class:light={lightSquare(square)}
                  class:last={lastMove !== null && (lastMove.from === square || lastMove.to === square)}
                  class:selected={selected === square}
                  class:premove={cursor === null && premoveSquares.has(square)}
                  class:check={checkSquare === square}
                  class:hovered={hoverSquare === square && drag !== null}
                  class:focused={focusSquare === square}
                  class:lifted={drag !== null && drag.moved && drag.from === square}
                  role="gridcell"
                  id={cellId(square)}
                  aria-label={cellLabel(square)}
                  aria-selected={selected === square}
                  data-square={squareName(square)}
                  data-piece={piece === null ? "" : `${piece.side[0]}${piece.kind}`}
                  data-testid="chess-square"
                >
                  {#if mark !== undefined}
                    <span class={`mark ${mark.color}`} aria-hidden="true"></span>
                  {/if}
                  {#if piece !== null}
                    <span class="piece-slot" aria-hidden="true"><ChessPiece kind={piece.kind} side={piece.side} /></span>
                  {/if}
                  {#if $chessPrefs.legalMoves && targets.includes(square)}
                    <span class="hint" class:capture={piece !== null} class:pre={!myTurn} aria-hidden="true"></span>
                  {/if}
                </div>
              {/each}
            </div>
          {/each}
        </div>

        <svg class="arrows" viewBox="0 0 8 8" aria-hidden="true" data-testid="chess-arrows" data-count={arrows.length}>
          <defs>
            {#each ["red", "green", "blue", "yellow"] as color (color)}
              <marker id={`chess-head-${sessionId}-${color}`} class={`head ${color}`} viewBox="0 0 4 4" refX="2" refY="2" markerWidth="2.6" markerHeight="2.6" orient="auto">
                <path d="M0 0L4 2L0 4z" />
              </marker>
            {/each}
          </defs>
          {#each arrows as arrow (`${arrow.from}-${arrow.to}`)}
            {@const segments = arrowPath(arrow, flipped)}
            {#each segments as segment, index (index)}
              {@const last = index === segments.length - 1}
              {@const length = Math.hypot(segment.x2 - segment.x1, segment.y2 - segment.y1) || 1}
              {@const trim = last ? 0.32 : 0}
              <line
                class={`shaft ${arrow.color}`}
                x1={segment.x1}
                y1={segment.y1}
                x2={segment.x2 - ((segment.x2 - segment.x1) / length) * trim}
                y2={segment.y2 - ((segment.y2 - segment.y1) / length) * trim}
                marker-end={last ? `url(#chess-head-${sessionId}-${arrow.color})` : undefined}
              />
            {/each}
          {/each}
        </svg>

        {#if drag !== null && drag.moved}
          {@const piece = squares[drag.from] ?? null}
          {#if piece !== null}
            <span class="floating" style:left={`${drag.left}%`} style:top={`${drag.top}%`} aria-hidden="true">
              <ChessPiece kind={piece.kind} side={piece.side} />
            </span>
          {/if}
        {/if}

        {#if promotion !== null && mySide !== null}
          {@const point = boardPoint(promotion.to, flipped)}
          {@const fromTop = point.y < 4}
          <div
            class="promotion"
            class:bottom={!fromTop}
            style:left={`${(point.x - 0.5) * 12.5}%`}
            role="group"
            aria-label="Choisir la pièce de promotion"
            data-testid="chess-promotion"
          >
            {#each fromTop ? PROMOTIONS : [...PROMOTIONS].reverse() as kind (kind)}
              {@const target = promotion}
              <button
                type="button"
                class="promote"
                aria-label={`Promouvoir en ${pieceKindName(kind)}`}
                data-testid={`chess-promote-${kind}`}
                onclick={() => dispatch(target.from, target.to, kind)}
                onkeydown={(event) => {
                  if (event.key === "Escape") {
                    event.stopPropagation();
                    promotion = null;
                    grid?.focus();
                  }
                }}
              >
                <ChessPiece {kind} side={mySide} />
              </button>
            {/each}
            <button type="button" class="promote cancel" aria-label="Annuler la promotion" onclick={() => (promotion = null)}>
              <Icon name="close" size={16} />
            </button>
          </div>
        {/if}

        {#if cursor !== null}
          <div class="history-banner" role="status" data-testid="chess-history-banner">
            <span>Position historique</span>
            <button type="button" class="button-primary ui-compact" data-testid="chess-live" onclick={() => goTo(null)}>Revenir en direct</button>
          </div>
        {/if}
      </div>
      {#if $chessPrefs.coordinates && !compact}
        <span class="files" aria-hidden="true">
          {#each filesShown as file (file)}
            <span>{"abcdefgh"[file]}</span>
          {/each}
        </span>
      {/if}
      </div>
      {@render bar(bottom)}
    </div>
  </div>

  {#if !compact}
    <aside class="side" aria-label="Partie d'échecs">
      {#if mySide !== null && !over && drawOffer !== null && drawOffer === opponent}
        <div class="ui-alert offer" role="status" data-testid="chess-draw-offer">
          <span>{nameFor(drawOffer)} propose la nulle.</span>
          <span class="offer-actions">
            <button type="button" class="button-primary ui-compact" disabled={!interactive} data-testid="chess-draw-accept" onclick={() => send({ type: "draw_accept" })}>Accepter</button>
            <button type="button" class="button-quiet ui-compact" disabled={!interactive} data-testid="chess-draw-decline" onclick={() => send({ type: "draw_decline" })}>Refuser</button>
          </span>
        </div>
      {:else if drawOffer !== null && !over}
        <p class="ui-hint pending-offer" role="status" data-testid="chess-draw-pending">
          {drawOffer === mySide ? "Proposition de nulle envoyée." : `${nameFor(drawOffer)} propose la nulle.`}
        </p>
      {/if}
      {#if mySide !== null && !over && takeback !== null && takeback === opponent}
        <div class="ui-alert offer" role="status" data-testid="chess-takeback-offer">
          <span>{nameFor(takeback)} demande à reprendre son dernier coup.</span>
          <span class="offer-actions">
            <button type="button" class="button-primary ui-compact" disabled={!interactive} data-testid="chess-takeback-accept" onclick={() => send({ type: "takeback_accept" })}>Accepter</button>
            <button type="button" class="button-quiet ui-compact" disabled={!interactive} data-testid="chess-takeback-decline" onclick={() => send({ type: "takeback_decline" })}>Refuser</button>
          </span>
        </div>
      {:else if takeback !== null && !over}
        <p class="ui-hint pending-offer" role="status" data-testid="chess-takeback-pending">
          {takeback === mySide ? "Demande de reprise envoyée." : `${nameFor(takeback)} demande une reprise.`}
        </p>
      {/if}

      <div class="moves-head">
        <h3>Coups</h3>
        <div class="nav" role="group" aria-label="Parcourir la partie">
          <button type="button" class="tool" title="Premier coup" aria-label="Position de départ" disabled={currentPly < 0} data-testid="chess-first" onclick={() => goTo(-1)}>
            <Icon name="skip-back" size={16} />
          </button>
          <button type="button" class="tool" title="Coup précédent" aria-label="Coup précédent" disabled={currentPly < 0} data-testid="chess-prev" onclick={() => step(-1)}>
            <Icon name="chevron-left" size={16} />
          </button>
          <button type="button" class="tool" title="Coup suivant" aria-label="Coup suivant" disabled={cursor === null} data-testid="chess-next" onclick={() => step(1)}>
            <Icon name="chevron-right" size={16} />
          </button>
          <button type="button" class="tool" title="Dernier coup" aria-label="Dernier coup, en direct" disabled={cursor === null} data-testid="chess-last" onclick={() => goTo(null)}>
            <Icon name="skip-forward" size={16} />
          </button>
          <button type="button" class="tool" title="Retourner l'échiquier (X)" aria-label="Retourner l'échiquier" aria-pressed={flipOverride} data-testid="chess-flip" onclick={flip}>
            <Icon name="refresh" size={16} />
          </button>
        </div>
      </div>
      <ol class="moves" bind:this={moveList} data-testid="chess-moves">
        {#each rows as row (row.number)}
          <li class="move-row">
            <span class="number">{row.number}.</span>
            {#each [row.white, row.black] as index, slot (slot)}
              {#if index === null}
                <span class="ply empty">{slot === 0 ? "…" : ""}</span>
              {:else}
                {@const ply = plies[index]}
                {#if ply !== undefined}
                  {@const shown = displaySan(ply.san, ply.color, $chessPrefs.figurines)}
                  <button
                    type="button"
                    class="ply"
                    aria-current={currentPly === index ? "step" : undefined}
                    aria-label={`${shown}, ${row.number}${ply.color === "white" ? "" : "…"} ${sideName(ply.color)} : ${spokenSan(ply.san)}`}
                    data-testid="chess-ply"
                    data-index={index}
                    data-san={ply.san}
                    onclick={() => goTo(index)}
                  >
                    {shown}
                  </button>
                {/if}
              {/if}
            {/each}
          </li>
        {:else}
          <li class="empty-moves">Aucun coup pour l'instant.</li>
        {/each}
      </ol>

      {#if mySide !== null && !over}
        <div class="actions" data-testid="chess-actions">
          <button
            type="button"
            class="button-quiet ui-compact"
            disabled={!interactive || raw.can_offer_draw !== true}
            data-testid="chess-draw"
            onclick={() => send({ type: "draw_offer" })}
          >
            Proposer la nulle
          </button>
          {#if claim !== null}
            <button type="button" class="button-primary ui-compact" disabled={!interactive} data-testid="chess-claim" onclick={() => send({ type: "draw_claim" })}>
              {CLAIMS[claim] ?? "Réclamer la nulle"}
            </button>
          {/if}
          {#if raw.takeback_enabled === true}
            <button
              type="button"
              class="button-quiet ui-compact"
              disabled={!interactive || raw.can_take_back !== true}
              data-testid="chess-takeback"
              onclick={() => send({ type: "takeback" })}
            >
              Reprendre mon coup
            </button>
          {/if}
          {#if raw.abortable === true}
            <TwoStepButton label="Annuler la partie" confirmLabel="Confirmer l'annulation" testid="chess-abort" disabled={!interactive} onconfirm={() => send({ type: "abort" })} />
          {:else}
            <TwoStepButton label="Abandonner" confirmLabel="Confirmer l'abandon" testid="game-resign" disabled={!interactive} onconfirm={() => send({ type: "resign" })} />
          {/if}
        </div>
      {/if}

      <div class="export">
        <button type="button" class="button-quiet ui-compact" disabled={exportBusy} data-testid="chess-copy-pgn" onclick={() => void exportPgn(false)}>
          <Icon name="copy" size={14} /> Copier le PGN
        </button>
        <button type="button" class="button-quiet ui-compact" disabled={exportBusy} data-testid="chess-download-pgn" onclick={() => void exportPgn(true)}>
          <Icon name="download" size={14} /> Télécharger le PGN
        </button>
        <button type="button" class="button-quiet ui-compact" data-testid="chess-copy-fen" onclick={() => void copy(shownFen, "FEN copié dans le presse-papiers.")}>
          <Icon name="copy" size={14} /> Copier le FEN
        </button>
        {#if exportNote !== null}
          <p class="ui-hint note" role="status" data-testid="chess-export-note">{exportNote}</p>
        {/if}
      </div>

      <div class="settings">
        <button
          type="button"
          class="button-quiet ui-compact settings-toggle"
          aria-expanded={settingsOpen}
          aria-controls={`chess-settings-${sessionId}`}
          data-testid="chess-settings-toggle"
          onclick={() => (settingsOpen = !settingsOpen)}
        >
          <Icon name="settings" size={14} /> Réglages de l'échiquier
        </button>
        {#if settingsOpen}
          <div class="settings-body" id={`chess-settings-${sessionId}`} data-testid="chess-settings">
            <div class="themes">
              <p class="themes-title" id={`chess-themes-${sessionId}`}>Thème du plateau</p>
              <RcordSegmented
                value={$chessPrefs.theme}
                options={BOARD_THEMES.map((theme) => ({ value: theme.value, label: theme.label, testid: `chess-theme-${theme.value}` }))}
                labelledby={`chess-themes-${sessionId}`}
                compact
                onchange={(theme: BoardTheme) => updateChessPrefs({ theme })}
              >
                {#snippet item(option)}
                  <span class={`theme-swatch ${option.value}`} aria-hidden="true"></span>
                  {option.label}
                {/snippet}
              </RcordSegmented>
            </div>
            <RcordSwitch checked={$chessPrefs.coordinates} label="Coordonnées" testid="chess-pref-coordinates" onchange={(value) => updateChessPrefs({ coordinates: value })} />
            <RcordSwitch checked={$chessPrefs.legalMoves} label="Afficher les coups légaux" testid="chess-pref-legal" onchange={(value) => updateChessPrefs({ legalMoves: value })} />
            <RcordSwitch checked={$chessPrefs.figurines} label="Notation à figurines" testid="chess-pref-figurines" onchange={(value) => updateChessPrefs({ figurines: value })} />
            <RcordSwitch checked={$chessPrefs.autoQueen} label="Toujours promouvoir en Dame" testid="chess-pref-queen" onchange={(value) => updateChessPrefs({ autoQueen: value })} />
            <RcordSwitch
              checked={$chessPrefs.premoves}
              label="Activer les coups anticipés"
              hint="Jouez pendant le tour adverse ; clic droit ou Échap pour annuler."
              testid="chess-pref-premoves"
              onchange={(value) => updateChessPrefs({ premoves: value })}
            />
            <RcordSwitch checked={!$gameMuted} label="Sons" testid="chess-pref-sounds" onchange={(value) => setGameMuted(!value)} />
          </div>
        {/if}
      </div>
    </aside>
  {/if}
</div>

<style>
  .chess {
    --rcord-board-light: #ebecd0;
    --rcord-board-dark: #739552;
    --rcord-board-last: rgba(255, 221, 51, 0.45);
    --rcord-board-selected: rgba(255, 221, 51, 0.65);
    --rcord-board-premove: rgba(214, 48, 49, 0.55);
    --rcord-board-hint: rgba(20, 20, 20, 0.2);
    --rcord-board-hint-pre: rgba(150, 20, 20, 0.35);
    --rcord-board-check: rgba(230, 20, 20, 0.9);
    --rcord-board-hover: rgba(255, 255, 255, 0.65);
    --rcord-board-focus: #1d4ed8;
    --rcord-mark-red: rgba(235, 97, 80, 0.82);
    --rcord-mark-green: rgba(120, 180, 40, 0.82);
    --rcord-mark-blue: rgba(60, 140, 220, 0.82);
    --rcord-mark-yellow: rgba(240, 175, 0, 0.82);
    --rcord-piece-white: #fbfaf7;
    --rcord-piece-white-edge: #23211e;
    --rcord-piece-black: #2c2a27;
    --rcord-piece-black-edge: #0e0d0c;
    --rcord-piece-black-detail: #d8d3ca;
    --rcord-piece-shadow: rgba(0, 0, 0, 0.35);
    display: flex;
    flex: 1;
    gap: 12px;
    min-width: 0;
    min-height: 0;
    padding: 8px 12px 12px;
  }
  .chess[data-board="wood"] {
    --rcord-board-light: #ecd3a8;
    --rcord-board-dark: #a9784b;
    --rcord-board-focus: #0f3d91;
  }
  .chess[data-board="slate"] {
    --rcord-board-light: #d7dde3;
    --rcord-board-dark: #6f8193;
    --rcord-board-focus: #7c2d12;
  }
  .chess.compact {
    gap: 0;
    padding: 2px;
  }
  .main {
    display: flex;
    flex: 1;
    justify-content: center;
    min-width: 0;
    min-height: 0;
    container-type: size;
  }
  .column {
    display: flex;
    flex-direction: column;
    gap: 6px;
    width: min(100cqw, calc(100cqh - 92px), 720px);
  }
  .compact .column {
    gap: 2px;
    width: min(100cqw, calc(100cqh - 52px));
  }
  .player {
    display: flex;
    flex: none;
    align-items: center;
    gap: 8px;
    min-width: 0;
    min-height: 40px;
  }
  .compact .player {
    min-height: 24px;
  }
  .swatch {
    flex: none;
    width: 14px;
    height: 14px;
    border: 1px solid var(--rcord-border-strong);
    border-radius: var(--rcord-radius-xs);
    background-color: var(--rcord-piece-white);
  }
  .swatch.black {
    background-color: var(--rcord-piece-black);
  }
  .player.turn .swatch {
    outline: 2px solid var(--rcord-text-accent);
    outline-offset: 1px;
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
  .compact .name {
    font-size: var(--rcord-font-size-xs);
  }
  .taken {
    display: flex;
    align-items: center;
    min-height: 16px;
  }
  .mini {
    display: inline-block;
    width: 16px;
    height: 16px;
    margin-right: -5px;
  }
  .lead {
    margin-left: 8px;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
    font-weight: var(--rcord-font-weight-semibold);
  }
  .first {
    flex: none;
    padding: 2px 8px;
    border-radius: var(--rcord-radius-pill);
    background-color: var(--rcord-bg-warning-soft);
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-xs);
    font-weight: var(--rcord-font-weight-semibold);
    font-variant-numeric: tabular-nums;
  }
  .clock {
    flex: none;
    min-width: 84px;
    padding: 4px 10px;
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-surface-inset);
    color: var(--rcord-text-muted);
    font-family: var(--rcord-font-mono);
    font-size: var(--rcord-font-size-lg);
    font-weight: var(--rcord-font-weight-bold);
    font-variant-numeric: tabular-nums;
    text-align: right;
  }
  .compact .clock {
    min-width: 56px;
    padding: 1px 6px;
    font-size: var(--rcord-font-size-sm);
  }
  .clock.running {
    background-color: var(--rcord-text-strong);
    color: var(--rcord-surface-raised);
  }
  .clock.running.low {
    background-color: var(--rcord-danger);
    color: var(--rcord-text-on-accent);
  }
  .board-wrap {
    position: relative;
    width: 100%;
    aspect-ratio: 1;
  }
  .board {
    display: grid;
    grid-template-columns: repeat(8, 1fr);
    grid-template-rows: repeat(8, 1fr);
    width: 100%;
    height: 100%;
    overflow: hidden;
    border-radius: var(--rcord-radius-sm);
    container-type: inline-size;
    touch-action: none;
    user-select: none;
    -webkit-user-select: none;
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
  .square.premove::before {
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
  .square.premove::before {
    background-color: var(--rcord-board-premove);
  }
  .square.check {
    background-image: radial-gradient(circle, var(--rcord-board-check) 0%, transparent 72%);
  }
  .square.hovered {
    box-shadow: inset 0 0 0 4px var(--rcord-board-hover);
  }
  .board.keyboard:focus .square.focused {
    box-shadow: inset 0 0 0 3px var(--rcord-board-focus);
  }
  .mark {
    position: absolute;
    inset: 0;
  }
  .mark.red {
    background-color: var(--rcord-mark-red);
  }
  .mark.green {
    background-color: var(--rcord-mark-green);
  }
  .mark.blue {
    background-color: var(--rcord-mark-blue);
  }
  .mark.yellow {
    background-color: var(--rcord-mark-yellow);
  }
  .piece-slot {
    position: absolute;
    inset: 4%;
    z-index: 1;
  }
  .square.lifted .piece-slot {
    opacity: 0.3;
  }
  .hint {
    position: absolute;
    top: 50%;
    left: 50%;
    z-index: 2;
    width: 32%;
    height: 32%;
    border-radius: 50%;
    background-color: var(--rcord-board-hint);
    pointer-events: none;
    transform: translate(-50%, -50%);
  }
  .hint.pre {
    background-color: var(--rcord-board-hint-pre);
  }
  .hint.capture {
    width: 92%;
    height: 92%;
    border: 0.8cqw solid var(--rcord-board-hint);
    background-color: transparent;
  }
  .hint.capture.pre {
    border-color: var(--rcord-board-hint-pre);
  }
  .framed {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
  }
  .coords .framed {
    grid-template-columns: 16px minmax(0, 1fr);
    grid-template-rows: auto 16px;
  }
  .ranks,
  .files {
    display: flex;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-2xs);
    font-weight: var(--rcord-font-weight-semibold);
    font-variant-numeric: tabular-nums;
    pointer-events: none;
  }
  .ranks {
    flex-direction: column;
  }
  .files {
    grid-column: 2;
  }
  .ranks span,
  .files span {
    display: flex;
    flex: 1;
    align-items: center;
    justify-content: center;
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
    opacity: 0.85;
  }
  .shaft.red,
  .head.red {
    stroke: var(--rcord-mark-red);
    fill: var(--rcord-mark-red);
  }
  .shaft.green,
  .head.green {
    stroke: var(--rcord-mark-green);
    fill: var(--rcord-mark-green);
  }
  .shaft.blue,
  .head.blue {
    stroke: var(--rcord-mark-blue);
    fill: var(--rcord-mark-blue);
  }
  .shaft.yellow,
  .head.yellow {
    stroke: var(--rcord-mark-yellow);
    fill: var(--rcord-mark-yellow);
  }
  .head path {
    stroke: none;
  }
  .floating {
    position: absolute;
    z-index: 4;
    width: 13.5%;
    height: 13.5%;
    pointer-events: none;
    transform: translate(-50%, -50%);
  }
  .promotion {
    position: absolute;
    top: 0;
    z-index: 5;
    display: flex;
    flex-direction: column;
    width: 12.5%;
    overflow: hidden;
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-surface-raised);
    box-shadow: var(--rcord-shadow-lg);
  }
  .promotion.bottom {
    top: auto;
    bottom: 0;
  }
  .promote {
    display: flex;
    align-items: center;
    justify-content: center;
    aspect-ratio: 1;
    padding: 6%;
    border: 0;
    background-color: var(--rcord-surface-raised);
    color: var(--rcord-text-muted);
    cursor: pointer;
  }
  .promote:hover,
  .promote:focus-visible {
    background-color: var(--rcord-state-hover);
  }
  .promote:focus-visible {
    outline: 2px solid var(--rcord-focus-ring);
    outline-offset: -2px;
  }
  .promote.cancel {
    aspect-ratio: auto;
    min-height: 28px;
  }
  .history-banner {
    position: absolute;
    top: 8px;
    left: 50%;
    z-index: 6;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 4px 4px 4px 12px;
    border-radius: var(--rcord-radius-pill);
    background-color: var(--rcord-surface-raised);
    color: var(--rcord-text-strong);
    font-size: var(--rcord-font-size-sm);
    font-weight: var(--rcord-font-weight-semibold);
    white-space: nowrap;
    box-shadow: var(--rcord-shadow-md);
    transform: translateX(-50%);
  }
  .side {
    display: flex;
    flex: none;
    flex-direction: column;
    gap: 10px;
    width: 300px;
    min-height: 0;
    overflow-y: auto;
  }
  .offer {
    flex-direction: column;
  }
  .offer-actions {
    display: flex;
    gap: 6px;
  }
  .pending-offer {
    margin: 0;
  }
  .moves-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .moves-head h3 {
    margin: 0;
    color: var(--rcord-text-faint);
    font-size: var(--rcord-font-size-xs);
    font-weight: var(--rcord-font-weight-bold);
    letter-spacing: var(--rcord-letter-spacing-caps);
    text-transform: uppercase;
  }
  .nav {
    display: flex;
    gap: 2px;
  }
  .tool {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 32px;
    height: 32px;
    border: 0;
    border-radius: var(--rcord-radius-md);
    background-color: transparent;
    color: var(--rcord-text-normal);
    cursor: pointer;
    transition: background-color var(--rcord-transition);
  }
  .tool:hover:not(:disabled),
  .tool[aria-pressed="true"] {
    background-color: var(--rcord-state-hover);
    color: var(--rcord-text-strong);
  }
  .tool:disabled {
    opacity: var(--rcord-state-disabled-opacity);
    cursor: not-allowed;
  }
  .moves {
    display: flex;
    flex: 1 1 160px;
    flex-direction: column;
    min-height: 120px;
    margin: 0;
    padding: 4px;
    overflow-y: auto;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-surface-inset);
    list-style: none;
  }
  .move-row {
    display: grid;
    grid-template-columns: 36px 1fr 1fr;
    align-items: center;
    gap: 2px;
  }
  .number {
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-xs);
    font-variant-numeric: tabular-nums;
  }
  .ply {
    min-width: 0;
    padding: 3px 6px;
    border: 0;
    border-radius: var(--rcord-radius-sm);
    background-color: transparent;
    color: var(--rcord-text-normal);
    font-size: var(--rcord-font-size-sm);
    font-variant-emoji: text;
    font-weight: var(--rcord-font-weight-semibold);
    text-align: left;
    cursor: pointer;
  }
  .ply:hover {
    background-color: var(--rcord-state-hover);
  }
  .ply[aria-current="step"] {
    background-color: var(--rcord-bg-accent-soft);
    color: var(--rcord-text-strong);
  }
  .ply.empty {
    color: var(--rcord-text-muted);
    cursor: default;
  }
  .empty-moves {
    padding: 8px;
    color: var(--rcord-text-muted);
    font-size: var(--rcord-font-size-sm);
  }
  .actions,
  .export {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .note {
    flex-basis: 100%;
    margin: 0;
  }
  .settings {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .settings-toggle {
    align-self: flex-start;
  }
  .settings-body {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 10px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-md);
  }
  .themes-title {
    margin: 0 0 6px;
    padding: 0;
    color: var(--rcord-text-faint);
    font-size: var(--rcord-font-size-xs);
    font-weight: var(--rcord-font-weight-bold);
    letter-spacing: var(--rcord-letter-spacing-caps);
    text-transform: uppercase;
  }
  .themes {
    display: flex;
    flex-direction: column;
  }
  .theme-swatch {
    flex: none;
    width: 16px;
    height: 16px;
    border-radius: var(--rcord-radius-xs);
    background-image: linear-gradient(135deg, var(--rcord-board-light) 50%, var(--rcord-board-dark) 50%);
  }
  .theme-swatch.green {
    --rcord-board-light: #ebecd0;
    --rcord-board-dark: #739552;
  }
  .theme-swatch.wood {
    --rcord-board-light: #ecd3a8;
    --rcord-board-dark: #a9784b;
  }
  .theme-swatch.slate {
    --rcord-board-light: #d7dde3;
    --rcord-board-dark: #6f8193;
  }
  @media (max-width: 767px) {
    .chess {
      flex-direction: column;
      padding: 6px;
    }
    .chess.compact {
      flex-direction: row;
    }
    .main {
      flex: none;
      container-type: inline-size;
    }
    .compact .main {
      flex: 1;
      container-type: size;
    }
    .column {
      width: 100cqw;
    }
    .side {
      width: auto;
      overflow: visible;
    }
    .moves {
      max-height: 180px;
    }
    .tool {
      width: 44px;
      height: 44px;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .tool {
      transition: none;
    }
  }
</style>
