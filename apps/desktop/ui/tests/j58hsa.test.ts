import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { test } from "node:test";
import { chanceText, percentText, pillText, reachText, trackHand, trackerInput } from "../src/lib/games/handOdds.ts";
import type { Tracking } from "../src/lib/games/handOdds.ts";
import {
  BUILTIN_PRESETS,
  LAST_PRESET_NAME,
  LOBBY_GAMES,
  PERSONAL_MAX,
  PETITBAC_PACK_IDS,
  RULE_STEPS,
  activePack,
  activePreset,
  matchesPatch,
  packCategories,
  pickOptions,
  presetName,
  readShelves,
  reorder,
  restoreOptions,
  shelfOf,
  withLast,
  withSaved,
  withoutSaved,
  writeShelves,
} from "../src/lib/games/lobbyKit.ts";
import type { PresetSpec } from "../src/lib/games/lobbyKit.ts";
import { DEFAULT_POKER_OPTIONS, POKER_EVERY_HANDS, POKER_EVERY_MINUTES, POKER_SMALL_BLINDS, POKER_STACKS, POKER_TURNS, cardsFrom, parsePokerBoard } from "../src/lib/games/pokerView.ts";
import { SKETCH_DRAW, SKETCH_HINTS, SKETCH_ROUNDS, TRIVIA_COUNTS, TRIVIA_TIMES } from "../src/lib/games/partyView.ts";
import { CODENAMES_TIMERS, COOP_TURNS } from "../src/lib/games/codenamesView.ts";
import { DRAW_CHOICES, PACES, WRITE_CHOICES } from "../src/lib/games/garticView.ts";
import { ROUND_CHOICES, TIMER_CHOICES, foldKey, parsePetitBac } from "../src/lib/games/petitbacView.ts";
import { TURN_CHOICES } from "../src/lib/games/connect4View.ts";
import { rovingIndex, segmentStep } from "../src/lib/segmented.ts";
import { selectAction } from "../src/lib/selectModel.ts";

const RANKS = "23456789TJQKA";
const SUITS = "shdc";

function source(relative: string): string {
  return readFileSync(new URL(`../src/${relative}`, import.meta.url), "utf8");
}

function fiveCategory(cards: string[]): number {
  const ranks = cards.map((card) => RANKS.indexOf(card.charAt(0))).sort((left, right) => right - left);
  const flush = cards.every((card) => card.charAt(1) === cards[0]?.charAt(1));
  const distinct = [...new Set(ranks)];
  const wheel = distinct.length === 5 && ranks.join(",") === "12,3,2,1,0";
  const straight = distinct.length === 5 && ((ranks[0] ?? 0) - (ranks[4] ?? 0) === 4 || wheel);
  const top = wheel ? 3 : (ranks[0] ?? 0);
  if (straight && flush) {
    return top === 12 ? 9 : 8;
  }
  const groups = distinct.map((rank) => ranks.filter((entry) => entry === rank).length).sort((left, right) => right - left);
  if (groups[0] === 4) {
    return 7;
  }
  if (groups[0] === 3 && groups[1] === 2) {
    return 6;
  }
  if (flush) {
    return 5;
  }
  if (straight) {
    return 4;
  }
  if (groups[0] === 3) {
    return 3;
  }
  if (groups[0] === 2 && groups[1] === 2) {
    return 2;
  }
  return groups[0] === 2 ? 1 : 0;
}

function bestCategory(cards: string[]): number {
  let best = 0;
  for (let a = 0; a < cards.length; a += 1) {
    for (let b = a + 1; b < cards.length; b += 1) {
      const five = cards.filter((_, index) => index !== a && index !== b);
      if (cards.length === 7) {
        best = Math.max(best, fiveCategory(five));
      }
    }
  }
  if (cards.length === 6) {
    for (let skip = 0; skip < 6; skip += 1) {
      best = Math.max(best, fiveCategory(cards.filter((_, index) => index !== skip)));
    }
  }
  if (cards.length === 5) {
    best = fiveCategory(cards);
  }
  return best;
}

function oracle(hole: string, board: string): number[] {
  const known = [...hole.split(" "), ...board.split(" ").filter((code) => code !== "")];
  const deck: string[] = [];
  for (const rank of RANKS) {
    for (const suit of SUITS) {
      const code = `${rank}${suit}`;
      if (!known.includes(code)) {
        deck.push(code);
      }
    }
  }
  const hist = new Array<number>(10).fill(0);
  const left = 5 - (known.length - 2);
  if (left === 1) {
    for (const card of deck) {
      hist[bestCategory([...known, card])] += 1;
    }
  } else if (left === 2) {
    for (let a = 0; a < deck.length; a += 1) {
      for (let b = a + 1; b < deck.length; b += 1) {
        hist[bestCategory([...known, deck[a] ?? "", deck[b] ?? ""])] += 1;
      }
    }
  } else {
    hist[bestCategory(known)] += 1;
  }
  return hist;
}

const ORDER = ["high_card", "pair", "two_pair", "trips", "straight", "flush", "full_house", "quads", "straight_flush", "royal_flush"];

function track(hole: string, board = ""): Tracking {
  const tracking = trackHand(cardsFrom(hole), board === "" ? [] : cardsFrom(board));
  assert.ok(tracking !== null, `${hole} | ${board}`);
  return tracking;
}

function row(tracking: Tracking, category: string) {
  const found = tracking.rows.find((entry) => entry.category === category);
  assert.ok(found !== undefined, category);
  return found;
}

function agreesWithOracle(hole: string, board: string): Tracking {
  const tracking = track(hole, board);
  const expected = oracle(hole, board);
  for (let index = 0; index < 10; index += 1) {
    assert.equal(row(tracking, ORDER[index] ?? "").hits, expected[index], `${hole} | ${board} : ${ORDER[index]}`);
  }
  const live = tracking.rows.filter((entry) => entry.status === "current" || entry.status === "possible");
  const sum = live.reduce((total, entry) => total + (entry.probability ?? 0), 0);
  assert.ok(Math.abs(sum - 1) < 1e-9, `somme ${sum}`);
  assert.equal(
    tracking.rows.filter((entry) => entry.status === "beaten" || entry.status === "impossible").reduce((total, entry) => total + (entry.probability ?? 0), 0),
    0,
  );
  return tracking;
}

test("preflop : a pocket pair is the current hand and high card is already beaten", () => {
  const pair = track("6s 6h");
  assert.equal(pair.street, "preflop");
  assert.equal(pair.label, "Paire de 6");
  assert.equal(row(pair, "pair").status, "current");
  assert.equal(row(pair, "high_card").status, "beaten");
  for (const category of ["two_pair", "trips", "straight", "flush", "full_house", "quads", "straight_flush", "royal_flush"]) {
    assert.equal(row(pair, category).status, "possible", category);
    assert.equal(row(pair, category).probability, null, category);
  }
  assert.equal(row(pair, "trips").need, 1);
  assert.equal(row(pair, "quads").need, 2);
  assert.equal(row(pair, "flush").need, 4);
  assert.equal(row(pair, "flush").reach, "board");
  assert.equal(row(pair, "trips").reach, "hand");
  assert.equal(reachText(row(pair, "trips")), "Accessible · 1 carte du tableau suffit");
  assert.equal(reachText(row(pair, "flush")), "Théorique · il faut 4 cartes précises du tableau");
});

test("preflop : high card versus what suited broadway cards make accessible", () => {
  const low = track("6s 2d");
  assert.equal(low.label, "Hauteur 6");
  assert.equal(row(low, "high_card").status, "current");
  assert.equal(row(low, "pair").need, 1);
  assert.equal(row(low, "royal_flush").need, 5);
  assert.equal(row(low, "royal_flush").reach, "board");
  assert.equal(row(low, "straight").need, 3);
  const seven = track("7s 2d");
  assert.equal(row(seven, "straight").need, 4);
  assert.equal(row(seven, "straight").reach, "board");
  const broadway = track("As Ks");
  assert.equal(broadway.label, "Hauteur As");
  assert.equal(row(broadway, "royal_flush").need, 3);
  assert.equal(row(broadway, "royal_flush").reach, "hand");
  assert.equal(row(broadway, "straight_flush").need, 4);
  assert.equal(row(broadway, "flush").need, 3);
  assert.equal(row(broadway, "straight").need, 3);
  assert.deepEqual(broadway.draws, []);
});

test("flop : the exact flush draw counts every one of the 1 081 runouts", () => {
  const tracking = agreesWithOracle("Ah Kh", "2h 7h Jc");
  assert.equal(tracking.total, 1081);
  assert.equal(tracking.street, "flop");
  assert.equal(tracking.label, "Hauteur As");
  assert.ok(tracking.draws.includes("Tirage couleur"));
  assert.equal(row(tracking, "flush").hits, 378);
  assert.equal(chanceText(row(tracking, "flush"), tracking), "35,0 %");
  assert.equal(row(tracking, "royal_flush").status, "impossible");
  assert.equal(row(tracking, "straight_flush").status, "impossible");
  assert.equal(row(tracking, "full_house").status, "impossible");
  assert.equal(row(tracking, "straight").status, "possible");
});

test("flop : open-ended and gutshot straight draws are told apart", () => {
  const open = agreesWithOracle("8s 9d", "6c 7h Ks");
  assert.ok(open.draws.includes("Tirage quinte par les deux bouts"), open.draws.join());
  const gutshot = agreesWithOracle("8s 9d", "5c 6h Ks");
  assert.ok(gutshot.draws.includes("Tirage quinte ventrale"), gutshot.draws.join());
  const wheel = track("As 2d", "3c 4h Kd");
  assert.ok(wheel.draws.includes("Tirage quinte par un bout"), wheel.draws.join());
  const turnOpen = agreesWithOracle("8s 9d", "6c 7h Ks 2d");
  assert.equal(row(turnOpen, "straight").hits, 8);
  assert.equal(chanceText(row(turnOpen, "straight"), turnOpen), "8 cartes · 17,4 %");
});

test("flop and turn : a set improves to a full house or quads", () => {
  const flop = agreesWithOracle("7s 7d", "7c Kh 2s");
  assert.equal(flop.label, "Brelan de 7");
  assert.equal(row(flop, "trips").status, "current");
  assert.equal(row(flop, "full_house").status, "possible");
  assert.equal(row(flop, "quads").status, "possible");
  assert.equal(row(flop, "flush").status, "impossible");
  const turn = agreesWithOracle("7s 7d", "7c Kh 2s 9d");
  assert.equal(turn.total, 46);
  assert.equal(row(turn, "full_house").hits, 9);
  assert.equal(chanceText(row(turn, "full_house"), turn), "9 cartes · 19,6 %");
  assert.equal(row(turn, "quads").hits, 1);
  assert.deepEqual(row(turn, "quads").outs, ["7h"]);
  assert.equal(row(turn, "trips").hits, 36);
  assert.equal(row(turn, "pair").status, "beaten");
  assert.equal(row(turn, "flush").status, "impossible");
});

test("turn : a flush that can no longer come is impossible and the outs are exact", () => {
  const tracking = agreesWithOracle("As Kd", "2c 7h Jc 4d");
  assert.equal(row(tracking, "flush").status, "impossible");
  assert.equal(row(tracking, "flush").probability, 0);
  assert.equal(row(tracking, "pair").hits, 18);
  assert.equal(row(tracking, "pair").outs.length, 18);
  assert.equal(chanceText(row(tracking, "pair"), tracking), "18 cartes · 39,1 %");
  assert.equal(row(tracking, "straight").status, "impossible");
});

test("river : the final hand stays alone and everything stronger is impossible", () => {
  const tracking = agreesWithOracle("As Kd", "2c 7h Jc 4d 9s");
  assert.equal(tracking.street, "river");
  assert.equal(tracking.total, 1);
  assert.equal(row(tracking, "high_card").status, "current");
  assert.equal(row(tracking, "high_card").probability, 1);
  for (const category of ORDER.slice(1)) {
    assert.equal(row(tracking, category).status, "impossible", category);
  }
  assert.deepEqual(tracking.draws, []);
  const twoPair = track("Ks 6d", "Kh 6c 2s 9h 3d");
  assert.equal(twoPair.label, "Double paire (Rois et 6)");
  assert.equal(row(twoPair, "high_card").status, "beaten");
  assert.equal(row(twoPair, "pair").status, "beaten");
});

test("royal flush : possible while the ten of spades can come, impossible once it cannot", () => {
  const flop = agreesWithOracle("As Ks", "Qs Js 3d");
  assert.equal(row(flop, "royal_flush").status, "possible");
  assert.equal(row(flop, "royal_flush").hits, 46);
  const turn = agreesWithOracle("As Ks", "Qs Js 3d 5c");
  assert.deepEqual(row(turn, "royal_flush").outs, ["Ts"]);
  assert.equal(chanceText(row(turn, "royal_flush"), turn), "1 carte · 2,2 %");
  const blocked = agreesWithOracle("As Ks", "Qs Jd 9c 2h");
  assert.equal(row(blocked, "royal_flush").status, "impossible");
  const flushLabel = track("As 9s", "2s 5s Js");
  assert.equal(flushLabel.label, "Couleur à Pique");
  const royal = track("As Ks", "Qs Js Ts");
  assert.equal(royal.label, "Quinte flush royale");
  assert.equal(row(royal, "royal_flush").status, "current");
  assert.equal(row(royal, "royal_flush").probability, 1);
});

test("the tracker only reads your own cards and goes neutral when you fold or watch", () => {
  const board = parsePokerBoard({
    seats: [
      { seat: 0, user_id: "1", stack: 900, cards: ["6s", "6h"], in_hand: true, folded: false },
      { seat: 1, user_id: "2", stack: 900, cards: ["As", "Ad"], in_hand: true, folded: false },
    ],
    hand: { number: 3, board: ["6c", "Kd", "2h"], stage: "betting", street: "flop" },
  });
  assert.ok(board !== null && board.hand !== null);
  const mine = board.seats[0] ?? null;
  const input = trackerInput(mine, board.hand);
  assert.deepEqual(input?.hole.map((card) => card.code), ["6s", "6h"]);
  assert.deepEqual(input?.board.map((card) => card.code), ["6c", "Kd", "2h"]);
  assert.equal(trackerInput(null, board.hand), null);
  assert.equal(trackerInput(mine === null ? null : { ...mine, folded: true }, board.hand), null);
  assert.equal(trackerInput(mine === null ? null : { ...mine, out: 2 }, board.hand), null);
  assert.equal(trackerInput(mine === null ? null : { ...mine, cards: null }, board.hand), null);
  assert.equal(trackerInput(mine, null), null);
  assert.equal(trackerInput(mine, { ...board.hand, stage: "payout" }), null);
  assert.ok(trackerInput(mine, { ...board.hand, stage: "payout", board: cardsFrom("6c Kd 2h 9s 3c") }) !== null);
  const tracking = trackHand(input?.hole ?? [], input?.board ?? []);
  assert.equal(tracking?.label, "Brelan de 6");
  assert.equal(pillText(track("8s 9d", "6c 7h Kh")), "Hauteur Roi · Tirage quinte par les deux bouts");
  const odds = source("lib/games/handOdds.ts");
  assert.doesNotMatch(odds, /^import (?!type)/m);
  assert.doesNotMatch(odds, /seats|toAct|ranking/);
});

test("odds are computed in under 5 ms and remembered per cards", () => {
  const flops = ["2c 3d 9h", "Tc Qd 4h", "Qs 5c 5d", "Ah 8c 3s", "Kc Kd 7h", "4s 6s 8s", "9c Th Qd", "2d 2h 2s"];
  for (const flop of flops) {
    track("Js Jd", flop);
  }
  const times: number[] = [];
  for (let first = 0; first < 13; first += 1) {
    const board = `${RANKS.charAt(first)}c ${RANKS.charAt((first + 4) % 13)}d ${RANKS.charAt((first + 8) % 13)}h`;
    const started = performance.now();
    track("9s 8s", board);
    times.push(performance.now() - started);
  }
  times.sort((left, right) => left - right);
  const median = times[Math.floor(times.length / 2)] ?? 0;
  assert.ok(median < 5, `médiane ${median.toFixed(2)} ms`);
  const first = track("9s 8s", "2c 6d Th");
  assert.equal(track("8s 9s", "2c 6d Th"), first);
  assert.equal(trackHand(cardsFrom("9s 9s"), []), null);
  assert.equal(trackHand(cardsFrom("9s"), []), null);
  assert.equal(trackHand(cardsFrom("9s 8s"), cardsFrom("2c 6d")), null);
  assert.equal(percentText(0), "0 %");
  assert.equal(percentText(1 / 1081), "0,1 %");
  assert.equal(percentText(0.00001), "< 0,1 %");
  assert.equal(percentText(1), "100 %");
});

test("every tracker status pairs an icon with its text, the Poker header gives the decision time and seats leave as they arrive", () => {
  const side = source("components/activities/PokerSide.svelte");
  for (const [status, label, icon] of [
    ["current", "Actuelle", "star"],
    ["beaten", "Déjà dépassée", "check"],
    ["possible", "Possible", "sparkle"],
    ["impossible", "Impossible", "ban"],
  ]) {
    assert.ok(side.includes(`${status}: { label: "${label}", icon: "${icon}" }`), status);
  }
  assert.match(side, /<span class="now" data-testid="poker-tracker-current"><Icon name=\{STATUS\.current\.icon\} size=\{10\} \/>\{STATUS\.current\.label\}<\/span>/);
  assert.match(side, /<span class="status"><Icon name=\{STATUS\[row\.status\]\.icon\} size=\{12\} \/>\{STATUS\[row\.status\]\.label\}<\/span>/);
  const lobby = source("components/activities/PokerLobby.svelte");
  assert.match(lobby, /\{ icon: "users" as const, text: playersBadge\(2, board\.lobby\.max\) \}/);
  assert.match(lobby, /\{ icon: "clock" as const, text: `\$\{options\.turn_s\} s pour décider`, testid: "poker-lobby-pace" \}/);
  assert.match(lobby, /\{ icon: "bot" as const, text: "Robots disponibles" \}/);
  const seat = source("components/activities/lobby/LobbySeat.svelte");
  assert.match(seat, /transition:fly=\{appear\}/);
  assert.doesNotMatch(seat, /\bin:fly=/);
  assert.match(seat, /duration: \$motion\.reduced \? 0 : 180/);
});

test("segmented controls wrap with the arrows, skip disabled pills and honour Home, End and Space", () => {
  const options = [{ value: 1 }, { value: 2, disabled: true }, { value: 3 }, { value: 4 }];
  assert.equal(segmentStep(options, 0, "ArrowRight"), 2);
  assert.equal(segmentStep(options, 3, "ArrowRight"), 0);
  assert.equal(segmentStep(options, 0, "ArrowLeft"), 3);
  assert.equal(segmentStep(options, 2, "ArrowUp"), 0);
  assert.equal(segmentStep(options, 2, "Home"), 0);
  assert.equal(segmentStep(options, 0, "End"), 3);
  assert.equal(segmentStep(options, 2, " "), 2);
  assert.equal(segmentStep(options, 1, "Enter"), null);
  assert.equal(segmentStep(options, 0, "a"), null);
  assert.equal(segmentStep([], 0, "ArrowRight"), null);
  const labelled = options.map((entry) => ({ ...entry, label: String(entry.value) }));
  assert.equal(rovingIndex(labelled, 3), 2);
  assert.equal(rovingIndex(labelled, 2), 0);
  assert.equal(rovingIndex(labelled, 9), 0);
});

test("RcordSelect keeps its keyboard contract and its combobox and listbox semantics", () => {
  assert.equal(selectAction({ key: "ArrowDown" }, false), "open");
  assert.equal(selectAction({ key: "ArrowDown" }, true), "next");
  assert.equal(selectAction({ key: "ArrowUp" }, true), "previous");
  assert.equal(selectAction({ key: "Enter" }, true), "commit");
  assert.equal(selectAction({ key: "Escape" }, true), "close");
  assert.equal(selectAction({ key: "Tab" }, true), "commit-leave");
  assert.equal(selectAction({ key: "Tab" }, false), null);
  const select = source("components/RcordSelect.svelte");
  for (const attribute of [
    'role="combobox"',
    'aria-haspopup="listbox"',
    "aria-expanded={open}",
    "aria-controls={listId}",
    "aria-activedescendant=",
    'role="listbox"',
    'role="option"',
    "aria-selected={index === selectedIndex}",
    'popover="manual"',
    "use:portal",
  ]) {
    assert.ok(select.includes(attribute), attribute);
  }
  assert.match(select, /\.open \.chevron \{\s*transform: rotate\(180deg\);/);
  const segmented = source("components/RcordSegmented.svelte");
  for (const attribute of ['role="radiogroup"', 'role="radio"', "aria-checked={on}", "tabindex={index === roving ? 0 : -1}"]) {
    assert.ok(segmented.includes(attribute), attribute);
  }
  const checkbox = source("components/RcordCheckbox.svelte");
  assert.ok(checkbox.includes('role="checkbox"') && checkbox.includes("aria-checked={checked}"));
  for (const file of ["components/RcordSegmented.svelte", "components/RcordCheckbox.svelte", "components/activities/lobby/ActivityLobbyShell.svelte"]) {
    assert.match(source(file), /prefers-reduced-motion: reduce/, file);
  }
});

test("no native select, checkbox, radio or number field is left in the mini-games and the launcher", () => {
  const folder = new URL("../src/components/activities/", import.meta.url);
  const files = readdirSync(folder, { recursive: true })
    .filter((name): name is string => typeof name === "string" && name.endsWith(".svelte"))
    .map((name) => `components/activities/${name.replaceAll("\\", "/")}`);
  files.push("components/ActivityLauncherModal.svelte", "components/ActivityStageShell.svelte", "components/guild/GuildActivities.svelte");
  for (const file of files) {
    const text = source(file);
    assert.doesNotMatch(text, /<select\b/, file);
    assert.doesNotMatch(text, /type="(checkbox|radio|number)"/, file);
    assert.doesNotMatch(text, /class="ui-choice/, file);
  }
  assert.match(source("components/activities/PokerActions.svelte"), /class="slider rcord-range"/);
});

test("every lobby goes through the shared shell, lazily, and the tracker evaluator is loaded on demand", () => {
  for (const file of [
    "GameLobby",
    "PokerLobby",
    "SketchLobby",
    "TriviaLobby",
    "PetitBacLobby",
    "GarticRoom",
    "CodenamesRoom",
  ]) {
    assert.match(source(`components/activities/${file}.svelte`), /<ActivityLobbyShell\b/, file);
  }
  const shell = source("components/activities/lobby/ActivityLobbyShell.svelte");
  assert.match(shell, /<div class="dock"[\s\S]*?data-testid=\{`\$\{testid\}-notice`\}[\s\S]*?<div class="actions">/);
  assert.match(source("components/activities/PokerLobby.svelte"), /notice=\{VIRTUAL_CHIPS\}/);
  const room = source("components/activities/PokerRoom.svelte");
  assert.match(room, /import\("\.\.\/\.\.\/lib\/games\/handOdds"\)/);
  assert.doesNotMatch(room, /^\s*import (?!type)[^;]*handOdds/m);
  for (const file of ["App.svelte", "lib/store.ts", "components/ActivityStageShell.svelte"]) {
    assert.doesNotMatch(source(file), /lobbyKit|handOdds|ActivityLobbyShell|RcordSegmented|RcordCheckbox/, file);
  }
});

test("built-in presets only use values the game engines accept and the defaults match a preset", () => {
  for (const game of LOBBY_GAMES) {
    assert.ok(BUILTIN_PRESETS[game].length >= 2, game);
    assert.equal(RULE_STEPS[game].length, 3, game);
    assert.equal(new Set(BUILTIN_PRESETS[game].map((preset) => preset.id)).size, BUILTIN_PRESETS[game].length, game);
  }
  for (const preset of BUILTIN_PRESETS.poker) {
    assert.ok(POKER_STACKS.includes(preset.patch.stack as number));
    assert.ok(POKER_SMALL_BLINDS.includes(preset.patch.small_blind as number));
    assert.ok(POKER_TURNS.includes(preset.patch.turn_s as number));
    const every = preset.patch.progression === "minutes" ? POKER_EVERY_MINUTES : preset.patch.progression === "hands" ? POKER_EVERY_HANDS : [0];
    assert.ok(every.includes(preset.patch.every as number), preset.id);
  }
  assert.equal(activePreset(BUILTIN_PRESETS.poker, { ...DEFAULT_POKER_OPTIONS }), "classic");
  for (const preset of BUILTIN_PRESETS.sketch) {
    assert.ok(SKETCH_ROUNDS.includes(preset.patch.rounds as number) && SKETCH_DRAW.includes(preset.patch.draw_s as number) && SKETCH_HINTS.includes(preset.patch.hints as number));
  }
  assert.equal(activePreset(BUILTIN_PRESETS.sketch, { rounds: 3, draw_s: 75, hints: 2 }), "classic");
  for (const preset of BUILTIN_PRESETS.trivia) {
    assert.ok(TRIVIA_COUNTS.includes(preset.patch.count as number) && TRIVIA_TIMES.includes(preset.patch.answer_s as number));
  }
  for (const preset of BUILTIN_PRESETS.codenames) {
    assert.ok(CODENAMES_TIMERS.includes(preset.patch.timer_s as number) && COOP_TURNS.includes(preset.patch.coop_turns as number));
  }
  assert.equal(activePreset(BUILTIN_PRESETS.codenames, { timer_s: 0, coop_turns: 9, announce: true }), "relaxed");
  for (const preset of BUILTIN_PRESETS.gartic) {
    const pace = PACES.find((entry) => entry.value === preset.patch.pace);
    assert.ok(pace !== undefined && (pace.value === "custom" || (pace.write === preset.patch.write_s && pace.draw === preset.patch.draw_s)), preset.id);
    assert.ok(WRITE_CHOICES.includes(preset.patch.write_s as number) && DRAW_CHOICES.includes(preset.patch.draw_s as number));
  }
  for (const preset of BUILTIN_PRESETS.petitbac) {
    assert.ok(ROUND_CHOICES.includes(preset.patch.rounds as number) && TIMER_CHOICES.includes(preset.patch.timer_s as number));
  }
  assert.equal(activePreset(BUILTIN_PRESETS.petitbac, { rounds: 5, timer_s: 75, categories: [] }), "classic");
  for (const preset of BUILTIN_PRESETS.connect4) {
    const rules = preset.patch.rules as Record<string, unknown>;
    assert.ok(TURN_CHOICES.some((choice) => choice.value === rules.turn_s));
  }
  assert.equal(activePreset(BUILTIN_PRESETS.chess, { series: "single", opening: "random", rules: { base_s: 600, increment_s: 0, takeback: false } }), "classic");
  assert.equal(activePreset(BUILTIN_PRESETS.chess, { series: "single", rules: { base_s: 420, increment_s: 0 } }), null);
  assert.ok(matchesPatch({ a: [1, 2], b: { c: 1, d: 2 } }, { a: [1, 2], b: { c: 1 } }));
  assert.ok(!matchesPatch({ a: [1, 2] }, { a: [2, 1] }));
});

test("personal presets are validated, bounded per game and kept apart from the last settings", () => {
  const spec: PresetSpec = {
    rounds: { kind: "one", values: [3, 5, 8] },
    announce: { kind: "flag" },
    categories: { kind: "texts", max: 40, chars: 32 },
    bots: { kind: "many", values: ["beginner", "expert"], max: 7 },
    rules: { kind: "group", fields: { turn_s: { kind: "one", values: [15, 30] }, base_s: { kind: "int", min: 0, max: 10800 } } },
  };
  assert.deepEqual(restoreOptions({ rules: { base_s: 450 } }, spec), { rules: { base_s: 450 } });
  assert.equal(restoreOptions({ rules: { base_s: 450.5 } }, spec), null);
  assert.equal(restoreOptions({ rules: { base_s: 20000 } }, spec), null);
  assert.deepEqual(restoreOptions({ rounds: 5, announce: false, extra: 1, rules: { turn_s: 15, takeback: true } }, spec), {
    rounds: 5,
    announce: false,
    rules: { turn_s: 15 },
  });
  assert.deepEqual(restoreOptions({ rounds: 4, announce: "oui", categories: ["Pays", 3], bots: ["god"] }, spec), null);
  assert.deepEqual(restoreOptions({ rounds: 4, bots: ["expert", "beginner"] }, spec), { bots: ["expert", "beginner"] });
  assert.equal(restoreOptions("nope", spec), null);
  assert.deepEqual(pickOptions({ rounds: 3, secret: "x", rules: { turn_s: 30, other: 1 } }, spec), { rounds: 3, rules: { turn_s: 30 } });
  assert.equal(presetName("  Ma   soirée  "), "Ma soirée");
  assert.equal(presetName(""), null);
  assert.equal(presetName("<b>"), null);
  assert.equal(presetName("x".repeat(33)), null);
  let shelves = readShelves(null);
  for (let index = 0; index < PERSONAL_MAX; index += 1) {
    const saved = withSaved(shelves, "petitbac", `Soirée ${index}`, { rounds: 3 }, index);
    assert.ok(saved.ok);
    shelves = saved.shelves;
  }
  const full = withSaved(shelves, "petitbac", "Une de trop", { rounds: 3 }, 9);
  assert.ok(!full.ok && full.reason.includes(`${PERSONAL_MAX} préréglages au plus`));
  const replaced = withSaved(shelves, "petitbac", "soirée 0", { rounds: 8 }, 10);
  assert.ok(replaced.ok && replaced.replaced);
  assert.equal(shelfOf(replaced.shelves, "petitbac").saved.length, PERSONAL_MAX);
  assert.ok(!withSaved(shelves, "poker", LAST_PRESET_NAME, {}, 1).ok);
  shelves = withoutSaved(replaced.shelves, "petitbac", "SOIRÉE 1");
  assert.equal(shelfOf(shelves, "petitbac").saved.length, PERSONAL_MAX - 1);
  shelves = withLast(shelves, "poker", { stack: 2000 }, 42);
  const reread = readShelves(writeShelves(shelves));
  assert.deepEqual(shelfOf(reread, "poker").last, { name: LAST_PRESET_NAME, options: { stack: 2000 }, at: 42 });
  assert.equal(shelfOf(reread, "petitbac").saved.length, PERSONAL_MAX - 1);
  assert.deepEqual(shelfOf(reread, "chess"), { last: null, saved: [] });
  assert.deepEqual(readShelves("{broken"), {});
  assert.deepEqual(readShelves(JSON.stringify({ games: { poker: { saved: [{ name: "", options: {} }, { name: "Ok", options: "x" }] } } })), {
    poker: { last: null, saved: [] },
  });
  const huge = withSaved({}, "trivia", "Énorme", { blob: "x".repeat(5000) }, 1);
  assert.ok(!huge.ok);
});

test("Petit Bac packs match the server bank, keep custom categories on « Tout cocher » and reorder in place", () => {
  const raw = JSON.parse(readFileSync(new URL("../../../../data/games/petitbac_fr.json", import.meta.url), "utf8")) as { categories: { id: string; name: string }[] };
  const bank = raw.categories;
  for (const ids of Object.values(PETITBAC_PACK_IDS)) {
    assert.ok(ids.length >= 7, "au moins sept catégories par pack");
    for (const id of ids) {
      assert.ok(bank.some((entry) => entry.id === id), id);
    }
  }
  const view = parsePetitBac({ kind: "petitbac", phase: "lobby", bank: bank.slice(0, 3), options: {} });
  assert.deepEqual(view?.catalog, bank.slice(0, 3));
  const classic = packCategories("classic", bank, [], foldKey);
  assert.equal(classic.length, 8);
  assert.equal(packCategories("complete", bank, ["Tartes"], foldKey).length, bank.length);
  const all = packCategories("all", bank, ["Tartes", classic[0] ?? ""], foldKey);
  assert.equal(all[0], "Tartes");
  assert.equal(all.length, bank.length + 1);
  assert.deepEqual(packCategories("none", bank, classic, foldKey), []);
  assert.equal(activePack(bank, classic, foldKey), "classic");
  assert.equal(activePack(bank, packCategories("pop", bank, [], foldKey), foldKey), "pop");
  assert.equal(activePack(bank, bank.map((entry) => entry.name), foldKey), "complete");
  assert.equal(activePack(bank, [], foldKey), "none");
  assert.equal(activePack(bank, ["Tartes", ...classic], foldKey), null);
  assert.deepEqual(reorder(["a", "b", "c", "d"], 0, 2), ["b", "c", "a", "d"]);
  assert.deepEqual(reorder(["a", "b", "c"], 2, 0), ["c", "a", "b"]);
  assert.deepEqual(reorder(["a", "b"], 0, 5), ["a", "b"]);
});
