import assert from "node:assert/strict";
import { test } from "node:test";
import { GAME_ACTIVITIES, describeGameError, endingText, mergeGameState, parseView } from "../src/lib/games/gameSync.ts";
import type { GameRecord } from "../src/lib/games/gameSync.ts";
import {
  SketchInk,
  addToGallery,
  choiceFromKey,
  chunkStroke,
  dataUrlBlob,
  describeImportProblem,
  feedOf,
  freshHints,
  hintLetters,
  maskLetters,
  maskText,
  packOps,
  parseSketchBoard,
  parseSketchOptions,
  parseTriviaBoard,
  parseTriviaOptions,
  QUIZ_TEMPLATE,
  readGallery,
  shareOf,
  sketchFileName,
  sketchOptionsPayload,
  successRate,
  triviaOptionsPayload,
} from "../src/lib/games/partyView.ts";
import type { GalleryItem } from "../src/lib/games/partyView.ts";

function sketchState(round: number, from: number, entries: unknown[]): Record<string, unknown> {
  return {
    kind: "sketch",
    phase: "playing",
    options: { rounds: 3, draw_s: 75, hints: 2, pack: "general", custom_only: false, solo_s: 90, announce: true, gallery: true, custom_words: 0 },
    match: 1,
    server_now: 0,
    board: {
      solo: false,
      round: 1,
      rounds: 3,
      order: ["1", "2"],
      ranking: [],
      turn: { number: round, round: 1, stage: "drawing", drawer: "1", choices: [], word: null, mask: [null, null], deadline_ms: 60_000 },
      packs: [],
      custom: [],
      words: [],
      limits: {},
    },
    journal: { round, from, entries },
  };
}

function delta(round: number, from: number, entries: unknown[]): Record<string, unknown> {
  return { kind: "sketch", delta: true, journal: { round, from, entries } };
}

function stroke(id: string, points: [number, number][], done = false): Record<string, unknown> {
  return { t: "op", op: { kind: "stroke", id, tool: "pen", color: "#112233", width: 4, points, done } };
}

function merge(previous: GameRecord | undefined, rev: number, game: Record<string, unknown>, now = 0) {
  return mergeGameState(previous, { session_id: "7", rev, game }, now);
}

test("party games are game activities with their own kinds", () => {
  assert.ok(GAME_ACTIVITIES.includes("rcord:sketch"));
  assert.ok(GAME_ACTIVITIES.includes("rcord:trivia"));
  assert.equal(parseView({ kind: "sketch", phase: "playing" })?.kind, "sketch");
  assert.equal(parseView({ kind: "trivia", phase: "match_over" })?.kind, "trivia");
  assert.equal(parseView({ kind: "poker", phase: "playing" }), null);
  assert.deepEqual(parseView({ kind: "trivia", phase: "lobby", options: { count: 10 } })?.settings, { count: 10 });
});

test("bot fields are read from a duel view and default when absent", () => {
  const view = parseView({
    kind: "chess",
    phase: "playing",
    options: { series: "single", opening: "host", announce: true, bot: "800", rules: {} },
    bot: { seat: 1, level: "800", label: "Bot rcord (800 Elo)" },
    bot_levels: [
      { key: "800", label: "Bot rcord (800 Elo)", engine: "house", available: true, note: null },
      { key: "1800", label: "Stockfish (1800 Elo)", engine: "stockfish", available: false, note: "stockfish_missing" },
      { label: "sans clé" },
    ],
    thinking: true,
  });
  assert.equal(view?.options.bot, "800");
  assert.deepEqual(view?.bot, { seat: 1, level: "800", label: "Bot rcord (800 Elo)" });
  assert.equal(view?.bot_levels.length, 2);
  assert.equal(view?.bot_levels[1]?.note, "stockfish_missing");
  assert.equal(view?.thinking, true);
  const plain = parseView({ kind: "connect4", phase: "lobby" });
  assert.equal(plain?.bot, null);
  assert.equal(plain?.options.bot, null);
  assert.deepEqual(plain?.bot_levels, []);
  assert.equal(plain?.thinking, false);
});

test("bot errors and engine failures have french wording", () => {
  assert.match(describeGameError("bot_unavailable"), /bot/);
  assert.match(describeGameError("canvas_full"), /dessin/);
  assert.match(describeGameError("already_answered"), /verrouillée/);
  assert.match(endingText("engine_failure"), /moteur/);
});

test("a delta appends to the known journal and keeps the view and the clock", () => {
  const first = merge(undefined, 1, sketchState(4, 0, [stroke("a", [[1, 1]])]), 100);
  assert.ok(first !== null && !first.sync);
  const record = first.record;
  const next = merge(record, 2, delta(4, 1, [stroke("a", [[2, 2]], true), { t: "chat", user: "2", text: "chat ?" }]), 900);
  assert.ok(next !== null);
  assert.equal(next.sync, false);
  assert.equal(next.record.journal.length, 3);
  assert.equal(next.record.view, record.view);
  assert.equal(next.record.receivedAt, 100);
  assert.equal(next.record.rev, 2);
});

test("a delta for another turn or with a gap asks for a full sync without losing the drawing", () => {
  const first = merge(undefined, 1, sketchState(4, 0, [stroke("a", [[1, 1]])]));
  assert.ok(first !== null);
  const otherTurn = merge(first.record, 2, delta(5, 0, [stroke("b", [[3, 3]])]));
  assert.ok(otherTurn !== null);
  assert.equal(otherTurn.sync, true);
  assert.equal(otherTurn.record.journalRound, 4);
  assert.equal(otherTurn.record.journal.length, 1);
  const gap = merge(first.record, 2, delta(4, 5, [stroke("c", [[3, 3]])]));
  assert.ok(gap !== null);
  assert.equal(gap.sync, true);
  assert.equal(gap.record.journal.length, 1);
});

test("a delta without any known view is ignored", () => {
  assert.equal(merge(undefined, 3, delta(4, 0, [])), null);
});

test("a stale delta is not applied", () => {
  const first = merge(undefined, 5, sketchState(4, 0, []));
  assert.ok(first !== null);
  const stale = merge(first.record, 4, delta(4, 0, [stroke("z", [[1, 1]])]));
  assert.ok(stale !== null);
  assert.equal(stale.changed, false);
});

test("the ink model merges chunks, undoes, redoes, clears and repaints the background", () => {
  const ink = new SketchInk();
  const journal: Record<string, unknown>[] = [
    stroke("a", [[1, 1], [2, 2]]),
    stroke("a", [[3, 3]], true),
    stroke("b", [[5, 5]], true),
    { t: "op", op: { kind: "background", color: "#fef3c7" } },
    { t: "op", op: { kind: "remove", id: "b" } },
    { t: "hidden" },
  ];
  assert.equal(ink.sync(journal, 1), true);
  assert.equal(ink.pointsOf("a"), 3);
  assert.equal(ink.background, "#fef3c7");
  assert.deepEqual(
    ink.visible().map((op) => op.id),
    ["a"],
  );
  assert.equal(ink.sync(journal, 1), false);
  journal.push({ t: "op", op: { kind: "restore", id: "b" } });
  ink.sync(journal, 1);
  assert.deepEqual(
    ink.visible().map((op) => op.id),
    ["a", "b"],
  );
  journal.push({ t: "op", op: { kind: "clear" } });
  ink.sync(journal, 1);
  assert.deepEqual(ink.visible(), []);
  ink.sync([stroke("c", [[9, 9]], true)], 2);
  assert.equal(ink.background, "#ffffff");
  assert.deepEqual(
    ink.visible().map((op) => op.id),
    ["c"],
  );
});

test("strokes are chunked to the per-op limit and batched under the action limits", () => {
  const points: [number, number][] = Array.from({ length: 600 }, (_, index) => [index, index]);
  const chunks = chunkStroke({ kind: "stroke", id: "s", tool: "pen", color: "#000000", width: 4 }, points, true);
  assert.deepEqual(
    chunks.map((chunk) => chunk.points.length),
    [256, 256, 88],
  );
  assert.deepEqual(
    chunks.map((chunk) => chunk.done),
    [false, false, true],
  );
  assert.deepEqual(chunkStroke({ kind: "stroke", id: "s", tool: "pen", color: "#000000", width: 4 }, [], false), []);
  assert.equal(chunkStroke({ kind: "stroke", id: "s", tool: "pen", color: "#000000", width: 4 }, [], true)[0]?.done, true);
  const many = Array.from({ length: 50 }, (_, index) => ({ kind: "remove", id: `x${index}` }));
  const batches = packOps(many);
  assert.deepEqual(
    batches.map((batch) => batch.length),
    [24, 24, 2],
  );
  const heavy = chunkStroke({ kind: "stroke", id: "h", tool: "pen", color: "#000000", width: 4 }, Array.from({ length: 2048 }, (_, index) => [index * 1.5, 899.5] as [number, number]), true);
  for (const batch of packOps(heavy)) {
    assert.ok(JSON.stringify(batch).length < 16_000);
  }
});

test("the guess feed keeps only what the viewer may read", () => {
  const feed = feedOf([
    { t: "chat", user: "2", text: "un chat" },
    { t: "hidden" },
    { t: "close", user: "3", text: "chien" },
    { t: "found", user: "3", points: 420 },
    { t: "finders", user: "3", text: "facile" },
    { t: "op", op: { kind: "clear" } },
    { t: "chat", text: "sans auteur" },
  ]);
  assert.deepEqual(
    feed.map((entry) => entry.kind),
    ["chat", "close", "found", "finders"],
  );
  assert.deepEqual(feed[2], { kind: "found", userId: "3", points: 420 });
});

test("the word mask shows blanks and counts only letters", () => {
  const mask = [null, "a", null, " ", null, "-", null];
  assert.equal(maskText(mask), "_ a _   _ - _");
  assert.equal(maskLetters(mask), 5);
});

test("sketch board and options parse with safe defaults", () => {
  const board = parseSketchBoard({
    solo: true,
    ranking: [{ user_id: "1", score: 10, found: 1, drawn: 2, rank: 1 }, { score: 5 }],
    turn: { number: 2, stage: "recap", drawer: "1", word: "pomme", mask: ["p", null], found: [{ user_id: "2", points: 300 }], votes: { up: 2 } },
    packs: [{ id: "general", name: "Général", size: 120 }],
    limits: { points: 30_000, guess: 100 },
  });
  assert.equal(board?.solo, true);
  assert.equal(board?.ranking.length, 1);
  assert.equal(board?.turn?.stage, "recap");
  assert.equal(board?.turn?.word, "pomme");
  assert.deepEqual(board?.turn?.votes, { up: 2, down: 0 });
  assert.equal(board?.turn?.drawerPresent, true);
  assert.equal(parseSketchBoard(null), null);
  assert.equal(parseSketchBoard({ turn: { stage: "drawing" } })?.turn, null);
  const options = parseSketchOptions({ rounds: 4, custom_words: 7 });
  assert.equal(options.rounds, 4);
  assert.equal(options.customWords, 7);
  assert.equal(options.draw_s, 75);
  const payload = sketchOptionsPayload(options, { hints: 0 });
  assert.equal(payload.hints, 0);
  assert.equal("customWords" in payload, false);
});

test("trivia board keeps the reveal empty until the server sends it", () => {
  const asking = parseTriviaBoard({
    stage: "question",
    source: "import",
    title: "Mon quiz",
    question: { id: "q", number: 2, total: 5, text: "Combien ?", category: { id: "import", name: "Divers" }, choices: ["1", "2", "3", "4"], your_choice: 1, answered: 2, players: 3, reveal: null },
    deadline_ms: 12_000,
    limit_ms: 20_000,
  });
  assert.equal(asking?.stage, "question");
  assert.equal(asking?.source, "import");
  assert.equal(asking?.question?.reveal, null);
  assert.equal(asking?.question?.yourChoice, 1);
  assert.equal(asking?.question?.category, "Divers");
  const shown = parseTriviaBoard({
    stage: "reveal",
    question: { text: "Combien ?", choices: ["1", "2", "3", "4"], reveal: { answer: 2, counts: [0, 1, 2, 0], explanation: "Parce que.", source: "Wikipédia" } },
    ranking: [{ user_id: "1", score: 900, correct: 1, answered: 1, streak: 1, best_streak: 1, gain: 900, bonus: 0, last_correct: true, rank: 1 }],
  });
  assert.deepEqual(shown?.question?.reveal?.counts, [0, 1, 2, 0]);
  assert.equal(shown?.ranking[0]?.lastCorrect, true);
  assert.equal(shown?.ranking[0]?.bestStreak, 1);
  const options = parseTriviaOptions({ categories: ["sciences"], count: 15, answer_s: 15, source: "import", import: { title: "Mon quiz", count: 12 } });
  assert.deepEqual(options.imported, { title: "Mon quiz", count: 12 });
  assert.equal("imported" in triviaOptionsPayload(options), false);
  assert.equal(triviaOptionsPayload(options, { source: "bank" }).source, "bank");
});

test("answer keys accept digits and letters in both cases", () => {
  assert.equal(choiceFromKey("1"), 0);
  assert.equal(choiceFromKey("4"), 3);
  assert.equal(choiceFromKey("a"), 0);
  assert.equal(choiceFromKey("D"), 3);
  assert.equal(choiceFromKey("5"), null);
  assert.equal(choiceFromKey("e"), null);
  assert.equal(choiceFromKey("Enter"), null);
});

test("rates and shares are rounded percentages", () => {
  assert.equal(successRate(2, 3), "67 %");
  assert.equal(successRate(0, 0), "0 %");
  assert.equal(shareOf(1, 3), 33);
  assert.equal(shareOf(4, 0), 0);
});

test("import problems name the question and the template parses", () => {
  assert.equal(describeImportProblem("choices@2"), "Question 2 : Il faut exactement 4 choix.");
  assert.match(describeImportProblem("html@3"), /^Question 3 : .*HTML/);
  assert.match(describeImportProblem("json"), /JSON valide/);
  assert.equal(describeImportProblem("inconnu"), "Quiz refusé par le serveur.");
  const template = JSON.parse(QUIZ_TEMPLATE) as { title: string; questions: { choices: string[]; answer: number }[] };
  assert.equal(template.questions.length, 1);
  assert.equal(template.questions[0]?.choices.length, 4);
  assert.equal(template.questions[0]?.answer, 0);
});

test("the gallery keeps the last eight drawings and refuses foreign data", () => {
  let items: GalleryItem[] = [];
  for (let turn = 1; turn <= 10; turn += 1) {
    items = addToGallery(items, { turn, word: `mot${turn}`, drawer: "1", url: "data:image/png;base64,AAAA", at: turn });
  }
  assert.equal(items.length, 8);
  assert.equal(items[0]?.turn, 3);
  const stored = readGallery(
    JSON.stringify([...items, { turn: 11, word: "x", drawer: "1", url: "https://example.org/x.png", at: 11 }, { turn: 12, word: "y", url: "javascript:alert(1)" }]),
  );
  assert.equal(stored.length, 8);
  assert.ok(stored.every((item) => item.url.startsWith("data:image/png;base64,")));
  assert.deepEqual(readGallery("{pas du json"), []);
  assert.deepEqual(readGallery(null), []);
});

test("a drawing downloads as a png with a safe file name", () => {
  const blob = dataUrlBlob("data:image/png;base64,iVBORw0KGgo=");
  assert.equal(blob?.type, "image/png");
  assert.equal(blob?.size, 8);
  assert.equal(dataUrlBlob("data:image/png;base64,***"), null);
  assert.equal(dataUrlBlob("https://example.org/a.png"), null);
  assert.equal(sketchFileName("Tour Eiffel !", new Date(2026, 11, 6)), "rcord-dessin-tour-eiffel-20261206.png");
  assert.equal(sketchFileName("…", new Date(2026, 0, 2)), "rcord-dessin-sans-titre-20260102.png");
});

test("only the letters a hint has just uncovered are announced, wherever they are", () => {
  const empty = [null, null, null, null, null, null];
  const second = [null, null, null, "p", null, null];
  const third = ["c", null, null, "p", null, null];
  assert.deepEqual(freshHints(empty, second), ["p en position 4"]);
  assert.deepEqual(freshHints(second, third), ["c en position 1"]);
  assert.deepEqual(freshHints(third, third), []);
  assert.deepEqual(freshHints(empty, ["c", " ", "-", null, null, null]), ["c en position 1"]);
  assert.deepEqual(freshHints(["c", null], ["c", null, null]), []);
  assert.deepEqual(hintLetters(third), ["c en position 1", "p en position 4"]);
  assert.deepEqual(hintLetters(["a", " ", "'", null]), ["a en position 1"]);
});
