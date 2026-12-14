import assert from "node:assert/strict";
import { test } from "node:test";
import { activityLinkOnly, gameResultIdsIn, reviewIdsIn } from "../src/lib/activityState.ts";
import { findUci, fromFen, inCheck, legalMoves, outcome, perft, play, san, toFen } from "../src/lib/games/chessRules.ts";
import {
  CLASS_META,
  CLASS_ORDER,
  barShare,
  cardTrouble,
  claimReview,
  classButtonLabel,
  classIndices,
  copyPgnText,
  curvePoints,
  evalAt,
  evalText,
  exerciseDueText,
  frenchSan,
  judge,
  lookUpResult,
  moveLabel,
  nextHint,
  nextIndexOf,
  parseArrowPrefs,
  parseReviewSpeed,
  parseProgress,
  parseReport,
  plyAtX,
  progressShare,
  progressText,
  releaseReview,
  retally,
  retryFeedback,
  retryable,
  reviewKey,
  reviewLink,
  reviewPgnName,
  speedDelay,
  spokenEval,
  startRetry,
  stepIndex,
  tourLabel,
  tryMove,
  winChance,
  winsOf,
} from "../src/lib/games/chessReviewView.ts";
import type { Line, ReviewPly } from "../src/lib/games/chessReviewView.ts";

const START = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
const KIWIPETE = "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1";
const ENDGAME = "8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1";
const PROMOTIONS = "r3k2r/Pppp1ppp/1b3nbN/nP6/BBP1P3/q4N2/Pp1P2PP/R2Q1RK1 w kq - 0 1";
const TRICKY = "rnbq1k1r/pp1Pbppp/2p5/8/2B5/8/PPP1NnPP/RNBQK2R w KQ - 1 8";

function position(fen: string) {
  const parsed = fromFen(fen);
  assert.ok(parsed, fen);
  return parsed;
}

function sanOf(fen: string, uci: string): string {
  const board = position(fen);
  const move = findUci(board, uci);
  assert.ok(move, `${uci} is legal in ${fen}`);
  return san(board, move);
}

function line(uci: string[], cp: number): Line {
  return { eval: { cp }, uci, san: uci };
}

function ply(overrides: Partial<ReviewPly>): ReviewPly {
  return {
    ply: 1,
    moveNumber: 1,
    side: "white",
    san: "e4",
    uci: "e2e4",
    fen: START,
    material: 0,
    phase: "opening",
    book: false,
    clockMs: null,
    eval: { cp: 20 },
    win: null,
    cls: "best",
    accuracy: null,
    winLoss: null,
    best: null,
    alternatives: [],
    motifs: [],
    explanation: null,
    ...overrides,
  };
}

test("the legal move generator matches the reference perft counts", () => {
  assert.equal(perft(position(START), 1), 20);
  assert.equal(perft(position(START), 2), 400);
  assert.equal(perft(position(START), 3), 8902);
  assert.equal(perft(position(KIWIPETE), 1), 48);
  assert.equal(perft(position(KIWIPETE), 2), 2039);
  assert.equal(perft(position(ENDGAME), 3), 2812);
  assert.equal(perft(position(PROMOTIONS), 2), 264);
  assert.equal(perft(position(TRICKY), 2), 1486);
});

test("fen round trips and moves update castling rights, en passant and clocks", () => {
  assert.equal(toFen(position(START)), START);
  assert.equal(toFen(position(KIWIPETE)), KIWIPETE);
  assert.equal(fromFen("8/8/8/8/8/8/8/8 w - - 0 1"), null);
  assert.equal(fromFen("not a fen"), null);
  let board = position(START);
  for (const uci of ["e2e4", "c7c5", "e4e5", "d7d5"]) {
    const move = findUci(board, uci);
    assert.ok(move, uci);
    board = play(board, move);
  }
  assert.equal(toFen(board), "rnbqkbnr/pp2pppp/8/2ppP3/8/8/PPPP1PPP/RNBQKBNR w KQkq d6 0 3");
  const capture = findUci(board, "e5d6");
  assert.ok(capture?.enPassant);
  assert.equal(toFen(play(board, capture)), "rnbqkbnr/pp2pppp/3P4/2p5/8/8/PPPP1PPP/RNBQKBNR b KQkq - 0 3");
  assert.equal(findUci(board, "e1e3"), null);
});

test("san covers castling, disambiguation, promotion, check and mate", () => {
  assert.equal(sanOf(KIWIPETE, "e1g1"), "O-O");
  assert.equal(sanOf(KIWIPETE, "e1c1"), "O-O-O");
  assert.equal(sanOf("4k3/8/8/8/8/8/4K3/R6R w - - 0 1", "a1d1"), "Rad1");
  assert.equal(sanOf("4k3/8/8/8/8/8/4K3/R6R w - - 0 1", "h1d1"), "Rhd1");
  assert.equal(sanOf("4k3/8/8/R7/8/8/8/R3K3 w Q - 0 1", "a1a3"), "R1a3");
  assert.equal(sanOf("8/P7/8/8/8/8/8/k1K5 w - - 0 1", "a7a8q"), "a8=Q#");
  assert.equal(sanOf("8/P7/8/8/8/8/8/1k2K3 w - - 0 1", "a7a8n"), "a8=N");
  assert.equal(sanOf("4k3/8/8/8/8/8/8/R3K3 w Q - 0 1", "a1a8"), "Ra8+");
  assert.equal(sanOf("6k1/5ppp/8/8/8/8/8/R5K1 w - - 0 1", "a1a8"), "Ra8#");
  const mated = position("R5k1/5ppp/8/8/8/8/8/6K1 b - - 1 1");
  assert.ok(inCheck(mated));
  assert.equal(outcome(mated), "checkmate");
  assert.equal(outcome(position("7k/5Q2/6K1/8/8/8/8/8 b - - 0 1")), "stalemate");
  assert.equal(legalMoves(position("7k/5Q2/6K1/8/8/8/8/8 b - - 0 1")).length, 0);
});

test("the eval bar shares, scores and spoken text follow the white point of view", () => {
  assert.equal(evalText({ cp: 140 }), "+1.4");
  assert.equal(evalText({ cp: -35 }), "-0.3");
  assert.equal(evalText({ cp: 2 }), "0.0");
  assert.equal(evalText({ mate: 3 }), "M3");
  assert.equal(evalText({ mate: -2 }), "-M2");
  assert.equal(evalText({ mated: "black" }), "1-0");
  assert.equal(evalText(null), "–");
  assert.equal(barShare(null), 50);
  assert.equal(barShare({ cp: 0 }), 50);
  assert.ok(barShare({ cp: 300 }) > 75);
  assert.ok(barShare({ cp: -300 }) < 25);
  assert.equal(barShare({ cp: 5000 }), 97);
  assert.equal(barShare({ mate: 2 }), 100);
  assert.equal(barShare({ mated: "white" }), 0);
  assert.equal(Math.round(winChance({ cp: 100 }) ?? 0), 59);
  assert.equal(spokenEval({ cp: 150 }), "avantage Blancs de 1,5 pion");
  assert.equal(spokenEval({ mate: -4 }), "mat en 4 pour les Noirs");
  assert.equal(spokenEval({ cp: 0 }), "égalité");
});

test("a point of the curve maps back to the move it draws", () => {
  const points = curvePoints([50, 60, 40, 100], 300, 100);
  assert.deepEqual(
    points.map((point) => [point.ply, point.x, point.y]),
    [
      [0, 0, 50],
      [1, 100, 40],
      [2, 200, 60],
      [3, 300, 0],
    ],
  );
  assert.equal(plyAtX(0, 3, 300), 0);
  assert.equal(plyAtX(140, 3, 300), 1);
  assert.equal(plyAtX(160, 3, 300), 2);
  assert.equal(plyAtX(999, 3, 300), 3);
  assert.equal(plyAtX(-5, 3, 300), 0);
  assert.equal(plyAtX(10, 0, 300), 0);
});

test("the keyboard follows the review shortcuts and leaves modified keys alone", () => {
  const key = (name: string, extra: Partial<{ ctrlKey: boolean; metaKey: boolean; altKey: boolean }> = {}) =>
    reviewKey({ key: name, ctrlKey: false, metaKey: false, altKey: false, ...extra });
  assert.equal(key("ArrowLeft"), "prev");
  assert.equal(key("ArrowRight"), "next");
  assert.equal(key("ArrowUp"), "first");
  assert.equal(key("Home"), "first");
  assert.equal(key("ArrowDown"), "last");
  assert.equal(key("End"), "last");
  assert.equal(key(" "), "play");
  assert.equal(key("f"), "flip");
  assert.equal(key("F"), "flip");
  assert.equal(key("x"), null);
  assert.equal(key("ArrowLeft", { ctrlKey: true }), null);
  assert.equal(stepIndex("prev", -1, 10), -1);
  assert.equal(stepIndex("next", 9, 10), 9);
  assert.equal(stepIndex("next", 3, 10), 4);
  assert.equal(stepIndex("first", 5, 10), -1);
  assert.equal(stepIndex("last", 5, 10), 9);
});

test("retrying a move judges the attempt, hints step by step and never solves twice", () => {
  const lines = [line(["g1f3", "b8c6"], 40), line(["b1c3"], 25), line(["d2d4"], -150)];
  assert.equal(judge("g1f3", lines, "white"), "best");
  assert.equal(judge("b1c3", lines, "white"), "good");
  assert.equal(judge("d2d4", lines, "white"), "wrong");
  assert.equal(judge("h2h4", lines, "white"), "wrong");
  assert.equal(judge("g1f3", [], "white"), "wrong");
  const blackLines = [line(["e7e5"], -40), line(["c7c5"], -25)];
  assert.equal(judge("c7c5", blackLines, "black"), "good");
  let state = startRetry(12);
  assert.equal(retryFeedback(state, "Nf3"), "");
  state = tryMove(state, "h2h4", lines, "white");
  assert.equal(state.verdict, "wrong");
  assert.equal(state.solved, false);
  assert.equal(retryFeedback(state, "Nf3"), "Presque, réessayez.");
  state = nextHint(state);
  assert.equal(state.hint, 1);
  state = nextHint(state);
  assert.equal(state.hint, 2);
  assert.equal(nextHint(state).hint, 2);
  state = tryMove(state, "g1f3", lines, "white");
  assert.equal(state.solved, true);
  assert.equal(state.attempts, 2);
  assert.equal(retryFeedback(state, "Nf3"), "Bravo, c'est le meilleur coup !");
  assert.equal(tryMove(state, "d2d4", lines, "white"), state);
  assert.equal(retryFeedback(tryMove(startRetry(3), "b1c3", lines, "white"), "Nf3"), "Bon coup ! Le meilleur était Cf3.");
  assert.ok(retryable(ply({ cls: "blunder", best: line(["d2d4"], 30) })));
  assert.ok(retryable(ply({ cls: "inaccuracy", best: line(["d2d4"], 30) })));
  assert.ok(!retryable(ply({ cls: "blunder", best: line(["e2e4"], 30) })));
  assert.ok(!retryable(ply({ cls: "good", best: line(["d2d4"], 30) })));
  assert.ok(!retryable(ply({ cls: "mistake", best: null })));
  assert.ok(!retryable(undefined));
});

test("reports parse defensively and keep the start position at the origin of the curve", () => {
  const report = parseReport({
    start_fen: START,
    result: "1-0",
    total_plies: 2,
    analyzed_plies: 2,
    white: { name: "alice", accuracy: 91.5, classes: { best: 1 } },
    black: { name: "bob", accuracy: null, classes: { blunder: 1, bogus: 4 } },
    opening: { eco: "C20", name: "Partie du pion roi", ply: 1, book_plies: 1 },
    key_moments: [{ ply: 2, kind: "blunder", swing: 40, title: "Gaffe", text: "…" }, { nope: true }],
    plies: [
      { ply: 1, move_number: 1, side: "white", san: "e4", uci: "e2e4", fen: "a", eval: { cp: 30 }, class: "book" },
      { ply: 2, move_number: 1, side: "black", san: "f6", uci: "f7f6", fen: "b", eval: { mate: 5 }, class: "blunder", best: { eval: { cp: 20 }, uci: ["e7e5", "zz"], san: ["e5"] } },
      { broken: true },
    ],
  });
  assert.ok(report);
  assert.equal(report.plies.length, 2);
  assert.equal(report.white.classes.best, 1);
  assert.equal(report.black.classes.blunder, 1);
  assert.equal(report.black.classes.great, 0);
  assert.equal(report.keyMoments.length, 1);
  assert.deepEqual(report.plies[1]?.best?.uci, ["e7e5"]);
  assert.equal(report.opening?.eco, "C20");
  assert.deepEqual(evalAt(report, -1), { cp: 0 });
  assert.deepEqual(evalAt(report, 1), { mate: 5 });
  assert.equal(winsOf(report).length, 3);
  assert.equal(winsOf(report)[2], 100);
  assert.equal(parseReport({ plies: "nope" }), null);
  assert.equal(parseReport(null), null);
  const empty = parseReport({ plies: [], analyzed_plies: 0 });
  assert.equal(empty && evalAt(empty, -1), null);
});

test("class counters jump through the moves of one side and loop back", () => {
  const plies = [
    ply({ cls: "blunder", side: "white" }),
    ply({ cls: "blunder", side: "black" }),
    ply({ cls: "best", side: "white" }),
    ply({ cls: "blunder", side: "white" }),
  ];
  const indices = classIndices(plies, "blunder", "white");
  assert.deepEqual(indices, [0, 3]);
  assert.equal(nextIndexOf(indices, -1), 0);
  assert.equal(nextIndexOf(indices, 0), 3);
  assert.equal(nextIndexOf(indices, 3), 0);
  assert.equal(nextIndexOf([], 3), null);
  assert.equal(classButtonLabel("blunder", 2, "Blancs"), "Gaffes des Blancs : 2, aller au coup");
  assert.equal(classButtonLabel("brilliant", 0, "Noirs"), "Brillants des Noirs : 0");
  assert.equal(tourLabel(0, 5), "Moments clés (1/5)");
  assert.equal(CLASS_ORDER.length, 10);
  for (const cls of CLASS_ORDER) {
    const meta = CLASS_META[cls];
    assert.ok((meta.mark === null) !== (meta.glyph === null), cls);
    assert.ok(meta.label.length > 0);
  }
  assert.deepEqual(
    CLASS_ORDER.map((cls) => CLASS_META[cls].mark ?? CLASS_META[cls].glyph),
    ["!!", "!", "star", "thumb", "check", "book", "?!", "?", "cross", "??"],
  );
});

test("progress, labels, links and file names read cleanly in French", () => {
  const running = parseProgress({ result_id: "9", status: "running", profile: "quick", depth: 14, analyzed_plies: 23, total_plies: 68 });
  assert.ok(running);
  assert.equal(progressText(running), "Analyse Stockfish en cours : coup 24 / 68");
  assert.equal(progressShare(running), 34);
  assert.equal(parseProgress({ result_id: "9", status: "weird" }), null);
  assert.match(progressText(parseProgress({ result_id: "9", status: "queued" })), /file d'attente/);
  assert.equal(frenchSan("Nxe5+"), "Cxe5+");
  assert.equal(frenchSan("O-O-O"), "O-O-O");
  assert.equal(frenchSan("exd8=Q#"), "exd8=D#");
  assert.equal(moveLabel(12, "black", "Bb4"), "12… Fb4");
  assert.equal(moveLabel(3, "white", "Qh5"), "3. Dh5");
  assert.equal(reviewLink("123"), "rcord://review/123");
  assert.equal(reviewPgnName("al/ice", "", new Date(2026, 11, 14)), "rcord_bilan_al_ice_contre_joueur_2026-12-14.pgn");
  assert.equal(exerciseDueText(100, 200), "À faire maintenant");
  assert.equal(exerciseDueText(200 + 3_600, 200), "À revoir demain");
  assert.equal(exerciseDueText(200 + 3 * 86_400, 200), "À revoir dans 3 jours");
  assert.equal(exerciseDueText(200 + 86_400 + 90, 200), "À revoir demain");
  assert.equal(exerciseDueText(200 + 7 * 86_400 + 90, 200), "À revoir dans 7 jours");
  assert.deepEqual(parseArrowPrefs(null), { best: true, played: true, threat: false });
  assert.deepEqual(parseArrowPrefs('{"threat":true,"best":"yes"}'), { best: true, played: true, threat: true });
  assert.deepEqual(parseArrowPrefs("{broken"), { best: true, played: true, threat: false });
  assert.equal(parseReviewSpeed("fast"), "fast");
  assert.equal(parseReviewSpeed(null), "normal");
  assert.equal(parseReviewSpeed("turbo"), "normal");
  assert.equal(speedDelay("normal", false), 1200);
  assert.equal(speedDelay("normal", true), 900);
  assert.ok(speedDelay("fast", false) < speedDelay("normal", false) && speedDelay("normal", false) < speedDelay("slow", false));
  assert.ok(speedDelay("fast", true) < speedDelay("normal", true) && speedDelay("normal", true) < speedDelay("slow", true));
});

test("the annotated pgn is copied once and refusals are explained", async () => {
  const copied: string[] = [];
  const clipboard = {
    writeText: async (value: string) => {
      copied.push(value);
    },
  };
  assert.equal(await copyPgnText('[Event "x"]\n1. e4 {[%eval 0.3]} *', clipboard), "PGN annoté copié dans le presse-papiers.");
  assert.deepEqual(copied, ['[Event "x"]\n1. e4 {[%eval 0.3]} *']);
  assert.equal(await copyPgnText("  ", clipboard), "Aucun PGN à copier pour cette partie.");
  assert.equal(copied.length, 1);
  assert.equal(await copyPgnText("1. e4 *", undefined), "Copie refusée par le navigateur.");
  const refusing = {
    writeText: async () => {
      throw new Error("denied");
    },
  };
  assert.equal(await copyPgnText("1. e4 *", refusing), "Copie refusée par le navigateur.");
});

test("review links become cards and a lone link hides its raw text", () => {
  assert.deepEqual(reviewIdsIn("voici rcord://review/42 et rcord://review/42 puis rcord://review/7"), ["42", "7"]);
  assert.deepEqual(reviewIdsIn("`rcord://review/42`"), []);
  assert.deepEqual(reviewIdsIn("rcord://review/42/extra"), []);
  assert.deepEqual(gameResultIdsIn("rcord://game/5 rcord://review/6"), ["5"]);
  assert.ok(activityLinkOnly(" rcord://review/42 "));
  assert.ok(activityLinkOnly("rcord://game/42"));
  assert.ok(!activityLinkOnly("rcord://review/42 bravo"));
});

test("a shared review card tells a refusal from a limit or a lost connection", () => {
  assert.equal(cardTrouble(null), "offline");
  assert.equal(cardTrouble(500), "offline");
  assert.equal(cardTrouble(503), "offline");
  assert.equal(cardTrouble(429), "busy");
  assert.equal(cardTrouble(403), "denied");
  assert.equal(cardTrouble(400), "denied");
  assert.equal(cardTrouble(404), "denied");
});

test("the end screen looks its game up a few times and tells an unarchived game from a silent server", async () => {
  const run = async (answers: Array<string | null | "fail">, current: () => boolean = () => true) => {
    let asked = 0;
    let waited = 0;
    const found = await lookUpResult(
      async () => {
        const answer = answers[asked] ?? null;
        asked += 1;
        if (answer === "fail") {
          throw new Error("unreachable");
        }
        return answer;
      },
      current,
      async () => {
        waited += 1;
      },
      5,
    );
    return { found, asked, waited };
  };
  assert.deepEqual(await run([null, null, "77"]), { found: { outcome: "found", id: "77" }, asked: 3, waited: 2 });
  assert.deepEqual(await run([null, null, null, null, null]), { found: { outcome: "missing", id: null }, asked: 5, waited: 4 });
  assert.deepEqual(await run(["fail", "fail", "fail", "fail", "fail"]), { found: { outcome: "unreachable", id: null }, asked: 5, waited: 4 });
  assert.deepEqual(await run(["fail", null, null, null, null]), { found: { outcome: "missing", id: null }, asked: 5, waited: 4 });
  assert.deepEqual(await run([null, null, null, null, "fail"]), { found: { outcome: "unreachable", id: null }, asked: 5, waited: 4 });
  let alive = true;
  const stale = await run(["fail", "fail"], () => {
    const now = alive;
    alive = false;
    return now;
  });
  assert.equal(stale.found, null);
  assert.equal(stale.asked, 1);
});

test("exercise counters move by the exercise changed, even past the listed ones", () => {
  const tally = { total: 350, due: 260, mastered: 40 };
  const now = 1_000;
  const due = { mastered: false, dueAt: 900 };
  const later = { mastered: false, dueAt: 90_000 };
  const mastered = { mastered: true, dueAt: 2_000_000 };
  assert.deepEqual(retally(tally, now, due, later), { total: 350, due: 259, mastered: 40 });
  assert.deepEqual(retally(tally, now, due, mastered), { total: 350, due: 259, mastered: 41 });
  assert.deepEqual(retally(tally, now, later, due), { total: 350, due: 261, mastered: 40 });
  assert.deepEqual(retally(tally, now, due, null), { total: 349, due: 259, mastered: 40 });
  assert.deepEqual(retally(tally, now, mastered, null), { total: 349, due: 260, mastered: 39 });
  assert.deepEqual(retally({ total: 0, due: 0, mastered: 0 }, now, due, null), { total: 0, due: 0, mastered: 0 });
});

test("an open review belongs to the account that opened it", () => {
  const entries = new Map<string, string>();
  const store = {
    getItem: (name: string) => entries.get(name) ?? null,
    setItem: (name: string, value: string) => {
      entries.set(name, value);
    },
    removeItem: (name: string) => {
      entries.delete(name);
    },
  };
  assert.equal(claimReview(() => store, "1"), true);
  assert.equal(claimReview(() => store, "1"), true);
  assert.equal(claimReview(() => store, "2"), false);
  assert.equal(entries.size, 0);
  assert.equal(claimReview(() => store, "2"), true);
  releaseReview(() => store);
  assert.equal(claimReview(() => store, "1"), true);
  const refusing = () => {
    throw new Error("storage disabled");
  };
  assert.equal(claimReview(refusing, "1"), true);
  releaseReview(refusing);
});
