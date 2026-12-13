import type { Id } from "../api";

export type Suit = "s" | "h" | "d" | "c";
export type PlayingCard = { code: string; rank: string; suit: Suit };
export type BotLevel = "beginner" | "intermediate" | "confirmed" | "expert";
export type Progression = "off" | "minutes" | "hands";
export type Street = "preflop" | "flop" | "turn" | "river";
export type Stage = "betting" | "runout" | "payout";
export type PokerAct = "small_blind" | "big_blind" | "fold" | "check" | "call" | "bet" | "raise" | "all_in" | "returned";
export type Category =
  | "high_card"
  | "pair"
  | "two_pair"
  | "trips"
  | "straight"
  | "flush"
  | "full_house"
  | "quads"
  | "straight_flush"
  | "royal_flush";

export type PokerOptions = {
  stack: number;
  small_blind: number;
  progression: Progression;
  every: number;
  turn_s: number;
  bots: BotLevel[];
  announce: boolean;
};

export type BotIdentity = { level: BotLevel; label: string };

export type PokerSeat = {
  seat: number;
  userId: Id | null;
  bot: BotIdentity | null;
  stack: number;
  bet: number;
  inHand: boolean;
  folded: boolean;
  allIn: boolean;
  last: PokerAct | null;
  cards: PlayingCard[] | null;
  out: number | null;
  left: boolean;
  away: boolean;
  connected: boolean;
};

export type Range = { min: number; max: number };

export type Legal = {
  fold: boolean;
  check: boolean;
  call: number | null;
  bet: Range | null;
  raise: Range | null;
  allIn: number | null;
};

export type Logged = { street: Street; seat: number; act: PokerAct; amount: number; to: number; auto: boolean };

export type MadeHand = { label: string; category: Category; best: PlayingCard[] };

export type PotView = { amount: number; eligible: number[] };

export type Award = { amount: number; eligible: number[]; winners: { seat: number; amount: number; hand: MadeHand | null }[] };

export type HandResult = {
  uncontested: boolean;
  pots: Award[];
  shown: { seat: number; hand: MadeHand | null }[];
  mucked: number[];
};

export type PokerHand = {
  number: number;
  button: number;
  sb: number | null;
  bb: number;
  smallBlind: number;
  bigBlind: number;
  street: Street;
  board: PlayingCard[];
  stage: Stage;
  pots: PotView[];
  pot: number;
  current: number;
  fullRaise: number;
  toAct: number | null;
  deadline: number | null;
  legal: Legal | null;
  tabled: boolean;
  log: Logged[];
  result: HandResult | null;
};

export type Blinds = {
  level: number;
  small: number;
  big: number;
  next: { small: number; big: number } | null;
  inHands: number | null;
  at: number | null;
};

export type Ranked = { seat: number; userId: Id | null; bot: BotIdentity | null; rank: number; stack: number; left: boolean };

export type PokerBoard = {
  serverNow: number;
  muck: boolean | null;
  seats: PokerSeat[];
  hand: PokerHand | null;
  blinds: Blinds;
  lobby: { humans: number; seats: number; max: number };
  ranking: Ranked[];
  handsPlayed: number;
  total: number;
};

export type JournalPlayer = { seat: number; start: number; end: number; won: number; cards: PlayingCard[] | null; label: string | null };

export type JournalEntry = {
  number: number;
  smallBlind: number;
  bigBlind: number;
  button: number;
  board: PlayingCard[];
  players: JournalPlayer[];
  actions: Logged[];
  pots: { amount: number; winners: { seat: number; amount: number }[] }[];
  uncontested: boolean;
};

export const POKER_STACKS: readonly number[] = [500, 1_000, 2_000, 5_000];
export const POKER_SMALL_BLINDS: readonly number[] = [5, 10, 25];
export const POKER_TURNS: readonly number[] = [15, 30, 45];
export const POKER_EVERY_MINUTES: readonly number[] = [5, 10, 15];
export const POKER_EVERY_HANDS: readonly number[] = [10, 20, 30];
export const POKER_SEATS_MAX = 8;
export const POKER_BOTS_MAX = 7;
export const VIRTUAL_CHIPS = "Jetons virtuels uniquement, sans valeur monétaire.";
export const ODD_CHIP_RULE =
  "Pots partagés : chaque pot est divisé à parts égales entre les gagnants ; le jeton indivisible va au premier gagnant à gauche du bouton.";

export const BOT_LEVELS: ReadonlyArray<{ value: BotLevel; label: string; hint: string }> = [
  { value: "beginner", label: "Débutant", hint: "Joue beaucoup de mains, suit trop souvent et bluffe rarement." },
  { value: "intermediate", label: "Intermédiaire", hint: "Sélectionne ses mains de départ et mise ses bonnes mains." },
  { value: "confirmed", label: "Confirmé", hint: "Tient compte de la position, des cotes du pot et de la texture du tableau." },
  { value: "expert", label: "Expert", hint: "Calcule son équité, varie ses mises et sait bluffer au bon moment." },
];

export const DEFAULT_POKER_OPTIONS: PokerOptions = {
  stack: 1_000,
  small_blind: 10,
  progression: "off",
  every: 0,
  turn_s: 30,
  bots: [],
  announce: true,
};

const SUITS: readonly Suit[] = ["s", "h", "d", "c"];
const RANKS = "23456789TJQKA";
const RANK_NAMES: Record<string, string> = {
  "2": "Deux",
  "3": "Trois",
  "4": "Quatre",
  "5": "Cinq",
  "6": "Six",
  "7": "Sept",
  "8": "Huit",
  "9": "Neuf",
  T: "Dix",
  J: "Valet",
  Q: "Dame",
  K: "Roi",
  A: "As",
};
const RANK_INDEX: Record<string, string> = { T: "10", J: "V", Q: "D", K: "R", A: "A" };
const SUIT_NAMES: Record<Suit, string> = { s: "pique", h: "cœur", d: "carreau", c: "trèfle" };
const SUIT_SYMBOLS: Record<Suit, string> = { s: "♠", h: "♥", d: "♦", c: "♣" };
const STREETS: readonly Street[] = ["preflop", "flop", "turn", "river"];
const STREET_NAMES: Record<Street, string> = { preflop: "Préflop", flop: "Flop", turn: "Turn", river: "River" };
const STAGES: readonly Stage[] = ["betting", "runout", "payout"];
const ACTS: readonly PokerAct[] = ["small_blind", "big_blind", "fold", "check", "call", "bet", "raise", "all_in", "returned"];
const LEVEL_KEYS: readonly BotLevel[] = ["beginner", "intermediate", "confirmed", "expert"];
const CATEGORIES: readonly Category[] = [
  "high_card",
  "pair",
  "two_pair",
  "trips",
  "straight",
  "flush",
  "full_house",
  "quads",
  "straight_flush",
  "royal_flush",
];

export const HAND_RANKINGS: ReadonlyArray<{ category: Category; name: string; example: string; detail: string }> = [
  { category: "royal_flush", name: "Quinte flush royale", example: "As Ks Qs Js Ts", detail: "De l'As au 10, même couleur." },
  { category: "straight_flush", name: "Quinte flush", example: "9h 8h 7h 6h 5h", detail: "Cinq cartes qui se suivent, même couleur." },
  { category: "quads", name: "Carré", example: "Qc Qd Qh Qs 7d", detail: "Quatre cartes de même valeur." },
  { category: "full_house", name: "Full", example: "Kd Kh Ks 9c 9d", detail: "Un brelan et une paire." },
  { category: "flush", name: "Couleur", example: "Ad Jd 8d 6d 2d", detail: "Cinq cartes de même couleur." },
  { category: "straight", name: "Quinte", example: "Tc 9d 8h 7s 6c", detail: "Cinq cartes qui se suivent ; As-2-3-4-5 compte." },
  { category: "trips", name: "Brelan", example: "7s 7h 7d Kc 2s", detail: "Trois cartes de même valeur." },
  { category: "two_pair", name: "Double paire", example: "Jc Jh 4s 4d Ac", detail: "Deux paires différentes." },
  { category: "pair", name: "Paire", example: "Ah As 9c 6d 3h", detail: "Deux cartes de même valeur." },
  { category: "high_card", name: "Hauteur", example: "Ac Qd 9h 6s 3c", detail: "Aucune combinaison : la plus haute carte parle." },
];

function asObject(value: unknown): Record<string, unknown> | null {
  return typeof value === "object" && value !== null && !Array.isArray(value) ? (value as Record<string, unknown>) : null;
}

function asNumber(value: unknown, fallback: number): number {
  return typeof value === "number" && Number.isFinite(value) ? value : fallback;
}

function asCount(value: unknown): number | null {
  return typeof value === "number" && Number.isFinite(value) ? value : null;
}

function asList(value: unknown): unknown[] {
  return Array.isArray(value) ? value : [];
}

function oneOf<T extends string>(value: unknown, allowed: readonly T[], fallback: T): T {
  return allowed.find((entry) => entry === value) ?? fallback;
}

export function parseCard(value: unknown): PlayingCard | null {
  if (typeof value !== "string" || value.length !== 2) {
    return null;
  }
  const rank = value.charAt(0);
  const suit = SUITS.find((entry) => entry === value.charAt(1));
  return RANKS.includes(rank) && suit !== undefined ? { code: value, rank, suit } : null;
}

export function parseCards(value: unknown): PlayingCard[] {
  return asList(value)
    .map(parseCard)
    .filter((card): card is PlayingCard => card !== null);
}

function parseHidden(value: unknown): PlayingCard[] | null {
  return Array.isArray(value) ? parseCards(value) : null;
}

export function cardsFrom(codes: string): PlayingCard[] {
  return parseCards(codes.split(" "));
}

export function rankIndex(rank: string): string {
  return RANK_INDEX[rank] ?? rank;
}

export function suitSymbol(suit: Suit): string {
  return SUIT_SYMBOLS[suit];
}

export function cardName(card: PlayingCard): string {
  return `${RANK_NAMES[card.rank] ?? card.rank} de ${SUIT_NAMES[card.suit]}`;
}

export function cardText(card: PlayingCard): string {
  return `${rankIndex(card.rank)}${SUIT_SYMBOLS[card.suit]}`;
}

export function cardsName(cards: readonly PlayingCard[]): string {
  return cards.map(cardName).join(", ");
}

export function streetName(street: Street): string {
  return STREET_NAMES[street];
}

export function levelName(level: BotLevel): string {
  return BOT_LEVELS.find((entry) => entry.value === level)?.label ?? "Robot";
}

export function chips(amount: number): string {
  return Math.max(0, Math.round(amount))
    .toString()
    .replace(/\B(?=(\d{3})+(?!\d))/g, " ");
}

export function blindsLabel(small: number, big: number): string {
  return `${chips(small)}/${chips(big)}`;
}

function parseBot(value: unknown): BotIdentity | null {
  const raw = asObject(value);
  return raw !== null && typeof raw.label === "string" ? { level: oneOf(raw.level, LEVEL_KEYS, "beginner"), label: raw.label } : null;
}

function parseRange(value: unknown): Range | null {
  const raw = asObject(value);
  return raw !== null && typeof raw.min === "number" && typeof raw.max === "number" ? { min: raw.min, max: raw.max } : null;
}

export function parseLegal(value: unknown): Legal | null {
  const raw = asObject(value);
  if (raw === null) {
    return null;
  }
  return {
    fold: raw.fold === true,
    check: raw.check === true,
    call: asCount(raw.call),
    bet: parseRange(raw.bet),
    raise: parseRange(raw.raise),
    allIn: asCount(raw.all_in),
  };
}

function parseLogged(value: unknown): Logged | null {
  const raw = asObject(value);
  if (raw === null || typeof raw.seat !== "number") {
    return null;
  }
  return {
    street: oneOf(raw.street, STREETS, "preflop"),
    seat: raw.seat,
    act: oneOf(raw.act, ACTS, "check"),
    amount: asNumber(raw.amount, 0),
    to: asNumber(raw.to, 0),
    auto: raw.auto === true,
  };
}

function parseLog(value: unknown): Logged[] {
  return asList(value)
    .map(parseLogged)
    .filter((entry): entry is Logged => entry !== null);
}

function parseMade(value: unknown): MadeHand | null {
  const raw = asObject(value);
  return raw !== null && typeof raw.label === "string"
    ? { label: raw.label, category: oneOf(raw.category, CATEGORIES, "high_card"), best: parseCards(raw.best) }
    : null;
}

function parseSeats(value: unknown): number[] {
  return asList(value).filter((entry): entry is number => typeof entry === "number");
}

function parseResult(value: unknown): HandResult | null {
  const raw = asObject(value);
  if (raw === null) {
    return null;
  }
  return {
    uncontested: raw.uncontested === true,
    pots: asList(raw.pots)
      .map(asObject)
      .filter((pot): pot is Record<string, unknown> => pot !== null)
      .map((pot) => ({
        amount: asNumber(pot.amount, 0),
        eligible: parseSeats(pot.eligible),
        winners: asList(pot.winners)
          .map(asObject)
          .filter((winner): winner is Record<string, unknown> => winner !== null && typeof winner.seat === "number")
          .map((winner) => ({ seat: Number(winner.seat), amount: asNumber(winner.amount, 0), hand: parseMade(winner.hand) })),
      })),
    shown: asList(raw.shown)
      .map(asObject)
      .filter((entry): entry is Record<string, unknown> => entry !== null && typeof entry.seat === "number")
      .map((entry) => ({ seat: Number(entry.seat), hand: parseMade(entry.hand) })),
    mucked: parseSeats(raw.mucked),
  };
}

function parseSeat(value: unknown, index: number): PokerSeat | null {
  const raw = asObject(value);
  if (raw === null) {
    return null;
  }
  return {
    seat: asNumber(raw.seat, index),
    userId: typeof raw.user_id === "string" ? raw.user_id : null,
    bot: parseBot(raw.bot),
    stack: asNumber(raw.stack, 0),
    bet: asNumber(raw.bet, 0),
    inHand: raw.in_hand === true,
    folded: raw.folded === true,
    allIn: raw.all_in === true,
    last: ACTS.find((entry) => entry === raw.last) ?? null,
    cards: parseHidden(raw.cards),
    out: asCount(raw.out),
    left: raw.left === true,
    away: raw.away === true,
    connected: raw.connected !== false,
  };
}

function parseHand(value: unknown): PokerHand | null {
  const raw = asObject(value);
  if (raw === null || typeof raw.number !== "number") {
    return null;
  }
  return {
    number: raw.number,
    button: asNumber(raw.button, 0),
    sb: asCount(raw.sb),
    bb: asNumber(raw.bb, 0),
    smallBlind: asNumber(raw.small_blind, 0),
    bigBlind: asNumber(raw.big_blind, 0),
    street: oneOf(raw.street, STREETS, "preflop"),
    board: parseCards(raw.board),
    stage: oneOf(raw.stage, STAGES, "betting"),
    pots: asList(raw.pots)
      .map(asObject)
      .filter((pot): pot is Record<string, unknown> => pot !== null)
      .map((pot) => ({ amount: asNumber(pot.amount, 0), eligible: parseSeats(pot.eligible) })),
    pot: asNumber(raw.pot, 0),
    current: asNumber(raw.current, 0),
    fullRaise: asNumber(raw.full_raise, 0),
    toAct: asCount(raw.to_act),
    deadline: asCount(raw.deadline),
    legal: parseLegal(raw.legal),
    tabled: raw.tabled === true,
    log: parseLog(raw.log),
    result: parseResult(raw.result),
  };
}

function parseRanked(value: unknown): Ranked | null {
  const raw = asObject(value);
  if (raw === null || typeof raw.seat !== "number") {
    return null;
  }
  return {
    seat: raw.seat,
    userId: typeof raw.user_id === "string" ? raw.user_id : null,
    bot: parseBot(raw.bot),
    rank: asNumber(raw.rank, 1),
    stack: asNumber(raw.stack, 0),
    left: raw.left === true,
  };
}

export function parseRanking(value: unknown): Ranked[] {
  return asList(value)
    .map(parseRanked)
    .filter((entry): entry is Ranked => entry !== null)
    .sort((left, right) => left.rank - right.rank);
}

export function parsePokerBoard(value: unknown): PokerBoard | null {
  const raw = asObject(value);
  if (raw === null || !Array.isArray(raw.seats)) {
    return null;
  }
  const blinds = asObject(raw.blinds) ?? {};
  const next = asObject(blinds.next);
  const lobby = asObject(raw.lobby) ?? {};
  return {
    serverNow: asNumber(raw.server_now, 0),
    muck: typeof raw.muck === "boolean" ? raw.muck : null,
    seats: raw.seats.map(parseSeat).filter((seat): seat is PokerSeat => seat !== null),
    hand: parseHand(raw.hand),
    blinds: {
      level: asNumber(blinds.level, 1),
      small: asNumber(blinds.small, 0),
      big: asNumber(blinds.big, 0),
      next: next !== null ? { small: asNumber(next.small, 0), big: asNumber(next.big, 0) } : null,
      inHands: asCount(blinds.in_hands),
      at: asCount(blinds.at),
    },
    lobby: {
      humans: asNumber(lobby.humans, 0),
      seats: asNumber(lobby.seats, 0),
      max: asNumber(lobby.max, POKER_SEATS_MAX),
    },
    ranking: parseRanking(raw.ranking),
    handsPlayed: asNumber(raw.hands_played, 0),
    total: asNumber(raw.total, 0),
  };
}

export function parsePokerOptions(value: unknown): PokerOptions {
  const raw = asObject(value) ?? {};
  const pick = (entry: unknown, allowed: readonly number[], fallback: number): number =>
    typeof entry === "number" && allowed.includes(entry) ? entry : fallback;
  const progression = oneOf(raw.progression, ["off", "minutes", "hands"] as const, "off");
  const every =
    progression === "minutes" ? pick(raw.every, POKER_EVERY_MINUTES, 10) : progression === "hands" ? pick(raw.every, POKER_EVERY_HANDS, 20) : 0;
  return {
    stack: pick(raw.stack, POKER_STACKS, DEFAULT_POKER_OPTIONS.stack),
    small_blind: pick(raw.small_blind, POKER_SMALL_BLINDS, DEFAULT_POKER_OPTIONS.small_blind),
    progression,
    every,
    turn_s: pick(raw.turn_s, POKER_TURNS, DEFAULT_POKER_OPTIONS.turn_s),
    bots: asList(raw.bots)
      .filter((level): level is BotLevel => LEVEL_KEYS.includes(level as BotLevel))
      .slice(0, POKER_BOTS_MAX),
    announce: raw.announce !== false,
  };
}

export function pokerOptionsPayload(options: PokerOptions, patch: Partial<PokerOptions>): PokerOptions {
  const next = { ...options, ...patch, bots: [...(patch.bots ?? options.bots)] };
  if (patch.progression !== undefined && patch.every === undefined) {
    next.every = next.progression === "minutes" ? 10 : next.progression === "hands" ? 20 : 0;
  }
  if (next.progression === "off") {
    next.every = 0;
  }
  return next;
}

export function parseJournal(entries: readonly Record<string, unknown>[]): JournalEntry[] {
  return entries
    .filter((raw) => typeof raw.number === "number")
    .map((raw) => ({
      number: Number(raw.number),
      smallBlind: asNumber(raw.small_blind, 0),
      bigBlind: asNumber(raw.big_blind, 0),
      button: asNumber(raw.button, 0),
      board: parseCards(raw.board),
      players: asList(raw.players)
        .map(asObject)
        .filter((row): row is Record<string, unknown> => row !== null && typeof row.seat === "number")
        .map((row) => ({
          seat: Number(row.seat),
          start: asNumber(row.start, 0),
          end: asNumber(row.end, 0),
          won: asNumber(row.won, 0),
          cards: parseHidden(row.cards),
          label: typeof row.label === "string" ? row.label : null,
        })),
      actions: parseLog(raw.actions),
      pots: asList(raw.pots)
        .map(asObject)
        .filter((pot): pot is Record<string, unknown> => pot !== null)
        .map((pot) => ({
          amount: asNumber(pot.amount, 0),
          winners: asList(pot.winners)
            .map(asObject)
            .filter((winner): winner is Record<string, unknown> => winner !== null && typeof winner.seat === "number")
            .map((winner) => ({ seat: Number(winner.seat), amount: asNumber(winner.amount, 0) })),
        })),
      uncontested: raw.uncontested === true,
    }));
}

export function seatOrder(count: number, you: number | null): number[] {
  const start = you !== null && you >= 0 && you < count ? you : 0;
  return Array.from({ length: count }, (_, step) => (start + step) % count);
}

function spot(slot: number, count: number, rx: number, ry: number): { x: number; y: number } {
  const angle = Math.PI / 2 + (slot * 2 * Math.PI) / Math.max(1, count);
  return { x: Math.round((50 + rx * Math.cos(angle)) * 10) / 10, y: Math.round((50 + ry * Math.sin(angle)) * 10) / 10 };
}

export function seatSpot(slot: number, count: number): { x: number; y: number } {
  return spot(slot, count, 50, 50);
}

export function betSpot(slot: number, count: number, portrait: boolean): { x: number; y: number } {
  return portrait ? spot(slot, count, 37, 31) : spot(slot, count, 31, 30);
}

export type Badge = { key: "button" | "sb" | "bb"; short: string; title: string };

export function positionBadges(hand: PokerHand | null, seat: number, headsUp: boolean): Badge[] {
  if (hand === null) {
    return [];
  }
  const badges: Badge[] = [];
  if (hand.button === seat) {
    badges.push({ key: "button", short: "D", title: headsUp ? "Bouton et petite blinde" : "Bouton (donneur)" });
  }
  if (hand.sb === seat && !(headsUp && hand.button === seat)) {
    badges.push({ key: "sb", short: "PB", title: "Petite blinde" });
  }
  if (hand.bb === seat) {
    badges.push({ key: "bb", short: "GB", title: "Grosse blinde" });
  }
  return badges;
}

export function actLabel(entry: Pick<Logged, "act" | "amount" | "to">): string {
  switch (entry.act) {
    case "small_blind":
      return `petite blinde ${chips(entry.amount)}`;
    case "big_blind":
      return `grosse blinde ${chips(entry.amount)}`;
    case "fold":
      return "se couche";
    case "check":
      return "parole";
    case "call":
      return `suit ${chips(entry.amount)}`;
    case "bet":
      return `mise ${chips(entry.to)}`;
    case "raise":
      return `relance à ${chips(entry.to)}`;
    case "all_in":
      return `tapis à ${chips(entry.to)}`;
    case "returned":
      return `récupère ${chips(entry.amount)} non suivis`;
  }
}

export function lastActBadge(act: PokerAct | null): string | null {
  switch (act) {
    case "fold":
      return "Couché";
    case "check":
      return "Parole";
    case "call":
      return "Suit";
    case "bet":
      return "Mise";
    case "raise":
      return "Relance";
    case "all_in":
      return "Tapis";
    default:
      return null;
  }
}

export type Sizing = { kind: "bet" | "raise"; min: number; max: number; toCall: number; pot: number; current: number };

export function sizingFor(hand: PokerHand, legal: Legal): Sizing | null {
  const range = legal.bet ?? legal.raise;
  if (range === null) {
    return null;
  }
  return {
    kind: legal.bet !== null ? "bet" : "raise",
    min: range.min,
    max: range.max,
    toCall: legal.call ?? 0,
    pot: hand.pot,
    current: hand.current,
  };
}

export function clampAmount(value: number, sizing: Pick<Sizing, "min" | "max">): number {
  if (!Number.isFinite(value)) {
    return sizing.min;
  }
  return Math.min(sizing.max, Math.max(sizing.min, Math.round(value)));
}

export type Preset = { key: "min" | "half" | "pot" | "max"; label: string; to: number };

export function presets(sizing: Sizing): Preset[] {
  const afterCall = sizing.pot + sizing.toCall;
  const base = sizing.kind === "bet" ? 0 : sizing.current;
  return [
    { key: "min", label: "Min", to: sizing.min },
    { key: "half", label: "1/2 Pot", to: clampAmount(base + Math.floor(afterCall / 2), sizing) },
    { key: "pot", label: "Pot", to: clampAmount(base + afterCall, sizing) },
    { key: "max", label: "Tapis", to: sizing.max },
  ];
}

export function nudge(amount: number, direction: 1 | -1, step: number, sizing: Pick<Sizing, "min" | "max">): number {
  return clampAmount(amount + direction * Math.max(1, step), sizing);
}

export type ActPayload = { type: "act"; kind: "fold" | "check" | "call" | "bet" | "raise" | "all_in"; to?: number };

export function aggressivePayload(sizing: Sizing, amount: number, legal: Legal): ActPayload {
  const to = clampAmount(amount, sizing);
  if (to >= sizing.max && legal.allIn !== null) {
    return { type: "act", kind: "all_in" };
  }
  return { type: "act", kind: sizing.kind, to };
}

export function aggressiveLabel(sizing: Sizing, amount: number): string {
  const to = clampAmount(amount, sizing);
  if (to >= sizing.max) {
    return `Tapis ${chips(to)}`;
  }
  return sizing.kind === "bet" ? `Miser ${chips(to)}` : `Relancer à ${chips(to)}`;
}

export function amountProblem(raw: string, sizing: Pick<Sizing, "min" | "max">): string | null {
  const text = raw.trim().replace(/[\s ]/g, "");
  if (text === "") {
    return "Saisissez un montant.";
  }
  if (!/^\d+$/.test(text)) {
    return "Montant entier uniquement, sans décimales.";
  }
  const value = Number(text);
  if (value < sizing.min || value > sizing.max) {
    return `Montant entre ${chips(sizing.min)} et ${chips(sizing.max)}.`;
  }
  return null;
}

export type KeyIntent = "fold" | "passive" | "aggressive" | "all_in" | "up" | "down" | "confirm";

export function pokerKey(key: string): KeyIntent | null {
  switch (key) {
    case "f":
    case "F":
      return "fold";
    case "c":
    case "C":
      return "passive";
    case "r":
    case "R":
      return "aggressive";
    case "a":
    case "A":
      return "all_in";
    case "ArrowUp":
    case "ArrowRight":
      return "up";
    case "ArrowDown":
    case "ArrowLeft":
      return "down";
    case "Enter":
      return "confirm";
    default:
      return null;
  }
}

export function bestCodes(hand: MadeHand | null): Set<string> {
  return new Set((hand?.best ?? []).map((card) => card.code));
}

export function madeFor(result: HandResult | null, seat: number): MadeHand | null {
  if (result === null) {
    return null;
  }
  const shown = result.shown.find((entry) => entry.seat === seat)?.hand ?? null;
  if (shown !== null) {
    return shown;
  }
  for (const pot of result.pots) {
    const hand = pot.winners.find((winner) => winner.seat === seat)?.hand ?? null;
    if (hand !== null) {
      return hand;
    }
  }
  return null;
}

export function wonBy(result: HandResult | null, seat: number): number {
  return (result?.pots ?? []).reduce(
    (sum, pot) => sum + pot.winners.filter((winner) => winner.seat === seat).reduce((part, winner) => part + winner.amount, 0),
    0,
  );
}

export function potName(index: number, count: number): string {
  if (count <= 1) {
    return "Pot";
  }
  return index === 0 ? "Pot principal" : count > 2 ? `Pot annexe ${index}` : "Pot annexe";
}

export function rankLabel(rank: number): string {
  return rank === 1 ? "1er" : `${rank}e`;
}

export function exportHistory(entries: readonly JournalEntry[], nameOf: (seat: number) => string, at: Date): string {
  const stamp = at.toLocaleString("fr-FR", { dateStyle: "short", timeStyle: "short" });
  const lines = [`rcord · Poker Texas Hold'em No Limit — historique exporté le ${stamp}`, VIRTUAL_CHIPS, ODD_CHIP_RULE, ""];
  for (const entry of entries) {
    lines.push(`Main n° ${entry.number} · blindes ${blindsLabel(entry.smallBlind, entry.bigBlind)} · bouton : ${nameOf(entry.button)}`);
    if (entry.board.length > 0) {
      lines.push(`Tableau : ${entry.board.map(cardText).join(" ")}`);
    }
    for (const player of entry.players) {
      const delta = player.end - player.start;
      const sign = delta > 0 ? `+${chips(delta)}` : delta < 0 ? `−${chips(-delta)}` : "±0";
      const cards = player.cards !== null && player.cards.length > 0 ? ` · ${player.cards.map(cardText).join(" ")}` : "";
      const label = player.cards !== null && player.label !== null ? ` · ${player.label}` : "";
      lines.push(`  ${nameOf(player.seat)} : ${chips(player.start)} → ${chips(player.end)} (${sign})${cards}${label}`);
    }
    for (const street of STREETS) {
      const acts = entry.actions.filter((action) => action.street === street);
      if (acts.length > 0) {
        lines.push(
          `  ${STREET_NAMES[street]} : ${acts.map((action) => `${nameOf(action.seat)} ${actLabel(action)}${action.auto ? " (auto)" : ""}`).join(" ; ")}`,
        );
      }
    }
    entry.pots.forEach((pot, index) => {
      const winners = pot.winners.map((winner) => `${nameOf(winner.seat)} ${chips(winner.amount)}`).join(", ");
      lines.push(`  ${potName(index, entry.pots.length)} ${chips(pot.amount)} : ${winners}${entry.uncontested ? " (sans abattage)" : ""}`);
    });
    lines.push("");
  }
  return lines.join("\n");
}

export function historyFileName(at: Date): string {
  const pad = (value: number): string => String(value).padStart(2, "0");
  return `poker-rcord-${at.getFullYear()}-${pad(at.getMonth() + 1)}-${pad(at.getDate())}-${pad(at.getHours())}${pad(at.getMinutes())}.txt`;
}

export type TrackStatus = "current" | "beaten" | "possible" | "impossible";
export type TrackerState = "off" | "loading" | "error" | "live" | "neutral";
export type TrackerRow = { status: TrackStatus; detail: string; outs: string };
export type TrackerView = {
  state: TrackerState;
  key: string;
  preflop: boolean;
  note: string;
  summary: string;
  label: string;
  rows: Partial<Record<Category, TrackerRow>>;
};

export const POKER_TRACKER_KEY = "rcord.poker.tracker";

export function readTracker(raw: string | null): boolean {
  return raw === "on";
}

export type PokerPrefs = { fourColor: boolean; memo: boolean; exportHistory: boolean };

export const DEFAULT_POKER_PREFS: PokerPrefs = { fourColor: false, memo: true, exportHistory: true };
export const POKER_PREFS_KEY = "rcord.poker.prefs";

export function readPokerPrefs(raw: string | null): PokerPrefs {
  if (raw === null) {
    return { ...DEFAULT_POKER_PREFS };
  }
  let parsed: unknown;
  try {
    parsed = JSON.parse(raw);
  } catch {
    return { ...DEFAULT_POKER_PREFS };
  }
  const stored = asObject(parsed) ?? {};
  const flag = (key: keyof PokerPrefs): boolean => (typeof stored[key] === "boolean" ? (stored[key] as boolean) : DEFAULT_POKER_PREFS[key]);
  return { fourColor: flag("fourColor"), memo: flag("memo"), exportHistory: flag("exportHistory") };
}

export function relative(at: number | null, serverNow: number): number | null {
  return at === null ? null : Math.max(0, at - serverNow);
}

export function nextLevelText(blinds: Blinds, remainingMs: number | null): string | null {
  if (blinds.next === null) {
    return null;
  }
  const next = blindsLabel(blinds.next.small, blinds.next.big);
  if (blinds.inHands !== null) {
    return blinds.inHands <= 1 ? `Prochain niveau ${next} à la main suivante` : `Prochain niveau ${next} dans ${blinds.inHands} mains`;
  }
  if (remainingMs !== null) {
    const minutes = Math.ceil(remainingMs / 60_000);
    return minutes <= 1 ? `Prochain niveau ${next} dans moins d'une minute` : `Prochain niveau ${next} dans ${minutes} min`;
  }
  return null;
}
