import assert from "node:assert/strict";
import { test } from "node:test";
import { activityLinkOnly, gameResultIdsIn } from "../src/lib/activityState.ts";
import {
  START_FEN,
  applyUci,
  arrowPath,
  captures,
  displaySan,
  legalTargets,
  markColor,
  moveRows,
  needsPromotion,
  parseFen,
  parsePlies,
  pgnFileName,
  premoveTargets,
  spokenSan,
  squareIndex,
  squareName,
  stepSquare,
  timeControlFamily,
  timeControlLabel,
  toggleArrow,
  toggleHighlight,
} from "../src/lib/games/chessView.ts";
import { describeColumn, landingRow, nextColumn, parseConnect4 } from "../src/lib/games/connect4View.ts";
import { chessSound } from "../src/lib/games/chessSound.ts";
import {
  countdown,
  describeGameError,
  describeRejection,
  endingText,
  holdsLiveSeat,
  formatClock,
  isGameActivity,
  mergeGameState,
  parseView,
  roundNumber,
  scoreText,
} from "../src/lib/games/gameSync.ts";
import type { GameRecord } from "../src/lib/games/gameSync.ts";
import { sharedModule } from "./support/render.ts";

const { DEFAULT_CHESS_PREFS, readChessPrefs } = await sharedModule<typeof import("../src/lib/games/chessPrefs.ts")>("lib/games/chessPrefs");

function game(round: number, from: number, entries: unknown[], extra: Record<string, unknown> = {}): Record<string, unknown> {
  return {
    kind: "chess",
    phase: "playing",
    options: { series: "bo3", opening: "host", announce: true, rules: { base_s: 300, increment_s: 2 } },
    seats: ["1", "2"],
    you: 0,
    starter: 0,
    match: 1,
    round,
    series_rounds: 3,
    rounds: [],
    score: [0, 0],
    rematch: [false, false],
    result: null,
    concluded: null,
    next_round_ms: null,
    board: { fen: START_FEN, white: 0 },
    journal: { round, from, entries },
    ...extra,
  };
}

function merged(previous: GameRecord | undefined, rev: number, value: Record<string, unknown>, now = 0) {
  const result = mergeGameState(previous, { session_id: "9", rev, game: value }, now);
  assert.ok(result !== null);
  return result;
}

test("a game state appends its journal delta and ignores stale revisions", () => {
  const first = merged(undefined, 1, game(1, 0, [{ uci: "e2e4" }]));
  assert.equal(first.changed, true);
  assert.equal(first.sync, false);
  assert.deepEqual(first.record.journal, [{ uci: "e2e4" }]);
  const second = merged(first.record, 2, game(1, 1, [{ uci: "e7e5" }, { uci: "g1f3" }]));
  assert.deepEqual(
    second.record.journal.map((entry) => entry.uci),
    ["e2e4", "e7e5", "g1f3"],
  );
  const stale = merged(second.record, 2, game(1, 0, []));
  assert.equal(stale.changed, false);
  assert.equal(stale.record, second.record);
  const older = merged(second.record, 1, game(1, 0, []));
  assert.equal(older.changed, false);
});

test("a takeback truncates the journal and a new round restarts it", () => {
  const start = merged(undefined, 1, game(1, 0, [{ uci: "e2e4" }, { uci: "e7e5" }, { uci: "g1f3" }]));
  const undone = merged(start.record, 2, game(1, 2, []));
  assert.deepEqual(
    undone.record.journal.map((entry) => entry.uci),
    ["e2e4", "e7e5"],
  );
  const next = merged(undone.record, 3, game(2, 0, []));
  assert.deepEqual(next.record.journal, []);
  assert.equal(next.record.journalRound, 2);
});

test("a gap in the journal asks for a full sync instead of guessing", () => {
  const start = merged(undefined, 1, game(1, 0, [{ uci: "e2e4" }]));
  const gap = merged(start.record, 2, game(1, 3, [{ uci: "b1c3" }]));
  assert.equal(gap.sync, true);
  assert.deepEqual(gap.record.journal, start.record.journal);
  const cold = merged(undefined, 1, game(4, 2, [{ uci: "d2d4" }]));
  assert.equal(cold.sync, true);
  const full = merged(gap.record, 3, game(1, 0, [{ uci: "e2e4" }, { uci: "e7e5" }, { uci: "f1c4" }, { uci: "b1c3" }]));
  assert.equal(full.sync, false);
  assert.equal(full.record.journal.length, 4);
});

test("unknown or malformed game states are refused", () => {
  assert.equal(mergeGameState(undefined, { session_id: "9", rev: 1, game: { kind: "go", phase: "playing" } }, 0), null);
  assert.equal(mergeGameState(undefined, { session_id: "9", rev: 1, game: { kind: "chess", phase: "dancing" } }, 0), null);
  assert.equal(parseView(null), null);
  const view = parseView(game(1, 0, [], { score: [3, "x"], rematch: "no", series_rounds: "3" }));
  assert.ok(view !== null);
  assert.deepEqual(view.score, [0, 0]);
  assert.deepEqual(view.rematch, [false, false]);
  assert.equal(view.series_rounds, 1);
});

test("clocks count down from the moment the state arrived and show tenths under 20 seconds", () => {
  const record = merged(undefined, 1, game(1, 0, []), 1_000).record;
  assert.equal(countdown(60_000, record, 3_500, true), 57_500);
  assert.equal(countdown(60_000, record, 3_500, false), 60_000);
  assert.equal(countdown(1_000, record, 9_000, true), 0);
  assert.equal(countdown(null, record, 9_000, true), null);
  assert.equal(formatClock(600_000), "10:00");
  assert.equal(formatClock(59_999), "0:59");
  assert.equal(formatClock(20_999), "0:20");
  assert.equal(formatClock(20_000), "0:20");
  assert.equal(formatClock(19_950), "0:19,9");
  assert.equal(formatClock(3_049), "0:03,0");
  assert.equal(formatClock(-5), "0:00,0");
  assert.equal(formatClock(3_725_000), "1:02:05");
});

test("scores in half points, round numbers and French wording", () => {
  assert.equal(scoreText(4), "2");
  assert.equal(scoreText(3), "1,5");
  assert.equal(scoreText(0), "0");
  const view = parseView(game(1, 0, [], { rounds: [{ winner: 0, reason: "checkmate", aborted: false, starter: 0, moves: 9 }] }));
  assert.ok(view !== null);
  assert.equal(roundNumber(view), 2);
  assert.equal(roundNumber({ ...view, phase: "round_over" }), 1);
  assert.equal(describeGameError("column_full"), "Cette colonne est pleine.");
  assert.equal(describeGameError("never_heard_of"), "Action refusée par la partie.");
  assert.equal(describeRejection({ error: null, reason: "rate_limited" }), "Trop d'actions d'un coup : patientez un instant puis rejouez.");
  assert.equal(describeRejection({ error: "illegal_move", reason: "game" }), "Coup illégal.");
  assert.equal(holdsLiveSeat(view), true);
  assert.equal(holdsLiveSeat({ ...view, you: null }), false);
  assert.equal(holdsLiveSeat({ ...view, phase: "match_over" }), false);
  assert.equal(endingText("timeout_vs_insufficient"), "temps écoulé contre matériel insuffisant");
  assert.equal(isGameActivity("rcord:chess"), true);
  assert.equal(isGameActivity("rcord:connect4"), true);
  assert.equal(isGameActivity("rcord:whiteboard"), false);
});

test("FEN parsing, squares and move application with castling, en passant and promotion", () => {
  const start = parseFen(START_FEN);
  assert.equal(start.turn, "white");
  assert.deepEqual(start.squares[squareIndex("e1") ?? -1], { side: "white", kind: "k" });
  assert.deepEqual(start.squares[squareIndex("d8") ?? -1], { side: "black", kind: "q" });
  assert.equal(squareName(0), "a1");
  assert.equal(squareName(63), "h8");
  assert.equal(squareIndex("z9"), null);
  const castled = applyUci(parseFen("r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1").squares, "e1g1");
  assert.equal(castled[squareIndex("g1") ?? -1]?.kind, "k");
  assert.equal(castled[squareIndex("f1") ?? -1]?.kind, "r");
  assert.equal(castled[squareIndex("h1") ?? -1], null);
  const long = applyUci(parseFen("r3k2r/8/8/8/8/8/8/R3K2R b KQkq - 0 1").squares, "e8c8");
  assert.equal(long[squareIndex("d8") ?? -1]?.kind, "r");
  const passant = applyUci(parseFen("4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 1").squares, "e5d6");
  assert.equal(passant[squareIndex("d5") ?? -1], null);
  assert.equal(passant[squareIndex("d6") ?? -1]?.kind, "p");
  const promoted = applyUci(parseFen("8/P3k3/8/8/8/8/8/4K3 w - - 0 1").squares, "a7a8n");
  assert.deepEqual(promoted[squareIndex("a8") ?? -1], { side: "white", kind: "n" });
  assert.equal(needsPromotion(parseFen("8/P3k3/8/8/8/8/8/4K3 w - - 0 1").squares, squareIndex("a7") ?? -1, squareIndex("a8") ?? -1), true);
  assert.equal(needsPromotion(start.squares, squareIndex("e2") ?? -1, squareIndex("e4") ?? -1), false);
});

test("captured pieces and material count promotions without inventing captures", () => {
  const even = captures(parseFen(START_FEN).squares);
  assert.deepEqual(even, { white: [], black: [], advantage: 0 });
  const lopsided = captures(parseFen("rnb1kbnr/pppp1ppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1").squares);
  assert.deepEqual(lopsided.white, ["p", "q"]);
  assert.deepEqual(lopsided.black, []);
  assert.equal(lopsided.advantage, 10);
  const promotedQueen = captures(parseFen("4k3/8/8/8/8/8/8/QQ2K3 w - - 0 1").squares);
  assert.equal(promotedQueen.black.filter((kind) => kind === "p").length, 7);
});

test("legal targets come from the server list and premove targets follow piece geometry", () => {
  const legal = ["e2e3", "e2e4", "g1f3", "g1h3", "e7e8q", "e7e8n"];
  assert.deepEqual(legalTargets(legal, squareIndex("e2") ?? -1).sort(), [squareIndex("e3"), squareIndex("e4")].sort());
  assert.deepEqual(legalTargets(legal, squareIndex("e7") ?? -1), [squareIndex("e8")]);
  const board = parseFen(START_FEN).squares;
  const knight = premoveTargets(board, squareIndex("g1") ?? -1, "white").map(squareName);
  assert.deepEqual(knight.sort(), ["e2", "f3", "h3"]);
  const pawn = premoveTargets(board, squareIndex("e2") ?? -1, "white").map(squareName).sort();
  assert.deepEqual(pawn, ["d3", "e3", "e4", "f3"]);
  const king = premoveTargets(board, squareIndex("e1") ?? -1, "white").map(squareName);
  assert.ok(king.includes("g1") && king.includes("c1"));
  assert.deepEqual(premoveTargets(board, squareIndex("e7") ?? -1, "white"), []);
  const rook = premoveTargets(parseFen("8/8/8/8/3R4/8/8/4K2k w - - 0 1").squares, squareIndex("d4") ?? -1, "white");
  assert.equal(rook.length, 14);
});

test("notation in figurines or French letters and spoken moves", () => {
  assert.equal(displaySan("Nf3", "white", true), "♘f3");
  assert.equal(displaySan("Qxf7#", "white", false), "Dxf7#");
  assert.equal(displaySan("exd8=Q+", "black", true), "exd8=♛+");
  assert.equal(displaySan("O-O-O", "black", false), "O-O-O");
  assert.equal(displaySan("Rxe8", "black", false), "Txe8");
  assert.equal(displaySan("Kd2", "white", false), "Rd2");
  assert.equal(spokenSan("Qxf7#"), "Dame, prend en f7, échec et mat");
  assert.equal(spokenSan("e8=Q+"), "Pion, en e8, promu en dame, échec");
  assert.equal(spokenSan("O-O"), "petit roque");
  assert.equal(chessSound("Qxf7#"), "chess.check");
  assert.equal(chessSound("exd8=Q"), "chess.promote");
  assert.equal(chessSound("O-O"), "chess.castle");
  assert.equal(chessSound("Bxc6"), "chess.capture");
  assert.equal(chessSound("e4"), "chess.move");
});

test("move rows pair plies, history navigation keys and marks toggle like Chess.com", () => {
  const plies = parsePlies([
    { uci: "e2e4", san: "e4", fen: "x", color: "white" },
    { uci: "e7e5", san: "e5", fen: "y", color: "black" },
    { uci: "g1f3", san: "Nf3", fen: "z", color: "white", premove: true },
  ]);
  assert.equal(plies[2]?.premove, true);
  assert.deepEqual(moveRows(plies), [
    { number: 1, white: 0, black: 1 },
    { number: 2, white: 2, black: null },
  ]);
  assert.deepEqual(moveRows(parsePlies([{ uci: "e7e5", san: "e5", fen: "y", color: "black" }])), [{ number: 1, white: null, black: 0 }]);
  const e2 = squareIndex("e2") ?? -1;
  assert.equal(squareName(stepSquare(e2, "ArrowUp", false)), "e3");
  assert.equal(squareName(stepSquare(e2, "ArrowUp", true)), "e1");
  assert.equal(squareName(stepSquare(squareIndex("h8") ?? -1, "ArrowRight", false)), "h8");
  assert.equal(markColor({ shiftKey: true, ctrlKey: false, altKey: false, metaKey: false }), "green");
  assert.equal(markColor({ shiftKey: false, ctrlKey: true, altKey: false, metaKey: false }), "yellow");
  assert.equal(markColor({ shiftKey: false, ctrlKey: false, altKey: true, metaKey: false }), "blue");
  assert.equal(markColor({ shiftKey: false, ctrlKey: false, altKey: false, metaKey: false }), "red");
  const arrow = { from: 12, to: 28, color: "red" as const };
  const drawn = toggleArrow([], arrow);
  assert.equal(drawn.length, 1);
  assert.deepEqual(toggleArrow(drawn, arrow), []);
  assert.equal(toggleArrow(drawn, { ...arrow, color: "green" })[0]?.color, "green");
  assert.deepEqual(toggleHighlight(toggleHighlight([], { square: 4, color: "red" }), { square: 4, color: "red" }), []);
  assert.equal(arrowPath({ from: squareIndex("g1") ?? -1, to: squareIndex("f3") ?? -1, color: "red" }, false).length, 2);
  assert.equal(arrowPath({ from: squareIndex("e2") ?? -1, to: squareIndex("e4") ?? -1, color: "red" }, false).length, 1);
});

test("time controls, families and PGN file names", () => {
  assert.equal(timeControlLabel(180, 2), "3 min + 2 s");
  assert.equal(timeControlLabel(0, 0), "Sans pendule");
  assert.equal(timeControlLabel(90, 0), "1,5 min + 0 s");
  assert.equal(timeControlFamily(60, 0), "Bullet");
  assert.equal(timeControlFamily(120, 1), "Bullet");
  assert.equal(timeControlFamily(180, 2), "Blitz");
  assert.equal(timeControlFamily(600, 0), "Rapide");
  assert.equal(timeControlFamily(900, 10), "Rapide");
  assert.equal(timeControlFamily(3600, 30), "Classique");
  assert.equal(pgnFileName("Alice B.", "bob/../x", new Date(2026, 11, 6)), "rcord_Alice_B__contre_bob_x_2026-12-06.pgn");
});

test("the Connect 4 view is parsed defensively and drives the keyboard and labels", () => {
  const grid = [[0, 1, 0, 1, 0, 1], [0], [], [1, 1], [], [], []];
  const board = parseConnect4({
    grid,
    turn: 1,
    winning: [
      [3, 0],
      [3, 1],
    ],
    last: { column: 3, row: 1, seat: 1, auto: true },
    timer_ms: 12_000,
    turn_ms: 30_000,
    strikes: [0, 1],
    moves: 9,
    full: [true, false, false, false, false, false, false],
    over: false,
  });
  assert.ok(board !== null);
  assert.equal(landingRow(board, 0), null);
  assert.equal(landingRow(board, 1), 1);
  assert.equal(landingRow(board, 2), 0);
  assert.equal(board.last?.auto, true);
  assert.deepEqual(board.strikes, [0, 1]);
  assert.equal(nextColumn(board, 1, -1), 6);
  assert.equal(nextColumn(board, 6, 1), 1);
  assert.equal(describeColumn(board, 0, ["rouges", "jaunes"]), "Colonne 1, 3 rouges, 3 jaunes, pleine");
  assert.equal(describeColumn(board, 2, ["rouges", "jaunes"]), "Colonne 3, 6 places libres");
  assert.equal(parseConnect4(null), null);
  assert.equal(parseConnect4({ grid: "nope" }), null);
});

test("chess preferences fall back to defaults on damaged storage", () => {
  assert.deepEqual(readChessPrefs(null), DEFAULT_CHESS_PREFS);
  assert.deepEqual(readChessPrefs("{not json"), DEFAULT_CHESS_PREFS);
  const stored = readChessPrefs(JSON.stringify({ theme: "wood", coordinates: false, autoQueen: true, premoves: "yes", theme2: 1 }));
  assert.equal(stored.theme, "wood");
  assert.equal(stored.coordinates, false);
  assert.equal(stored.autoQueen, true);
  assert.equal(stored.premoves, true);
  assert.equal(readChessPrefs(JSON.stringify({ theme: "neon" })).theme, "green");
});

test("game result links are found in messages but not in code or spoilers", () => {
  assert.deepEqual(gameResultIdsIn("rcord://game/77"), ["77"]);
  assert.deepEqual(gameResultIdsIn("bravo rcord://game/77 et rcord://game/78 rcord://game/77"), ["77", "78"]);
  assert.deepEqual(gameResultIdsIn("`rcord://game/77` ||rcord://game/78||"), []);
  assert.deepEqual(gameResultIdsIn("rcord://game/77/extra"), []);
  assert.equal(activityLinkOnly("rcord://game/77"), true);
  assert.equal(activityLinkOnly("rcord://activity/5"), true);
  assert.equal(activityLinkOnly("gg rcord://game/77"), false);
});
