import type { Category, PlayingCard, PokerHand, PokerSeat, Street } from "./pokerView";

export type TrackStatus = "current" | "beaten" | "possible" | "impossible";
export type Reach = "hand" | "board";

export type TrackRow = {
  category: Category;
  status: TrackStatus;
  hits: number;
  probability: number | null;
  need: number | null;
  reach: Reach | null;
  outs: string[];
};

export type Tracking = {
  key: string;
  street: Street;
  toCome: number;
  total: number;
  current: Category;
  rank: number;
  label: string;
  draws: string[];
  rows: TrackRow[];
};

const RANKS = "23456789TJQKA";
const SUITS = "shdc";
const ACE = 12;
const QUEEN = 10;
const WHEEL = (1 << ACE) | 0b1111;
const ROYAL_RANKS = [8, 9, 10, 11, 12];
const CACHE_MAX = 48;

const CATEGORY_ORDER: readonly Category[] = [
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

const SINGULAR = ["2", "3", "4", "5", "6", "7", "8", "9", "10", "Valet", "Dame", "Roi", "As"];
const PLURAL = ["2", "3", "4", "5", "6", "7", "8", "9", "10", "Valets", "Dames", "Rois", "As"];
const SUIT_TITLES = ["Pique", "Cœur", "Carreau", "Trèfle"];

const cache = new Map<string, Tracking>();

type Pool = { counts: number[]; suits: number[]; mask: number };

function cardIndex(card: PlayingCard): number {
  const rank = RANKS.indexOf(card.rank);
  const suit = SUITS.indexOf(card.suit);
  return rank < 0 || suit < 0 ? -1 : rank * 4 + suit;
}

function cardCode(index: number): string {
  return `${RANKS.charAt(index >> 2)}${SUITS.charAt(index & 3)}`;
}

function popcount(value: number): number {
  let bits = value;
  let count = 0;
  while (bits !== 0) {
    bits &= bits - 1;
    count += 1;
  }
  return count;
}

function straightHigh(mask: number): number {
  for (let high = ACE; high >= 4; high -= 1) {
    const window = 0b11111 << (high - 4);
    if ((mask & window) === window) {
      return high;
    }
  }
  return (mask & WHEEL) === WHEEL ? 3 : -1;
}

function poolOf(cards: readonly number[]): Pool {
  const pool: Pool = { counts: new Array<number>(13).fill(0), suits: [0, 0, 0, 0], mask: 0 };
  for (const card of cards) {
    add(pool, card);
  }
  return pool;
}

function add(pool: Pool, card: number): void {
  const rank = card >> 2;
  pool.counts[rank] = (pool.counts[rank] ?? 0) + 1;
  pool.suits[card & 3] = (pool.suits[card & 3] ?? 0) | (1 << rank);
  pool.mask |= 1 << rank;
}

function copy(pool: Pool): Pool {
  return { counts: pool.counts.slice(), suits: pool.suits.slice(), mask: pool.mask };
}

function flushSuit(pool: Pool): number {
  return pool.suits.findIndex((bits) => popcount(bits) >= 5);
}

function classify(pool: Pool): number {
  const suit = flushSuit(pool);
  if (suit >= 0) {
    const high = straightHigh(pool.suits[suit] ?? 0);
    if (high === ACE) {
      return 9;
    }
    if (high >= 0) {
      return 8;
    }
  }
  let quads = 0;
  let trips = 0;
  let pairs = 0;
  for (const count of pool.counts) {
    if (count === 4) {
      quads += 1;
    } else if (count === 3) {
      trips += 1;
    } else if (count === 2) {
      pairs += 1;
    }
  }
  if (quads > 0) {
    return 7;
  }
  if (trips >= 2 || (trips === 1 && pairs >= 1)) {
    return 6;
  }
  if (suit >= 0) {
    return 5;
  }
  if (straightHigh(pool.mask) >= 0) {
    return 4;
  }
  if (trips > 0) {
    return 3;
  }
  if (pairs >= 2) {
    return 2;
  }
  return pairs === 1 ? 1 : 0;
}

function ranksWith(pool: Pool, count: number): number[] {
  const ranks: number[] = [];
  for (let rank = ACE; rank >= 0; rank -= 1) {
    if (pool.counts[rank] === count) {
      ranks.push(rank);
    }
  }
  return ranks;
}

function of(rank: number): string {
  return rank === ACE ? "d'As" : `de ${PLURAL[rank]}`;
}

function to(rank: number): string {
  if (rank === ACE) {
    return "à l'As";
  }
  return rank === QUEEN ? "à la Dame" : `au ${SINGULAR[rank]}`;
}

function labelOf(pool: Pool, category: number): string {
  switch (category) {
    case 9:
      return "Quinte flush royale";
    case 8:
      return `Quinte flush ${to(straightHigh(pool.suits[flushSuit(pool)] ?? 0))}`;
    case 7:
      return `Carré ${of(ranksWith(pool, 4)[0] ?? 0)}`;
    case 6: {
      const trips = ranksWith(pool, 3);
      const top = trips[0] ?? 0;
      const second = [...trips.slice(1), ...ranksWith(pool, 2)].sort((left, right) => right - left)[0] ?? 0;
      return `Full aux ${PLURAL[top]} par les ${PLURAL[second]}`;
    }
    case 5:
      return `Couleur à ${SUIT_TITLES[flushSuit(pool)] ?? "Pique"}`;
    case 4:
      return `Quinte ${to(straightHigh(pool.mask))}`;
    case 3:
      return `Brelan ${of(ranksWith(pool, 3)[0] ?? 0)}`;
    case 2: {
      const pairs = ranksWith(pool, 2);
      return `Double paire (${PLURAL[pairs[0] ?? 0]} et ${PLURAL[pairs[1] ?? 0]})`;
    }
    case 1:
      return `Paire ${of(ranksWith(pool, 2)[0] ?? 0)}`;
    default: {
      let high = 0;
      for (let rank = ACE; rank >= 0; rank -= 1) {
        if ((pool.counts[rank] ?? 0) > 0) {
          high = rank;
          break;
        }
      }
      return `Hauteur ${SINGULAR[high]}`;
    }
  }
}

function drawsOf(pool: Pool, category: number): string[] {
  const draws: string[] = [];
  if (category < 5 && pool.suits.some((bits) => popcount(bits) === 4)) {
    draws.push("Tirage couleur");
  }
  if (category < 4) {
    const completing = new Set<number>();
    for (let rank = 0; rank <= ACE; rank += 1) {
      if ((pool.mask & (1 << rank)) === 0 && straightHigh(pool.mask | (1 << rank)) >= 0) {
        completing.add(rank);
      }
    }
    if (completing.size > 0) {
      const low = (rank: number): number => (rank === -1 ? ACE : rank);
      let run = false;
      let open = false;
      for (let start = -1; start <= 9; start += 1) {
        const cells = [start, start + 1, start + 2, start + 3].map(low);
        if (!cells.every((rank) => (pool.mask & (1 << rank)) !== 0)) {
          continue;
        }
        run = true;
        const below = start - 1 >= -1 ? low(start - 1) : null;
        const above = start + 4 <= ACE ? start + 4 : null;
        if (below !== null && above !== null && completing.has(below) && completing.has(above)) {
          open = true;
        }
      }
      if (open) {
        draws.push("Tirage quinte par les deux bouts");
      } else if (completing.size >= 2) {
        draws.push("Tirage quinte double ventrale");
      } else {
        draws.push(run ? "Tirage quinte par un bout" : "Tirage quinte ventrale");
      }
    }
  }
  return draws;
}

function windowHits(ranks: readonly number[], high: number): number {
  const window = high === 3 ? [ACE, 0, 1, 2, 3] : [high - 4, high - 3, high - 2, high - 1, high];
  return new Set(ranks.filter((rank) => window.includes(rank))).size;
}

function needFor(category: number, hole: readonly number[]): number {
  const ranks = hole.map((card) => card >> 2);
  const suits = hole.map((card) => card & 3);
  const paired = ranks[0] === ranks[1];
  const suited = suits[0] === suits[1];
  switch (category) {
    case 1:
      return 1;
    case 2:
      return 2;
    case 3:
      return paired ? 1 : 2;
    case 4: {
      let best = 0;
      for (let high = 3; high <= ACE; high += 1) {
        best = Math.max(best, windowHits(ranks, high));
      }
      return 5 - best;
    }
    case 5:
      return suited ? 3 : 4;
    case 6:
      return 3;
    case 7:
      return paired ? 2 : 3;
    case 8: {
      let best = 1;
      if (suited) {
        for (let high = 3; high < ACE; high += 1) {
          best = Math.max(best, windowHits(ranks, high));
        }
      }
      return 5 - best;
    }
    case 9: {
      const broadway = ranks.filter((rank) => ROYAL_RANKS.includes(rank)).length;
      return 5 - (suited ? broadway : Math.min(1, broadway));
    }
    default:
      return 0;
  }
}

function streetOf(boardLength: number): Street {
  return boardLength === 0 ? "preflop" : boardLength === 3 ? "flop" : boardLength === 4 ? "turn" : "river";
}

function compute(hole: number[], board: number[], key: string): Tracking {
  const known = [...hole, ...board];
  const base = poolOf(known);
  const current = classify(base);
  const toCome = board.length === 0 ? 5 : 5 - board.length;
  const hist = new Array<number>(10).fill(0);
  const outs: string[][] = Array.from({ length: 10 }, () => []);
  let total = 0;
  if (board.length > 0) {
    const seen = new Set(known);
    const deck: number[] = [];
    for (let card = 0; card < 52; card += 1) {
      if (!seen.has(card)) {
        deck.push(card);
      }
    }
    if (toCome === 0) {
      hist[current] = 1;
      total = 1;
    } else if (toCome === 1) {
      for (const card of deck) {
        const pool = copy(base);
        add(pool, card);
        const category = classify(pool);
        hist[category] = (hist[category] ?? 0) + 1;
        outs[category]?.push(cardCode(card));
        total += 1;
      }
    } else {
      for (let first = 0; first < deck.length; first += 1) {
        const partial = copy(base);
        add(partial, deck[first] ?? 0);
        for (let second = first + 1; second < deck.length; second += 1) {
          const pool = copy(partial);
          add(pool, deck[second] ?? 0);
          const category = classify(pool);
          hist[category] = (hist[category] ?? 0) + 1;
          total += 1;
        }
      }
    }
  }
  const preflop = board.length === 0;
  const rows: TrackRow[] = [];
  for (let category = 9; category >= 0; category -= 1) {
    const hits = hist[category] ?? 0;
    const status: TrackStatus =
      category === current ? "current" : category < current ? "beaten" : preflop || hits > 0 ? "possible" : "impossible";
    const need = preflop && status === "possible" ? needFor(category, hole) : null;
    rows.push({
      category: CATEGORY_ORDER[category] ?? "high_card",
      status,
      hits,
      probability: preflop ? null : total > 0 ? hits / total : 0,
      need,
      reach: need === null ? null : need <= 3 ? "hand" : "board",
      outs: toCome === 1 && (status === "possible" || status === "current") ? (outs[category] ?? []) : [],
    });
  }
  return {
    key,
    street: streetOf(board.length),
    toCome,
    total,
    current: CATEGORY_ORDER[current] ?? "high_card",
    rank: current,
    label: labelOf(base, current),
    draws: toCome > 0 && !preflop ? drawsOf(base, current) : [],
    rows,
  };
}

export function trackerInput(mine: PokerSeat | null, hand: PokerHand | null): { hole: PlayingCard[]; board: PlayingCard[] } | null {
  if (mine === null || hand === null || !mine.inHand || mine.folded || mine.out !== null || mine.cards === null || mine.cards.length !== 2) {
    return null;
  }
  if (hand.stage === "payout" && hand.board.length < 5) {
    return null;
  }
  return { hole: mine.cards, board: hand.board };
}

export function trackHand(holeCards: readonly PlayingCard[], boardCards: readonly PlayingCard[]): Tracking | null {
  if (holeCards.length !== 2 || ![0, 3, 4, 5].includes(boardCards.length)) {
    return null;
  }
  const hole = holeCards.map(cardIndex);
  const board = boardCards.map(cardIndex);
  const known = [...hole, ...board];
  if (known.some((card) => card < 0) || new Set(known).size !== known.length) {
    return null;
  }
  const key = `${[...holeCards].map((card) => card.code).sort().join(" ")}|${boardCards.map((card) => card.code).join(" ")}`;
  const cached = cache.get(key);
  if (cached !== undefined) {
    return cached;
  }
  const tracking = compute(hole, board, key);
  cache.set(key, tracking);
  if (cache.size > CACHE_MAX) {
    const oldest = cache.keys().next().value;
    if (oldest !== undefined) {
      cache.delete(oldest);
    }
  }
  return tracking;
}

export function percentText(probability: number): string {
  if (probability <= 0) {
    return "0 %";
  }
  if (probability >= 1) {
    return "100 %";
  }
  const tenths = Math.round(probability * 1000);
  if (tenths === 0) {
    return "< 0,1 %";
  }
  if (tenths === 1000) {
    return "> 99,9 %";
  }
  return `${(tenths / 10).toFixed(1).replace(".", ",")} %`;
}

export function chanceText(row: TrackRow, tracking: Tracking): string {
  if (row.probability === null) {
    return "";
  }
  const percent = percentText(row.probability);
  if (tracking.toCome === 1 && (row.status === "possible" || row.status === "current")) {
    return `${row.hits} carte${row.hits > 1 ? "s" : ""} · ${percent}`;
  }
  return percent;
}

export function reachText(row: TrackRow): string {
  if (row.need === null) {
    return "";
  }
  const cards = `${row.need} carte${row.need > 1 ? "s" : ""}`;
  return row.reach === "hand"
    ? `Accessible · ${cards} du tableau ${row.need > 1 ? "suffisent" : "suffit"}`
    : `Théorique · il faut ${cards} précises du tableau`;
}

export function pillText(tracking: Tracking): string {
  return [tracking.label, ...tracking.draws].join(" · ");
}

export function streetSummary(tracking: Tracking): string {
  switch (tracking.street) {
    case "preflop":
      return "Préflop · faisabilité de chaque combinaison avec les 5 cartes communes à venir";
    case "flop":
      return `Flop · probabilités exactes sur les ${tracking.total.toLocaleString("fr-FR")} tirages possibles du turn et de la river`;
    case "turn":
      return `Turn · probabilités exactes sur les ${tracking.total} cartes possibles de la river`;
    case "river":
      return "River · votre main est finale";
  }
}
