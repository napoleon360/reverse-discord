import type { Id } from "../api";

export type PetitBacPhase = "lobby" | "playing" | "match_over";
export type PetitBacStage = "writing" | "countdown" | "review";
export type PetitBacOptions = { rounds: number; timer_s: number; rare_letters: boolean; categories: string[]; announce: boolean };
export type PetitBacRow = { userId: Id; texts: string[]; points: number[]; bonus: number; total: number };
export type PetitBacContest = {
  index: number;
  category: number;
  text: string;
  by: Id | null;
  keep: number;
  refuse: number;
  refused: boolean;
  mine: boolean | null;
  voters: Id[];
};

export type PetitBacRound = {
  number: number;
  rounds: number;
  letter: string;
  categories: string[];
  stage: PetitBacStage;
  deadlineMs: number;
  stopBy: Id | null;
  mine: string[];
  filled: Record<Id, number>;
  answers: PetitBacRow[] | null;
  contests: PetitBacContest[];
};

export type PetitBacView = {
  phase: PetitBacPhase;
  options: PetitBacOptions;
  match: number;
  serverNow: number;
  solo: boolean;
  players: Id[];
  bank: string[];
  catalog: { id: string; name: string }[];
  round: PetitBacRound | null;
  ranking: { userId: Id; score: number }[];
  history: { letter: string; points: Record<Id, number> }[];
};

export const ROUND_CHOICES: readonly number[] = [3, 4, 5, 6, 7, 8];
export const TIMER_CHOICES: readonly number[] = [60, 75, 90];
export const PER_ROUND = 7;
export const POOL_MAX = 40;
export const CUSTOM_MAX = 10;
export const CATEGORY_MIN_CHARS = 2;
export const CATEGORY_MAX_CHARS = 32;
export const ANSWER_MAX_CHARS = 40;
export const RARE_LETTERS = "KQWXYZ";

function asObject(value: unknown): Record<string, unknown> | null {
  return typeof value === "object" && value !== null && !Array.isArray(value) ? (value as Record<string, unknown>) : null;
}

function asNumber(value: unknown, fallback: number): number {
  return typeof value === "number" && Number.isFinite(value) ? value : fallback;
}

function strings(value: unknown): string[] {
  return Array.isArray(value) ? value.map((entry) => (typeof entry === "string" ? entry : "")) : [];
}

function numbers(value: unknown): number[] {
  return Array.isArray(value) ? value.map((entry) => asNumber(entry, 0)) : [];
}

export function parsePetitBacOptions(value: unknown): PetitBacOptions {
  const raw = asObject(value) ?? {};
  return {
    rounds: asNumber(raw.rounds, 5),
    timer_s: asNumber(raw.timer_s, 75),
    rare_letters: raw.rare_letters === true,
    categories: strings(raw.categories).filter((entry) => entry !== ""),
    announce: raw.announce !== false,
  };
}

function parseRound(value: unknown): PetitBacRound | null {
  const raw = asObject(value);
  if (raw === null) {
    return null;
  }
  const stage = raw.stage === "countdown" || raw.stage === "review" ? raw.stage : "writing";
  const filled: Record<Id, number> = {};
  for (const [userId, count] of Object.entries(asObject(raw.filled) ?? {})) {
    filled[userId] = asNumber(count, 0);
  }
  return {
    number: asNumber(raw.number, 1),
    rounds: asNumber(raw.rounds, 1),
    letter: typeof raw.letter === "string" ? raw.letter : "?",
    categories: strings(raw.categories),
    stage,
    deadlineMs: asNumber(raw.deadline_ms, 0),
    stopBy: typeof raw.stop_by === "string" ? raw.stop_by : null,
    mine: strings(raw.mine),
    filled,
    answers: Array.isArray(raw.answers)
      ? raw.answers
          .map((entry) => asObject(entry))
          .filter((entry): entry is Record<string, unknown> => entry !== null && typeof entry.user_id === "string")
          .map((entry) => ({
            userId: String(entry.user_id),
            texts: strings(entry.texts),
            points: numbers(entry.points),
            bonus: asNumber(entry.bonus, 0),
            total: asNumber(entry.total, 0),
          }))
      : null,
    contests: (Array.isArray(raw.contests) ? raw.contests : [])
      .map((entry) => asObject(entry))
      .filter((entry): entry is Record<string, unknown> => entry !== null)
      .map((entry, position) => ({
        index: asNumber(entry.index, position),
        category: asNumber(entry.category, 0),
        text: typeof entry.text === "string" ? entry.text : "",
        by: typeof entry.by === "string" ? entry.by : null,
        keep: asNumber(entry.keep, 0),
        refuse: asNumber(entry.refuse, 0),
        refused: entry.refused === true,
        mine: typeof entry.mine === "boolean" ? entry.mine : null,
        voters: Array.isArray(entry.voters) ? entry.voters.filter((voter): voter is Id => typeof voter === "string") : [],
      })),
  };
}

export function parsePetitBac(value: Record<string, unknown>): PetitBacView | null {
  if (value.kind !== "petitbac") {
    return null;
  }
  const phase = value.phase === "playing" || value.phase === "match_over" ? value.phase : "lobby";
  return {
    phase,
    options: parsePetitBacOptions(value.options),
    match: asNumber(value.match, 0),
    serverNow: asNumber(value.server_now, 0),
    solo: value.solo === true,
    players: Array.isArray(value.players) ? value.players.filter((entry): entry is Id => typeof entry === "string") : [],
    bank: (Array.isArray(value.bank) ? value.bank : [])
      .map((entry) => asObject(entry)?.name)
      .filter((name): name is string => typeof name === "string"),
    catalog: (Array.isArray(value.bank) ? value.bank : [])
      .map((entry) => asObject(entry))
      .filter((entry): entry is Record<string, unknown> => entry !== null && typeof entry.id === "string" && typeof entry.name === "string")
      .map((entry) => ({ id: String(entry.id), name: String(entry.name) })),
    round: parseRound(value.round),
    ranking: (Array.isArray(value.ranking) ? value.ranking : [])
      .map((entry) => asObject(entry))
      .filter((entry): entry is Record<string, unknown> => entry !== null && typeof entry.user_id === "string")
      .map((entry) => ({ userId: String(entry.user_id), score: asNumber(entry.score, 0) })),
    history: (Array.isArray(value.history) ? value.history : [])
      .map((entry) => asObject(entry))
      .filter((entry): entry is Record<string, unknown> => entry !== null)
      .map((entry) => {
        const points: Record<Id, number> = {};
        for (const [userId, score] of Object.entries(asObject(entry.points) ?? {})) {
          points[userId] = asNumber(score, 0);
        }
        return { letter: typeof entry.letter === "string" ? entry.letter.toUpperCase() : "?", points };
      }),
  };
}

export function foldKey(text: string): string {
  return text
    .normalize("NFKD")
    .replace(/\p{M}/gu, "")
    .toLocaleLowerCase("fr")
    .replace(/œ/g, "oe")
    .replace(/æ/g, "ae")
    .replace(/ß/g, "ss")
    .replace(/[^\p{L}\p{N}]/gu, "");
}

export function sharedAnswer(mine: string | null | undefined, text: string): boolean {
  const own = foldKey(mine ?? "");
  return own !== "" && own === foldKey(text);
}

export function cleanCategory(raw: string): string | null {
  const label = raw.trim().replace(/\s+/g, " ");
  const length = [...label].length;
  if (length < CATEGORY_MIN_CHARS || length > CATEGORY_MAX_CHARS || /[<>]/.test(label)) {
    return null;
  }
  return label;
}

export function categoryProblem(categories: string[], bank: string[]): string | null {
  if (categories.length < PER_ROUND) {
    return `Gardez au moins ${PER_ROUND} catégories : chaque manche en tire ${PER_ROUND}.`;
  }
  if (categories.length > POOL_MAX) {
    return `${POOL_MAX} catégories au plus.`;
  }
  const keys = categories.map(foldKey);
  if (new Set(keys).size !== keys.length) {
    return "Deux catégories portent le même nom.";
  }
  const known = new Set(bank.map(foldKey));
  const custom = keys.filter((key) => !known.has(key)).length;
  if (custom > CUSTOM_MAX) {
    return `${CUSTOM_MAX} catégories personnalisées au plus.`;
  }
  return null;
}

export function moveCategory(categories: string[], index: number, step: number): string[] {
  const target = index + step;
  if (target < 0 || target >= categories.length) {
    return categories;
  }
  const next = [...categories];
  const [moved] = next.splice(index, 1);
  if (moved !== undefined) {
    next.splice(target, 0, moved);
  }
  return next;
}

export function startsRight(text: string, letter: string): boolean {
  const key = foldKey(text);
  return key.length >= 2 && key.startsWith(foldKey(letter));
}

export function gridFull(texts: string[], count: number): boolean {
  return texts.length >= count && texts.slice(0, count).every((text) => text.trim() !== "");
}

export function pointsClass(points: number): "unique" | "shared" | "zero" {
  return points >= 10 ? "unique" : points >= 5 ? "shared" : "zero";
}

export function secondsLeft(deadlineMs: number, serverNow: number, elapsedMs: number): number {
  return Math.max(0, Math.ceil((deadlineMs - serverNow - elapsedMs) / 1000));
}
