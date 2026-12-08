import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { GAME_ACTIVITIES, POKER_ACTIVITY, describeGameError, holdsLiveSeat, parseView } from "../src/lib/games/gameSync.ts";
import {
  DEFAULT_POKER_PREFS,
  ODD_CHIP_RULE,
  VIRTUAL_CHIPS,
  actLabel,
  aggressiveLabel,
  aggressivePayload,
  amountProblem,
  betSpot,
  bestCodes,
  cardName,
  cardText,
  chips,
  clampAmount,
  exportHistory,
  historyFileName,
  madeFor,
  nextLevelText,
  nudge,
  parseCard,
  parseJournal,
  parsePokerBoard,
  parsePokerOptions,
  pokerKey,
  pokerOptionsPayload,
  positionBadges,
  potName,
  presets,
  readPokerPrefs,
  seatOrder,
  seatSpot,
  sizingFor,
  wonBy,
} from "../src/lib/games/pokerView.ts";
import type { Legal, PokerHand } from "../src/lib/games/pokerView.ts";

const source = (path: string): string => readFileSync(new URL(path, import.meta.url), "utf8");

const SEATS = [
  { seat: 0, user_id: "100", bot: null, stack: 940, bet: 60, in_hand: true, folded: false, all_in: false, last: "raise", cards: ["As", "Kd"], out: null, left: false, away: false, connected: true },
  { seat: 1, user_id: null, bot: { level: "expert", label: "Robot 1 · Expert" }, stack: 980, bet: 20, in_hand: true, folded: false, all_in: false, last: null, cards: null, out: null, left: false, away: false, connected: true },
  { seat: 2, user_id: "300", bot: null, stack: 0, bet: 0, in_hand: false, folded: false, all_in: false, last: null, cards: null, out: 4, left: false, away: false, connected: true },
];

const HAND = {
  number: 7,
  button: 0,
  sb: 0,
  bb: 1,
  small_blind: 10,
  big_blind: 20,
  street: "preflop",
  board: [],
  stage: "betting",
  pots: [{ amount: 80, eligible: [0, 1] }],
  pot: 80,
  current: 60,
  full_raise: 40,
  to_act: 1,
  deadline: 1_000_030_000,
  legal: { fold: true, check: false, call: 40, bet: null, raise: { min: 100, max: 1000 }, all_in: 1000 },
  tabled: false,
  log: [
    { street: "preflop", seat: 0, act: "small_blind", amount: 10, to: 10, auto: false },
    { street: "preflop", seat: 1, act: "big_blind", amount: 20, to: 20, auto: false },
    { street: "preflop", seat: 0, act: "raise", amount: 50, to: 60, auto: false },
  ],
  result: null,
};

const STATE = {
  kind: "poker",
  phase: "playing",
  match: 1,
  you: 1,
  options: { stack: 1000, small_blind: 10, progression: "hands", every: 10, turn_s: 30, bots: ["expert"], announce: true },
  board: {
    server_now: 1_000_000_000,
    muck: true,
    seats: SEATS,
    hand: HAND,
    blinds: { level: 1, small: 10, big: 20, next: { small: 20, big: 40 }, in_hands: 3, at: null },
    lobby: { humans: 2, seats: 3, max: 8 },
    ranking: [],
    hands_played: 7,
    total: 3000,
  },
  journal: { round: 65536, from: 0, entries: [] },
};

test("poker is a native game activity whose state the client keeps", () => {
  assert.equal(POKER_ACTIVITY, "rcord:poker");
  assert.ok(GAME_ACTIVITIES.includes("rcord:poker"));
  const view = parseView(STATE);
  assert.ok(view !== null);
  assert.equal(view.kind, "poker");
  assert.equal(view.you, 1);
  assert.equal(describeGameError("invalid_bet"), "Montant refusé : choisissez une mise entre le minimum et votre tapis.");
  assert.match(describeGameError("table_full"), /8 places au plus/);
});

test("a busted poker seat no longer holds a live seat, a seated survivor does", () => {
  const view = parseView(STATE);
  assert.ok(view !== null);
  assert.equal(holdsLiveSeat(view), true);
  assert.equal(holdsLiveSeat({ ...view, you: 2 }), false);
  assert.equal(holdsLiveSeat({ ...view, phase: "match_over" }), false);
});

test("the board parser keeps hidden cards hidden and reads the hand, the blinds and the legal moves", () => {
  const board = parsePokerBoard(STATE.board);
  assert.ok(board !== null);
  assert.equal(board.seats.length, 3);
  assert.deepEqual(
    board.seats[0]?.cards?.map((card) => card.code),
    ["As", "Kd"],
  );
  assert.equal(board.seats[1]?.cards, null);
  assert.equal(board.seats[1]?.bot?.label, "Robot 1 · Expert");
  assert.equal(board.seats[2]?.out, 4);
  assert.equal(board.hand?.toAct, 1);
  assert.deepEqual(board.hand?.legal, { fold: true, check: false, call: 40, bet: null, raise: { min: 100, max: 1000 }, allIn: 1000 });
  assert.equal(board.blinds.inHands, 3);
  assert.equal(board.serverNow, 1_000_000_000);
  assert.equal(parsePokerBoard({ seats: "nope" }), null);
  assert.equal(parsePokerBoard(null), null);
});

test("cards read in French and refuse anything that is not a card", () => {
  const ace = parseCard("As");
  assert.ok(ace !== null);
  assert.equal(cardName(ace), "As de pique");
  const ten = parseCard("Th");
  assert.ok(ten !== null);
  assert.equal(cardName(ten), "Dix de cœur");
  assert.equal(cardText(ten), "10♥");
  const queen = parseCard("Qc");
  assert.ok(queen !== null);
  assert.equal(cardText(queen), "D♣");
  assert.equal(parseCard("1s"), null);
  assert.equal(parseCard("Ax"), null);
  assert.equal(parseCard(42), null);
});

test("pot-sized presets follow the pot after the call and stay within the legal range", () => {
  const hand = parsePokerBoard(STATE.board)?.hand as PokerHand;
  const legal = hand.legal as Legal;
  const sizing = sizingFor(hand, legal);
  assert.ok(sizing !== null);
  assert.equal(sizing.kind, "raise");
  const byKey = Object.fromEntries(presets(sizing).map((preset) => [preset.key, preset.to]));
  assert.equal(byKey.min, 100);
  assert.equal(byKey.half, 60 + Math.floor((80 + 40) / 2));
  assert.equal(byKey.pot, 60 + 80 + 40);
  assert.equal(byKey.max, 1000);
  const bet = sizingFor({ ...hand, current: 0, pot: 200 }, { ...legal, call: null, check: true, raise: null, bet: { min: 20, max: 150 } });
  assert.ok(bet !== null);
  const bets = Object.fromEntries(presets(bet).map((preset) => [preset.key, preset.to]));
  assert.equal(bets.half, 100);
  assert.equal(bets.pot, 150);
});

test("amounts are clamped, nudged by a big blind and turned into the right action", () => {
  const sizing = { kind: "raise" as const, min: 100, max: 1000, toCall: 40, pot: 80, current: 60 };
  const legal: Legal = { fold: true, check: false, call: 40, bet: null, raise: { min: 100, max: 1000 }, allIn: 1000 };
  assert.equal(clampAmount(50, sizing), 100);
  assert.equal(clampAmount(5000, sizing), 1000);
  assert.equal(clampAmount(Number.NaN, sizing), 100);
  assert.equal(nudge(100, -1, 20, sizing), 100);
  assert.equal(nudge(100, 1, 20, sizing), 120);
  assert.deepEqual(aggressivePayload(sizing, 240, legal), { type: "act", kind: "raise", to: 240 });
  assert.deepEqual(aggressivePayload(sizing, 1000, legal), { type: "act", kind: "all_in" });
  assert.equal(aggressiveLabel(sizing, 240), "Relancer à 240");
  assert.equal(aggressiveLabel(sizing, 1000), "Tapis 1 000");
  assert.equal(aggressiveLabel({ ...sizing, kind: "bet" }, 300), "Miser 300");
});

test("the exact amount field explains every refusal in French", () => {
  const range = { min: 100, max: 1000 };
  assert.equal(amountProblem("", range), "Saisissez un montant.");
  assert.equal(amountProblem("12,5", range), "Montant entier uniquement, sans décimales.");
  assert.equal(amountProblem("99", range), "Montant entre 100 et 1 000.");
  assert.equal(amountProblem("1 000", range), null);
  assert.equal(amountProblem("250", range), null);
});

test("keyboard shortcuts map F, C, R, A, the arrows and Enter", () => {
  assert.equal(pokerKey("f"), "fold");
  assert.equal(pokerKey("C"), "passive");
  assert.equal(pokerKey("r"), "aggressive");
  assert.equal(pokerKey("A"), "all_in");
  assert.equal(pokerKey("ArrowUp"), "up");
  assert.equal(pokerKey("ArrowRight"), "up");
  assert.equal(pokerKey("ArrowLeft"), "down");
  assert.equal(pokerKey("Enter"), "confirm");
  assert.equal(pokerKey("x"), null);
});

test("seats are laid out around the felt with you at the bottom", () => {
  assert.deepEqual(seatOrder(4, 2), [2, 3, 0, 1]);
  assert.deepEqual(seatOrder(3, null), [0, 1, 2]);
  assert.deepEqual(seatSpot(0, 6), { x: 50, y: 100 });
  assert.deepEqual(seatSpot(3, 6), { x: 50, y: 0 });
  const bet = betSpot(0, 6, false);
  assert.ok(bet.y > 50 && bet.y < 100);
});

test("heads-up puts the button on the small blind and badges say so", () => {
  const hand = parsePokerBoard(STATE.board)?.hand ?? null;
  const button = positionBadges(hand, 0, true);
  assert.deepEqual(
    button.map((badge) => badge.short),
    ["D"],
  );
  assert.equal(button[0]?.title, "Bouton et petite blinde");
  assert.deepEqual(
    positionBadges(hand, 1, true).map((badge) => badge.short),
    ["GB"],
  );
  assert.deepEqual(
    positionBadges({ ...(hand as PokerHand), button: 2, sb: 0 }, 0, false).map((badge) => badge.short),
    ["PB"],
  );
});

test("the showdown result gives each winner its best five, its label and its share", () => {
  const result = {
    uncontested: false,
    pots: [
      {
        amount: 301,
        eligible: [0, 1],
        winners: [
          { seat: 0, amount: 151, hand: { label: "Quinte au 9", category: "straight", best: ["9c", "8d", "7h", "6s", "5c"] } },
          { seat: 1, amount: 150, hand: { label: "Quinte au 9", category: "straight", best: ["9c", "8d", "7h", "6s", "5c"] } },
        ],
      },
    ],
    shown: [
      { seat: 0, hand: { label: "Quinte au 9", category: "straight", best: ["9c", "8d", "7h", "6s", "5c"] } },
      { seat: 1, hand: { label: "Quinte au 9", category: "straight", best: ["9c", "8d", "7h", "6s", "5c"] } },
    ],
    mucked: [],
  };
  const board = parsePokerBoard({ ...STATE.board, hand: { ...HAND, stage: "payout", result } });
  const parsed = board?.hand?.result ?? null;
  assert.ok(parsed !== null);
  assert.equal(wonBy(parsed, 0), 151);
  assert.equal(wonBy(parsed, 1), 150);
  assert.equal(madeFor(parsed, 1)?.label, "Quinte au 9");
  assert.deepEqual([...bestCodes(madeFor(parsed, 0))].sort(), ["5c", "6s", "7h", "8d", "9c"]);
  assert.equal(potName(0, 1), "Pot");
  assert.equal(potName(0, 3), "Pot principal");
  assert.equal(potName(2, 3), "Pot annexe 2");
});

test("the text export only writes cards the viewer was allowed to see", () => {
  const journal = parseJournal([
    {
      number: 3,
      small_blind: 10,
      big_blind: 20,
      button: 0,
      board: ["2s", "7d", "9c", "Jh", "3c"],
      players: [
        { seat: 0, start: 1000, end: 1040, won: 60, cards: ["As", "Kd"], label: "Hauteur As" },
        { seat: 1, start: 1000, end: 960, won: 0, cards: null, label: null },
      ],
      actions: [
        { street: "preflop", seat: 0, act: "small_blind", amount: 10, to: 10, auto: false },
        { street: "preflop", seat: 1, act: "big_blind", amount: 20, to: 20, auto: false },
        { street: "river", seat: 1, act: "fold", amount: 0, to: 0, auto: true },
      ],
      pots: [{ amount: 80, winners: [{ seat: 0, amount: 80 }] }],
      uncontested: true,
    },
  ]);
  const names = (seat: number): string => (seat === 0 ? "Alice" : "Robot 1 · Expert");
  const text = exportHistory(journal, names, new Date(2026, 11, 7, 21, 5));
  assert.match(text, /Jetons virtuels uniquement, sans valeur monétaire\./);
  assert.ok(text.includes(ODD_CHIP_RULE));
  assert.match(text, /Main n° 3 · blindes 10\/20 · bouton : Alice/);
  assert.match(text, /Alice : 1 000 → 1 040 \(\+40\) · A♠ R♦ · Hauteur As/);
  assert.match(text, /Robot 1 · Expert : 1 000 → 960 \(−40\)$/m);
  assert.match(text, /River : Robot 1 · Expert se couche \(auto\)/);
  assert.match(text, /Pot 80 : Alice 80 \(sans abattage\)/);
  assert.equal(historyFileName(new Date(2026, 11, 7, 21, 5)), "poker-rcord-2026-12-07-2105.txt");
});

test("options keep the server ranges and a progression always carries a valid pace", () => {
  const options = parsePokerOptions({ stack: 777, small_blind: 25, progression: "minutes", every: 3, turn_s: 45, bots: ["expert", "nope", "beginner"] });
  assert.equal(options.stack, 1000);
  assert.equal(options.small_blind, 25);
  assert.equal(options.every, 10);
  assert.deepEqual(options.bots, ["expert", "beginner"]);
  assert.equal(pokerOptionsPayload(options, { progression: "hands" }).every, 20);
  assert.equal(pokerOptionsPayload(options, { progression: "off" }).every, 0);
  assert.deepEqual(pokerOptionsPayload(options, { bots: ["confirmed"] }).bots, ["confirmed"]);
});

test("labels for actions, chips and the next blind level read naturally", () => {
  assert.equal(actLabel({ act: "raise", amount: 50, to: 60 }), "relance à 60");
  assert.equal(actLabel({ act: "check", amount: 0, to: 0 }), "parole");
  assert.equal(actLabel({ act: "returned", amount: 40, to: 0 }), "récupère 40 non suivis");
  assert.equal(chips(12_500), "12 500");
  const blinds = { level: 2, small: 20, big: 40, next: { small: 30, big: 60 }, inHands: 1, at: null };
  assert.equal(nextLevelText(blinds, null), "Prochain niveau 30/60 à la main suivante");
  assert.equal(nextLevelText({ ...blinds, inHands: null }, 125_000), "Prochain niveau 30/60 dans 3 min");
  assert.equal(nextLevelText({ ...blinds, next: null }, null), null);
});

test("display preferences default to the memo and the export on, four colours off", () => {
  assert.deepEqual(readPokerPrefs(null), DEFAULT_POKER_PREFS);
  assert.deepEqual(readPokerPrefs("{broken"), DEFAULT_POKER_PREFS);
  assert.deepEqual(readPokerPrefs('{"fourColor":true,"memo":false}'), { fourColor: true, memo: false, exportHistory: true });
});

test("the poker room is lazy, shows the virtual chips mention and respects reduced motion", () => {
  const shell = source("../src/components/ActivityStageShell.svelte");
  assert.match(shell, /const loadPoker = \(\) => import\("\.\/activities\/PokerRoom\.svelte"\)/);
  assert.match(shell, /\{#await loadPoker\(\) then loaded\}[\s\S]*?\{:catch\}/);
  const room = source("../src/components/activities/PokerRoom.svelte");
  assert.match(room, /data-testid="poker-virtual">\{VIRTUAL_CHIPS\}/);
  assert.match(room, /aria-live="polite"/);
  assert.equal(VIRTUAL_CHIPS, "Jetons virtuels uniquement, sans valeur monétaire.");
  for (const file of ["PokerCard", "PokerTable"]) {
    assert.match(source(`../src/components/activities/${file}.svelte`), /prefers-reduced-motion: reduce/);
  }
  const card = source("../src/components/activities/GameResultCard.svelte");
  assert.match(card, /raw\.kind === "poker"/);
  assert.match(card, /entry\.bot !== null \? entry\.bot\.label/);
  const launcher = source("../src/components/ActivityLauncherModal.svelte");
  assert.match(launcher, /gameIconOf\(entry\.activity_id\)/);
  assert.match(source("../src/lib/gameIcons.ts"), /"rcord:poker": "poker"/);
});
