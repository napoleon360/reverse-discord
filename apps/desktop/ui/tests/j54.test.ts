import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { test } from "node:test";
import { RANKED_GAMES, parseBoard, rankedGame, scoredGame, winRate } from "../src/lib/activityStatsView.ts";
import { composerPlace } from "../src/lib/activityState.ts";
import { FullscreenSwitch } from "../src/lib/fullscreen.ts";
import type { FullscreenMode } from "../src/lib/fullscreen.ts";
import {
  canGiveClue,
  canGuess,
  cleanClue,
  clueNumberLabel,
  clueNumberValue,
  lobbyProblem,
  parseCodenames,
  remainingSeconds,
  resultDetail,
  resultHeadline,
} from "../src/lib/games/codenamesView.ts";
import { notebookFileName, pageEntries, paceSeconds, parseGartic, playersNeeded, stepLabel, TEXT_MAX } from "../src/lib/games/garticView.ts";
import { describeRejection, parseView, seatedIn } from "../src/lib/games/gameSync.ts";
import { parsePartyResult, parseRecords, partyLabel, recordLine, safeColor, strokePath, strokeStyle } from "../src/lib/games/partyResults.ts";
import {
  categoryProblem,
  cleanCategory,
  foldKey,
  gridFull,
  moveCategory,
  parsePetitBac,
  pointsClass,
  secondsLeft,
  sharedAnswer,
  startsRight,
} from "../src/lib/games/petitbacView.ts";
import { guildGroups } from "../src/lib/settingsTree.ts";
import { hearsSpeech } from "../src/lib/speakingRing.ts";
import { captionCommands, playerSrc, readCaptionTracks, readCaptions } from "../src/lib/watchSync.ts";

const source = (path: string): string => readFileSync(new URL(path, import.meta.url), "utf8");

function codenamesRaw(you: Record<string, unknown> | null, key: boolean): Record<string, unknown> {
  return {
    kind: "codenames",
    phase: "playing",
    options: { timer_s: 90, coop_turns: 8, announce: true },
    match: 1,
    server_now: 1_000,
    seats: [
      { user_id: "1", team: "red", role: "spymaster" },
      { user_id: "2", team: "red", role: "agent" },
      { user_id: "3", team: "blue", role: "spymaster" },
      { user_id: "4", team: "blue", role: "agent" },
    ],
    you,
    mode_hint: "versus",
    board: {
      mode: "versus",
      cards: Array.from({ length: 25 }, (_, index) => ({
        word: `MOT${index}`,
        revealed: index === 0,
        color: key || index === 0 ? (index === 0 ? "red" : index < 9 ? "red" : index < 17 ? "blue" : index === 24 ? "assassin" : "neutral") : null,
        by: index === 0 ? "2" : null,
      })),
      starting: "red",
      turn: "red",
      stage: "guess",
      clue: { word: "FRUIT", number: null, guessed: 1, left: null },
      history: [{ team: "red", word: "FRUIT", number: null, by: "1", reveals: [{ card: 0, color: "red", by: "2" }] }],
      picks: [{ card: 3, users: ["2"] }],
      remaining: { red: 8, blue: 8 },
      deadline_ms: 61_000,
      turns: 1,
      turns_left: null,
      winner: null,
      reason: null,
      key,
    },
  };
}

test("codenames view keeps the key flag, the infinite clue and collaborative picks", () => {
  const agent = parseCodenames(codenamesRaw({ team: "red", role: "agent" }, false));
  assert.ok(agent !== null && agent.board !== null);
  assert.equal(agent.board.key, false);
  assert.equal(agent.board.cards.filter((card) => card.color !== null).length, 1);
  assert.equal(agent.board.clue?.number, null);
  assert.equal(clueNumberLabel(agent.board.clue?.number ?? null), "∞");
  assert.deepEqual(agent.board.picks.get(3), ["2"]);
  assert.equal(canGuess(agent), true);
  assert.equal(canGiveClue(agent), false);
  const spymaster = parseCodenames(codenamesRaw({ team: "red", role: "spymaster" }, true));
  assert.ok(spymaster !== null && spymaster.board !== null);
  assert.equal(spymaster.board.key, true);
  assert.equal(spymaster.board.cards.filter((card) => card.color === "assassin").length, 1);
  assert.equal(canGuess(spymaster), false);
  assert.equal(parseCodenames({ kind: "gartic" }), null);
  assert.equal(remainingSeconds(61_000, 1_000, 500), 60);
  assert.equal(remainingSeconds(null, 0, 0), null);
});

test("codenames clue validation and lobby balance messages", () => {
  assert.equal(cleanClue("  Pomme "), "Pomme");
  assert.equal(cleanClue("arc-en-ciel"), "arc-en-ciel");
  assert.equal(cleanClue("deux mots"), null);
  assert.equal(cleanClue("a"), null);
  assert.equal(cleanClue("x".repeat(25)), null);
  assert.equal(cleanClue("R2D2"), null);
  assert.equal(clueNumberValue("inf"), "inf");
  assert.equal(clueNumberValue("12"), 9);
  assert.equal(clueNumberValue("-3"), 0);
  const lobby = parseCodenames({ ...codenamesRaw(null, false), phase: "lobby", seats: [{ user_id: "1", team: "red", role: "spymaster" }] });
  assert.ok(lobby !== null);
  assert.equal(lobbyProblem(lobby, 1), null);
  assert.equal(lobbyProblem(lobby, 0), "Aucun joueur n'est installé.");
  assert.match(lobbyProblem(lobby, 4) ?? "", /Rouge n'a pas encore d'agent/);
  const full = parseCodenames(codenamesRaw(null, false));
  assert.ok(full !== null);
  assert.equal(lobbyProblem(full, 4), null);
  assert.equal(resultHeadline("versus", "blue"), "L'équipe Bleue gagne");
  assert.equal(resultHeadline("coop", "red"), "Mission réussie en coopération");
  assert.equal(resultHeadline("coop", "blue"), "Mission échouée en coopération");
  assert.equal(resultDetail("assassin", 3, 4), "L'assassin a été démasqué. 3 indices · 4 tours");
  assert.equal(resultDetail(null, 1, 1), "1 indice · 1 tour");
});

test("gartic view parses the sealed play, the album and the page journal", () => {
  const view = parseGartic({
    kind: "gartic",
    phase: "playing",
    options: { pace: "express", write_s: 30, draw_s: 45, post_summary: true, announce: true },
    match: 2,
    server_now: 5,
    solo: false,
    players: ["1", "2", "3"],
    play: {
      step: 1,
      steps: 3,
      task: "draw",
      prompt: { task: "write", text: "Un chat pilote", blank: false, background: "#ffffff" },
      draft: { text: "", background: "#ffffff", done: false, points: 12 },
      ready: 1,
      total: 3,
      deadline_ms: 45_005,
    },
    album: null,
  });
  assert.ok(view !== null && view.play !== null);
  assert.equal(view.phase, "playing");
  assert.equal(view.play.task, "draw");
  assert.equal(view.play.prompt?.text, "Un chat pilote");
  assert.equal(stepLabel(view.play), "Étape 2 sur 3");
  assert.equal(paceSeconds(view.options, "draw"), 45);
  assert.equal(paceSeconds({ ...view.options, pace: "custom", draw_s: 150 }, "draw"), 150);
  assert.equal(paceSeconds({ ...view.options, pace: "classic" }, "write"), 45);
  const reveal = parseGartic({
    kind: "gartic",
    phase: "reveal",
    album: {
      notebook: 0,
      cursor: 2,
      auto: true,
      notebooks: [{ owner: "1", pages: 3 }],
      pages: [
        { index: 0, task: "write", author: "1", text: "Un chat pilote", blank: false, reactions: { rire: 2 }, mine: "rire" },
        { index: 1, task: "draw", author: "2", text: "", blank: false, reactions: {}, mine: null },
      ],
    },
  });
  assert.ok(reveal !== null && reveal.album !== null);
  assert.equal(reveal.phase, "reveal");
  assert.equal(reveal.album.pages[0]?.reactions.rire, 2);
  assert.equal(reveal.album.pages[0]?.mine, "rire");
  assert.equal(reveal.album.pages[1]?.task, "draw");
  const journal = [
    { t: "page", index: 1, task: "draw" },
    { t: "op", page: 1, op: { kind: "stroke", id: "a" } },
    { t: "op", page: 2, op: { kind: "stroke", id: "b" } },
  ];
  assert.deepEqual(pageEntries(journal, 1), [{ t: "op", op: { kind: "stroke", id: "a" } }]);
  assert.equal(TEXT_MAX, 120);
  assert.match(playersNeeded(1), /solo/);
  assert.match(playersNeeded(2), /duo/);
  assert.match(playersNeeded(5), /^5 joueurs/);
  assert.equal(notebookFileName("Zoé & Max", new Date(2026, 11, 7)), "carnet-Zoe-Max-20261207.png");
  assert.equal(notebookFileName("", new Date(2026, 0, 2)), "carnet-rcord-20260102.png");
});

test("petit bac view hides answers until review and keeps contests readable", () => {
  const view = parsePetitBac({
    kind: "petitbac",
    phase: "playing",
    options: { rounds: 4, timer_s: 60, rare_letters: false, categories: ["Pays", "Fruit"], announce: true },
    match: 1,
    server_now: 10,
    solo: false,
    players: ["1", "2"],
    bank: [{ id: "pays", name: "Pays" }],
    round: {
      number: 2,
      rounds: 4,
      letter: "B",
      categories: ["Pays", "Fruit"],
      stage: "review",
      deadline_ms: 30_010,
      stop_by: "1",
      mine: ["Belgique", "Banane"],
      filled: { "1": 2, "2": 1 },
      answers: [
        { user_id: "1", texts: ["Belgique", "Banane"], points: [5, 10], bonus: 0, total: 15 },
        { user_id: "2", texts: ["Belgique", ""], points: [5, 0], bonus: 0, total: 5 },
      ],
      contests: [{ index: 0, category: 1, text: "Banane", by: "2", keep: 1, refuse: 0, refused: false, mine: null, voters: ["2"] }],
    },
    ranking: [
      { user_id: "1", score: 40 },
      { user_id: "2", score: 25 },
    ],
    history: [{ letter: "a", points: { "1": 25, "2": 20 } }],
  });
  assert.ok(view !== null && view.round !== null);
  assert.equal(view.round.stage, "review");
  assert.equal(view.round.answers?.[0]?.total, 15);
  assert.equal(view.round.contests[0]?.voters[0], "2");
  assert.equal(view.history[0]?.letter, "A");
  assert.deepEqual(view.bank, ["Pays"]);
  const writing = parsePetitBac({ kind: "petitbac", phase: "playing", round: { stage: "writing", mine: ["", "Bob"] } });
  assert.equal(writing?.round?.answers, null);
  assert.equal(parsePetitBac({ kind: "codenames" }), null);
});

test("petit bac helpers fold accents, validate the category pool and score classes", () => {
  assert.equal(foldKey("Éléphant d'Afrique"), "elephantdafrique");
  assert.equal(sharedAnswer("éléphant", "Elephant !"), true);
  assert.equal(sharedAnswer("Œuf", "oeuf"), true);
  assert.equal(sharedAnswer("Ægle", "aegle"), true);
  assert.equal(sharedAnswer("Ours", "Otarie"), false);
  assert.equal(sharedAnswer("", "Otarie"), false);
  assert.equal(sharedAnswer(undefined, "Otarie"), false);
  assert.equal(startsRight("Éléphant", "E"), true);
  assert.equal(startsRight("Lion", "E"), false);
  assert.equal(startsRight("E", "E"), false);
  assert.equal(cleanCategory("  Métier   du  futur "), "Métier du futur");
  assert.equal(cleanCategory("x"), null);
  assert.equal(cleanCategory("<b>Gras</b>"), null);
  const seven = ["Pays", "Ville", "Prénom", "Animal", "Fruit", "Métier", "Objet"];
  assert.equal(categoryProblem(seven, seven), null);
  assert.match(categoryProblem(seven.slice(0, 6), seven) ?? "", /au moins 7/);
  assert.match(categoryProblem([...seven, "pays"], seven) ?? "", /même nom/);
  const custom = Array.from({ length: 11 }, (_, index) => `Perso ${index + 1}`);
  assert.match(categoryProblem(custom, seven) ?? "", /10 catégories personnalisées/);
  assert.deepEqual(moveCategory(["a", "b", "c"], 2, -1), ["a", "c", "b"]);
  assert.deepEqual(moveCategory(["a", "b", "c"], 0, -1), ["a", "b", "c"]);
  assert.equal(gridFull(["a", "b"], 2), true);
  assert.equal(gridFull(["a", " "], 2), false);
  assert.equal(gridFull(["a"], 2), false);
  assert.equal(pointsClass(10), "unique");
  assert.equal(pointsClass(5), "shared");
  assert.equal(pointsClass(0), "zero");
  assert.equal(secondsLeft(10_000, 0, 500), 10);
  assert.equal(secondsLeft(0, 5, 0), 0);
});

test("result card parsers bound the gartic excerpt and reject unsafe colours", () => {
  assert.equal(safeColor("#AbCdEf", "#000000"), "#AbCdEf");
  assert.equal(safeColor("red;background:url(x)", "#000000"), "#000000");
  assert.equal(safeColor(12, "#0f172a"), "#0f172a");
  assert.equal(strokePath([1, 2, 3, 4], 5), "M5 10 L15 20");
  assert.equal(strokePath([1, 2], 5), "M5 10 L5 10");
  assert.equal(strokePath([1], 5), "");
  assert.equal(strokePath(["a", 2, 3, 4], 5), "M15 20 L15 20");
  assert.equal(strokePath([Number.NaN, 1], 5), "");
  const gartic = parsePartyResult({
    kind: "gartic",
    players: ["1", "2", "3"],
    notebooks: 3,
    steps: 3,
    notebook: {
      owner: "1",
      grid: 5,
      pages: [
        { task: "write", author: "1", text: "Un hérisson skieur", blank: false },
        { task: "draw", author: "2", background: "javascript:alert(1)", blank: false, strokes: [{ c: "#ef4444", w: 6, t: "highlighter", p: [0, 0, 10, 10] }] },
        { task: "draw", author: "3", background: "#ffffff", blank: false, strokes: [] },
      ],
    },
  });
  assert.ok(gartic !== null && gartic.kind === "gartic" && gartic.notebook !== null);
  const drawn = gartic.notebook.pages[1];
  assert.ok(drawn !== undefined && drawn.task === "draw");
  assert.equal(drawn.background, "#f8fafc");
  assert.equal(drawn.strokes[0]?.path, "M0 0 L50 50");
  assert.deepEqual(strokeStyle(drawn.strokes[0]!, drawn.background), { color: "#ef4444", width: 18, opacity: 0.35 });
  assert.equal(gartic.notebook.pages[2]?.blank, true);
  assert.equal(partyLabel(gartic), "Téléphone Arabe Dessiné · 3 carnets · 3 étapes");
  const none = parsePartyResult({ kind: "gartic", players: ["1"], notebooks: 1, steps: 4, notebook: null });
  assert.equal(none?.kind === "gartic" ? none.notebook : "x", null);
  const codenames = parsePartyResult({ kind: "codenames", mode: "coop", winner: "red", reason: "agents", teams: { red: ["1", "2"], blue: [] }, clues: 4, turns: 5 });
  assert.ok(codenames !== null && codenames.kind === "codenames");
  assert.equal(codenames.mode, "coop");
  assert.deepEqual(codenames.teams.red, ["1", "2"]);
  assert.equal(partyLabel(codenames), "Mots Codés · coopération");
  const bac = parsePartyResult({
    kind: "petitbac",
    rounds: 3,
    letters: ["A", "M", "T"],
    ranking: [
      { rank: 1, user_id: "1", score: 90 },
      { rank: 2, user_id: "2", score: 90 },
      { rank: 3, user_id: "3", score: 40 },
    ],
  });
  assert.ok(bac !== null && bac.kind === "petitbac");
  assert.deepEqual(
    bac.ranking.map((row) => row.rank),
    [1, 1, 3],
  );
  assert.equal(partyLabel(bac), "Petit Bac · 3 manches · A, M, T");
  assert.equal(parsePartyResult({ kind: "connect4" }), null);
  const records = parseRecords([{ user_id: "1", score: 120, previous: 90, server: true }, { user_id: "2", score: 40, previous: null, server: false }, { score: 3 }]);
  assert.equal(records.length, 2);
  assert.equal(recordLine(records[0]!, "Alice", "points"), "Record du serveur : Alice, 120 points (ancien record 90)");
  assert.equal(recordLine(records[1]!, "Bob", "jetons"), "Record personnel : Bob, 40 jetons (premier record)");
  assert.deepEqual(parseRecords(null), []);
});

test("guild leaderboard parsing covers the eight games and the viewer rank", () => {
  assert.equal(RANKED_GAMES.length, 8);
  for (const id of ["rcord:connect4", "rcord:chess", "rcord:sketch", "rcord:trivia", "rcord:poker", "rcord:codenames", "rcord:gartic", "rcord:petitbac"]) {
    assert.ok(rankedGame(id), id);
  }
  assert.equal(rankedGame("rcord:whiteboard"), false);
  assert.equal(scoredGame("rcord:petitbac"), true);
  assert.equal(scoredGame("rcord:codenames"), false);
  const board = parseBoard({
    guild_id: "9",
    game_id: "rcord:petitbac",
    enabled: true,
    entries: [{ user_id: "1", games_played: 4, wins: 3, best_score: 180, rank: 1 }, { nope: true }],
    you: { user_id: "7", games_played: 2, wins: 0, best_score: null, rank: 14 },
  });
  assert.equal(board.enabled, true);
  assert.equal(board.entries.length, 1);
  assert.equal(board.entries[0]?.bestScore, 180);
  assert.equal(board.you?.rank, 14);
  assert.equal(winRate(board.entries[0]!), "75 %");
  assert.equal(winRate({ userId: "1", gamesPlayed: 0, wins: 0, bestScore: null, rank: 1 }), "0 %");
  assert.equal(parseBoard(null).enabled, false);
  const admin = guildGroups("Pi", { manage: true, ban: false, audit: false, moderate: false, webhooks: false, follows: false });
  assert.ok(admin.flatMap((group) => group.entries).some((entry) => entry.id === "activities"));
  const member = guildGroups("Pi", { manage: false, ban: false, audit: false, moderate: false, webhooks: true, follows: false });
  assert.ok(!member.flatMap((group) => group.entries).some((entry) => entry.id === "activities"));
});

test("seatedIn reads party rosters from the raw view", () => {
  const codenames = parseView({ kind: "codenames", phase: "lobby", seats: [{ user_id: "1", team: null, role: "agent" }] });
  assert.equal(seatedIn(codenames, "1"), true);
  assert.equal(seatedIn(codenames, "2"), false);
  const gartic = parseView({ kind: "gartic", phase: "reveal", players: ["2"] });
  assert.equal(gartic?.phase, "reveal");
  assert.equal(seatedIn(gartic, "2"), true);
  const bac = parseView({ kind: "petitbac", phase: "match_over", players: ["3"] });
  assert.equal(seatedIn(bac, "3"), true);
  assert.equal(seatedIn(bac, null), false);
  const duel = parseView({ kind: "connect4", phase: "playing", seats: ["1", "2"], you: 1 });
  assert.equal(seatedIn(duel, "2"), true);
  assert.equal(seatedIn(null, "1"), false);
  assert.match(describeRejection({ error: "invalid_clue", reason: "" }), /indice/i);
});

test("speaking ring only lights inside the shared voice channel or call", () => {
  const base = {
    speaking: { "1": true, "2": true, "3": true },
    voice: { connected: true, channelId: "50" },
    user: { id: "1" },
    voiceStates: { "1": { channelId: "50" }, "2": { channelId: "50" }, "3": { channelId: "60" } },
  };
  assert.equal(hearsSpeech(base, "1"), true);
  assert.equal(hearsSpeech(base, "2"), true);
  assert.equal(hearsSpeech(base, "3"), false);
  assert.equal(hearsSpeech({ ...base, voice: { connected: false, channelId: null } }, "2"), false);
  assert.equal(hearsSpeech({ ...base, voice: { connected: true, channelId: "60" } }, "2"), false);
  assert.equal(hearsSpeech({ ...base, voice: { connected: true, channelId: "60" } }, "3"), true);
  assert.equal(hearsSpeech({ ...base, speaking: {} }, "2"), false);
  assert.equal(hearsSpeech({ ...base, voiceStates: {} }, "2"), false);
});

test("composer launcher targets the active voice channel of the same guild", () => {
  const channels = [
    { id: "50", name: "Salon vocal" },
    { id: "10", name: "général" },
  ];
  const inVoice = { voice: { connected: true, guildId: "9", channelId: "50" }, channels };
  assert.deepEqual(composerPlace(inVoice, "10", "9", "#général"), { channelId: "50", guildId: "9", title: "Salon vocal", voice: true });
  assert.deepEqual(composerPlace(inVoice, "11", "8", "#autre"), { channelId: "11", guildId: "8", title: "#autre", voice: false });
  const idle = { voice: { connected: false, guildId: null, channelId: null }, channels };
  assert.deepEqual(composerPlace(idle, "10", "9", "#général"), { channelId: "10", guildId: "9", title: "#général", voice: false });
  const call = { voice: { connected: true, guildId: null, channelId: "77" }, channels };
  assert.deepEqual(composerPlace(call, "77", null, "Alice"), { channelId: "77", guildId: null, title: "Alice", voice: true });
  assert.deepEqual(composerPlace(call, "78", null, "Bob"), { channelId: "78", guildId: null, title: "Bob", voice: false });
  const unnamed = { voice: { connected: true, guildId: "9", channelId: "51" }, channels };
  assert.equal(composerPlace(unnamed, "10", "9", "#général").title, "votre salon vocal");
});

test("watch together captions follow the local preference and the player modules", () => {
  assert.equal(readCaptions("on"), true);
  assert.equal(readCaptions("off"), false);
  assert.equal(readCaptions(null), false);
  assert.equal(new URL(playerSrc("dQw4w9WgXcQ", "https://rcord.example", 0, true)).searchParams.get("cc_load_policy"), "1");
  assert.equal(new URL(playerSrc("dQw4w9WgXcQ", "https://rcord.example", 0)).searchParams.get("cc_load_policy"), "0");
  assert.deepEqual(captionCommands(true), [
    ["loadModule", ["captions"]],
    ["loadModule", ["cc"]],
    ["setOption", ["captions", "reload", true]],
  ]);
  assert.deepEqual(captionCommands(false), [
    ["setOption", ["captions", "track", {}]],
    ["unloadModule", ["captions"]],
    ["unloadModule", ["cc"]],
  ]);
  assert.equal(readCaptionTracks(JSON.stringify({ event: "apiInfoDelivery", info: { namespaces: ["player", "captions"] } })), true);
  assert.equal(readCaptionTracks({ event: "apiInfoDelivery", info: { modules: ["annotations_module"] } }), false);
  assert.equal(readCaptionTracks({ event: "apiInfoDelivery", info: { currentTime: 4 } }), null);
  assert.equal(readCaptionTracks({ event: "onReady" }), null);
  assert.equal(readCaptionTracks("{"), null);
});

test("fullscreen switch prefers the native API and falls back to a themed window", async () => {
  const seen: FullscreenMode[] = [];
  let active: unknown = null;
  const host = { fullscreenEnabled: true, fullscreenElement: null as Element | null, exitFullscreen: async () => { active = null; host.fullscreenElement = null; } };
  const element = {
    requestFullscreen: async () => {
      active = element;
      host.fullscreenElement = element as unknown as Element;
    },
  } as unknown as HTMLElement;
  const screen = new FullscreenSwitch((mode) => seen.push(mode), () => host as unknown as Document);
  assert.equal(await screen.toggle(element), "native");
  assert.equal(active, element);
  host.fullscreenElement = null;
  screen.sync();
  assert.equal(screen.mode, "off");
  const refused = { requestFullscreen: async () => Promise.reject(new Error("denied")) } as unknown as HTMLElement;
  assert.equal(await screen.enter(refused), "window");
  let stopped = false;
  const escape = { key: "Escape", preventDefault: () => undefined, stopPropagation: () => (stopped = true) } as unknown as KeyboardEvent;
  assert.equal(screen.escape(escape), true);
  assert.equal(stopped, true);
  await Promise.resolve();
  assert.equal(screen.mode, "off");
  assert.equal(screen.escape(escape), false);
  const disabled = new FullscreenSwitch(() => undefined, () => ({ ...host, fullscreenEnabled: false }) as unknown as Document);
  assert.equal(await disabled.enter(element), "window");
  assert.deepEqual(seen, ["native", "off", "window", "off"]);
});

test("layers keep modals above watch together, popovers and stages", () => {
  const theme = source("../src/theme.css");
  const value = (name: string): number => Number(new RegExp(`--z-${name}:\\s*(\\d+)`).exec(theme)?.[1] ?? Number.NaN);
  assert.ok(value("drawer") < value("banner"));
  assert.ok(value("banner") < value("stage"));
  assert.ok(value("stage") < value("pip"));
  assert.ok(value("pip") < value("fullscreen"));
  assert.ok(value("fullscreen") < value("popover"));
  assert.ok(value("popover") < value("modal"));
  assert.ok(value("modal") < value("toast"));
  assert.match(source("../src/components/WatchTogether.svelte"), /z-index: var\(--z-pip\)/);
  assert.match(source("../src/components/PollComposer.svelte"), /var\(--z-modal\)/);
  const components = new URL("../src/components/", import.meta.url);
  const files = readdirSync(components, { recursive: true }).filter((name): name is string => typeof name === "string" && name.endsWith(".svelte"));
  const raw = files.filter((name) => /z-index:\s*\d{2,}/.test(readFileSync(new URL(name.replaceAll("\\", "/"), components), "utf8")));
  assert.deepEqual(raw, []);
});

test("word bank and category bank never enter the client bundle", () => {
  const sources = new URL("../src/", import.meta.url);
  const files = readdirSync(sources, { recursive: true }).filter((name): name is string => typeof name === "string" && /\.(ts|svelte)$/.test(name));
  for (const name of files) {
    const text = readFileSync(new URL(name.replaceAll("\\", "/"), sources), "utf8");
    assert.doesNotMatch(text, /codenames_fr|petitbac_categories|data\/games\//, name);
  }
  const shell = source("../src/components/ActivityStageShell.svelte");
  for (const room of ["CodenamesRoom", "GarticRoom", "PetitBacRoom", "ActivityLeaderboard"]) {
    assert.match(shell, new RegExp(`import\\("\\./activities/${room}\\.svelte"\\)`), room);
  }
});
