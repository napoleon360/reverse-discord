import type { Id } from "../api";

export type Team = "red" | "blue";
export type Role = "spymaster" | "agent";
export type CardColor = "red" | "blue" | "neutral" | "assassin";
export type CodenamesPhase = "lobby" | "playing" | "match_over";
export type CodenamesMode = "versus" | "coop";

export type CodenamesSeat = { userId: Id; team: Team | null; role: Role };
export type CodenamesCard = { index: number; word: string; revealed: boolean; color: CardColor | null; by: Id | null };
export type CodenamesClue = { word: string; number: number | null; guessed: number; left: number | null };
export type CodenamesReveal = { card: number; color: CardColor; by: Id | null };
export type CodenamesHistory = { team: Team; word: string; number: number | null; by: Id | null; reveals: CodenamesReveal[] };
export type CodenamesOptions = { timer_s: number; coop_turns: number; announce: boolean };

export type CodenamesBoard = {
  mode: CodenamesMode;
  cards: CodenamesCard[];
  starting: Team;
  turn: Team;
  stage: "clue" | "guess";
  clue: CodenamesClue | null;
  history: CodenamesHistory[];
  picks: Map<number, Id[]>;
  remaining: Record<Team, number>;
  deadlineMs: number | null;
  turns: number;
  turnsLeft: number | null;
  winner: Team | null;
  reason: string | null;
  key: boolean;
};

export type CodenamesView = {
  phase: CodenamesPhase;
  options: CodenamesOptions;
  match: number;
  serverNow: number;
  seats: CodenamesSeat[];
  you: { team: Team | null; role: Role } | null;
  modeHint: CodenamesMode;
  board: CodenamesBoard | null;
};

export const CODENAMES_TIMERS: readonly number[] = [0, 60, 90, 120];
export const COOP_TURNS: readonly number[] = [5, 6, 7, 8, 9, 10, 11, 12];
export const CLUE_MAX_CHARS = 24;
export const CLUE_NUMBERS: readonly string[] = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "inf"];
export const VERSUS_MIN = 4;

export const TEAM_LABELS: Record<Team, string> = { red: "Rouge", blue: "Bleue" };
export const COLOR_LABELS: Record<CardColor, string> = {
  red: "agent rouge",
  blue: "agent bleu",
  neutral: "passant",
  assassin: "assassin",
};

const ENDINGS: Record<string, string> = {
  assassin: "L'assassin a été démasqué.",
  agents: "Tous les agents ont été retrouvés.",
  turns: "Les tours sont épuisés.",
  forfeit: "Une équipe s'est retrouvée incomplète.",
  stopped: "Partie arrêtée par l'hôte.",
  bot: "Partie arrêtée.",
};

function asObject(value: unknown): Record<string, unknown> | null {
  return typeof value === "object" && value !== null && !Array.isArray(value) ? (value as Record<string, unknown>) : null;
}

function asNumber(value: unknown, fallback: number): number {
  return typeof value === "number" && Number.isFinite(value) ? value : fallback;
}

function asTeam(value: unknown): Team | null {
  return value === "red" || value === "blue" ? value : null;
}

function asColor(value: unknown): CardColor | null {
  return value === "red" || value === "blue" || value === "neutral" || value === "assassin" ? value : null;
}

function asId(value: unknown): Id | null {
  return typeof value === "string" && value !== "" ? value : null;
}

function asCount(value: unknown): number | null {
  return typeof value === "number" && Number.isFinite(value) ? value : null;
}

export function parseCodenamesOptions(value: unknown): CodenamesOptions {
  const raw = asObject(value) ?? {};
  const timer = asNumber(raw.timer_s, 0);
  const turns = asNumber(raw.coop_turns, 9);
  return {
    timer_s: CODENAMES_TIMERS.includes(timer) ? timer : 0,
    coop_turns: COOP_TURNS.includes(turns) ? turns : 9,
    announce: raw.announce !== false,
  };
}

function parseReveal(value: unknown): CodenamesReveal | null {
  const raw = asObject(value);
  const color = asColor(raw?.color);
  if (raw === null || color === null || typeof raw.card !== "number") {
    return null;
  }
  return { card: raw.card, color, by: asId(raw.by) };
}

function parseBoard(value: unknown): CodenamesBoard | null {
  const raw = asObject(value);
  if (raw === null || !Array.isArray(raw.cards)) {
    return null;
  }
  const cards = raw.cards.map((entry, index): CodenamesCard => {
    const card = asObject(entry) ?? {};
    return {
      index,
      word: typeof card.word === "string" ? card.word : "",
      revealed: card.revealed === true,
      color: asColor(card.color),
      by: asId(card.by),
    };
  });
  const clue = asObject(raw.clue);
  const picks = new Map<number, Id[]>();
  for (const entry of Array.isArray(raw.picks) ? raw.picks : []) {
    const pick = asObject(entry);
    if (pick !== null && typeof pick.card === "number" && Array.isArray(pick.users)) {
      picks.set(
        pick.card,
        pick.users.filter((user): user is Id => typeof user === "string"),
      );
    }
  }
  const remaining = asObject(raw.remaining) ?? {};
  return {
    mode: raw.mode === "coop" ? "coop" : "versus",
    cards,
    starting: asTeam(raw.starting) ?? "red",
    turn: asTeam(raw.turn) ?? "red",
    stage: raw.stage === "guess" ? "guess" : "clue",
    clue:
      clue !== null && typeof clue.word === "string"
        ? { word: clue.word, number: asCount(clue.number), guessed: asNumber(clue.guessed, 0), left: asCount(clue.left) }
        : null,
    history: (Array.isArray(raw.history) ? raw.history : [])
      .map((entry) => asObject(entry))
      .filter((entry): entry is Record<string, unknown> => entry !== null && typeof entry.word === "string")
      .map((entry) => ({
        team: asTeam(entry.team) ?? "red",
        word: String(entry.word),
        number: asCount(entry.number),
        by: asId(entry.by),
        reveals: (Array.isArray(entry.reveals) ? entry.reveals : [])
          .map(parseReveal)
          .filter((reveal): reveal is CodenamesReveal => reveal !== null),
      })),
    picks,
    remaining: { red: asNumber(remaining.red, 0), blue: asNumber(remaining.blue, 0) },
    deadlineMs: asCount(raw.deadline_ms),
    turns: asNumber(raw.turns, 0),
    turnsLeft: asCount(raw.turns_left),
    winner: asTeam(raw.winner),
    reason: typeof raw.reason === "string" ? raw.reason : null,
    key: raw.key === true,
  };
}

export function parseCodenames(value: Record<string, unknown>): CodenamesView | null {
  if (value.kind !== "codenames") {
    return null;
  }
  const phase = value.phase === "playing" || value.phase === "match_over" ? value.phase : "lobby";
  const you = asObject(value.you);
  return {
    phase,
    options: parseCodenamesOptions(value.options),
    match: asNumber(value.match, 0),
    serverNow: asNumber(value.server_now, 0),
    seats: (Array.isArray(value.seats) ? value.seats : [])
      .map((entry) => asObject(entry))
      .filter((entry): entry is Record<string, unknown> => entry !== null && typeof entry.user_id === "string")
      .map((entry) => ({
        userId: String(entry.user_id),
        team: asTeam(entry.team),
        role: entry.role === "spymaster" ? "spymaster" : "agent",
      })),
    you: you === null ? null : { team: asTeam(you.team), role: you.role === "spymaster" ? "spymaster" : "agent" },
    modeHint: value.mode_hint === "versus" ? "versus" : "coop",
    board: parseBoard(value.board),
  };
}

export function clueNumberLabel(number: number | null): string {
  return number === null ? "∞" : String(number);
}

export function clueNumberValue(choice: string): number | "inf" {
  return choice === "inf" ? "inf" : Math.max(0, Math.min(9, Number(choice) || 0));
}

export function cleanClue(raw: string): string | null {
  const word = raw.trim();
  const letters = [...word].filter((letter) => /\p{L}/u.test(letter)).length;
  if (word.length === 0 || [...word].length > CLUE_MAX_CHARS || letters < 2 || !/^[\p{L}'-]+$/u.test(word)) {
    return null;
  }
  return word;
}

export function teamOf(view: CodenamesView, team: Team): { spymaster: CodenamesSeat | null; agents: CodenamesSeat[] } {
  const members = view.seats.filter((seat) => seat.team === team);
  return {
    spymaster: members.find((seat) => seat.role === "spymaster") ?? null,
    agents: members.filter((seat) => seat.role === "agent"),
  };
}

export function lobbyProblem(view: CodenamesView, present: number): string | null {
  if (present < VERSUS_MIN) {
    return present === 0 ? "Aucun joueur n'est installé." : null;
  }
  for (const team of ["red", "blue"] as const) {
    const side = teamOf(view, team);
    if (side.spymaster === null) {
      return `L'équipe ${TEAM_LABELS[team]} n'a pas encore de Maître-Espion.`;
    }
    if (side.agents.length === 0) {
      return `L'équipe ${TEAM_LABELS[team]} n'a pas encore d'agent.`;
    }
  }
  return null;
}

export function endingLine(reason: string | null): string {
  return reason === null ? "" : (ENDINGS[reason] ?? "Partie terminée.");
}

export function canGiveClue(view: CodenamesView): boolean {
  const board = view.board;
  return (
    view.phase === "playing" &&
    board !== null &&
    board.mode === "versus" &&
    board.stage === "clue" &&
    view.you?.role === "spymaster" &&
    view.you.team === board.turn
  );
}

export function canGuess(view: CodenamesView): boolean {
  const board = view.board;
  if (view.phase !== "playing" || board === null || board.stage !== "guess" || view.you === null) {
    return false;
  }
  return view.you.role === "agent" && view.you.team === board.turn;
}

export function remainingSeconds(deadlineMs: number | null, serverNow: number, elapsedMs: number): number | null {
  if (deadlineMs === null) {
    return null;
  }
  return Math.max(0, Math.ceil((deadlineMs - serverNow - elapsedMs) / 1000));
}

export function resultHeadline(mode: "versus" | "coop", winner: Team | null): string {
  if (mode === "coop") {
    return winner === "red" ? "Mission réussie en coopération" : "Mission échouée en coopération";
  }
  return winner === null ? "Partie arrêtée" : `L'équipe ${TEAM_LABELS[winner]} gagne`;
}

export function resultDetail(reason: string | null, clues: number, turns: number): string {
  const counts = `${clues} indice${clues > 1 ? "s" : ""} · ${turns} tour${turns > 1 ? "s" : ""}`;
  return [endingLine(reason), counts].filter((part) => part !== "").join(" ");
}
