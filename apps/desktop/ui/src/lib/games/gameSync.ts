import { writable } from "svelte/store";
import type { Id } from "../api";

export const CONNECT4_ACTIVITY = "rcord:connect4";
export const CHESS_ACTIVITY = "rcord:chess";
export const SKETCH_ACTIVITY = "rcord:sketch";
export const TRIVIA_ACTIVITY = "rcord:trivia";
export const POKER_ACTIVITY = "rcord:poker";
export const CODENAMES_ACTIVITY = "rcord:codenames";
export const GARTIC_ACTIVITY = "rcord:gartic";
export const PETITBAC_ACTIVITY = "rcord:petitbac";
export const GAME_ACTIVITIES: readonly string[] = [
  CONNECT4_ACTIVITY,
  CHESS_ACTIVITY,
  SKETCH_ACTIVITY,
  TRIVIA_ACTIVITY,
  POKER_ACTIVITY,
  CODENAMES_ACTIVITY,
  GARTIC_ACTIVITY,
  PETITBAC_ACTIVITY,
];

export type GameKind = "connect4" | "chess" | "sketch" | "trivia" | "poker" | "codenames" | "gartic" | "petitbac";
export type GamePhase = "lobby" | "playing" | "round_over" | "reveal" | "match_over";
export type Series = "single" | "bo3" | "bo5";
export type Opening = "host" | "guest" | "random";

export type RoundResult = {
  winner: number | null;
  reason: string;
  aborted: boolean;
  starter: number;
  moves: number;
};

export type MatchResult = { winner: number | null; reason: string; aborted: boolean };

export type GameOptions = {
  series: Series;
  opening: Opening;
  announce: boolean;
  bot: string | null;
  rules: Record<string, unknown>;
};

export type BotLevel = { key: string; label: string; engine: string; available: boolean; note: string | null };

export type BotSeat = { seat: number; level: string; label: string };

export type GameView = {
  kind: GameKind;
  phase: GamePhase;
  options: GameOptions;
  seats: Id[];
  you: number | null;
  starter: number;
  match: number;
  round: number;
  series_rounds: number;
  rounds: RoundResult[];
  score: [number, number];
  rematch: [boolean, boolean];
  result: RoundResult | null;
  concluded: MatchResult | null;
  next_round_ms: number | null;
  board: Record<string, unknown> | null;
  bot: BotSeat | null;
  bot_levels: BotLevel[];
  thinking: boolean;
  settings: Record<string, unknown>;
  raw: Record<string, unknown>;
};

export type GameRecord = {
  sessionId: Id;
  rev: number;
  view: GameView;
  journal: Record<string, unknown>[];
  journalRound: number;
  receivedAt: number;
};

export type GameStatePayload = { session_id: Id; rev: number; game: unknown };

export type Merge = { record: GameRecord; changed: boolean; sync: boolean };

export type GameRejection = { sessionId: Id; error: string | null; reason: string; at: number };

export const gameRecords = writable<Record<Id, GameRecord>>({});
export const gameRejection = writable<GameRejection | null>(null);

export function isGameActivity(activityId: string): boolean {
  return GAME_ACTIVITIES.includes(activityId);
}

function asObject(value: unknown): Record<string, unknown> | null {
  return typeof value === "object" && value !== null && !Array.isArray(value) ? (value as Record<string, unknown>) : null;
}

function asNumber(value: unknown, fallback: number): number {
  return typeof value === "number" && Number.isFinite(value) ? value : fallback;
}

function asPair<T>(value: unknown, fallback: [T, T], guard: (entry: unknown) => entry is T): [T, T] {
  return Array.isArray(value) && value.length === 2 && guard(value[0]) && guard(value[1]) ? [value[0], value[1]] : fallback;
}

const isNumber = (entry: unknown): entry is number => typeof entry === "number";
const isBoolean = (entry: unknown): entry is boolean => typeof entry === "boolean";

function parseOptions(value: unknown): GameOptions {
  const raw = asObject(value) ?? {};
  const series = raw.series === "bo3" || raw.series === "bo5" ? raw.series : "single";
  const opening = raw.opening === "host" || raw.opening === "guest" ? raw.opening : "random";
  return {
    series,
    opening,
    announce: raw.announce !== false,
    bot: typeof raw.bot === "string" ? raw.bot : null,
    rules: asObject(raw.rules) ?? {},
  };
}

function parseBot(value: unknown): BotSeat | null {
  const raw = asObject(value);
  return raw !== null && typeof raw.seat === "number" && typeof raw.level === "string" && typeof raw.label === "string"
    ? { seat: raw.seat, level: raw.level, label: raw.label }
    : null;
}

function parseLevels(value: unknown): BotLevel[] {
  return (Array.isArray(value) ? value : [])
    .map((entry) => asObject(entry))
    .filter((entry): entry is Record<string, unknown> => entry !== null && typeof entry.key === "string" && typeof entry.label === "string")
    .map((entry) => ({
      key: String(entry.key),
      label: String(entry.label),
      engine: typeof entry.engine === "string" ? entry.engine : "house",
      available: entry.available === true,
      note: typeof entry.note === "string" ? entry.note : null,
    }));
}

const KINDS: readonly GameKind[] = ["connect4", "chess", "sketch", "trivia", "poker", "codenames", "gartic", "petitbac"];

function parseRound(value: unknown): RoundResult | null {
  const raw = asObject(value);
  if (raw === null || typeof raw.reason !== "string") {
    return null;
  }
  return {
    winner: typeof raw.winner === "number" ? raw.winner : null,
    reason: raw.reason,
    aborted: raw.aborted === true,
    starter: asNumber(raw.starter, 0),
    moves: asNumber(raw.moves, 0),
  };
}

export function parseView(value: unknown): GameView | null {
  const raw = asObject(value);
  const kind = KINDS.find((entry) => entry === raw?.kind);
  if (raw === null || kind === undefined) {
    return null;
  }
  const phases: GamePhase[] = ["lobby", "playing", "round_over", "reveal", "match_over"];
  const phase = phases.find((entry) => entry === raw.phase);
  if (phase === undefined) {
    return null;
  }
  const concluded = asObject(raw.concluded);
  return {
    kind,
    phase,
    options: parseOptions(raw.options),
    seats: Array.isArray(raw.seats) ? raw.seats.filter((seat): seat is Id => typeof seat === "string") : [],
    you: typeof raw.you === "number" ? raw.you : null,
    starter: asNumber(raw.starter, 0),
    match: asNumber(raw.match, 0),
    round: asNumber(raw.round, 0),
    series_rounds: asNumber(raw.series_rounds, 1),
    rounds: Array.isArray(raw.rounds) ? raw.rounds.map(parseRound).filter((round): round is RoundResult => round !== null) : [],
    score: asPair(raw.score, [0, 0], isNumber),
    rematch: asPair(raw.rematch, [false, false], isBoolean),
    result: parseRound(raw.result),
    concluded:
      concluded !== null && typeof concluded.reason === "string"
        ? {
            winner: typeof concluded.winner === "number" ? concluded.winner : null,
            reason: concluded.reason,
            aborted: concluded.aborted === true,
          }
        : null,
    next_round_ms: typeof raw.next_round_ms === "number" ? raw.next_round_ms : null,
    board: asObject(raw.board),
    bot: parseBot(raw.bot),
    bot_levels: parseLevels(raw.bot_levels),
    thinking: raw.thinking === true,
    settings: asObject(raw.options) ?? {},
    raw,
  };
}

export function seatedIn(view: GameView | null | undefined, userId: Id | null): boolean {
  if (view === null || view === undefined || userId === null) {
    return false;
  }
  if (view.kind === "codenames") {
    const seats = Array.isArray(view.raw.seats) ? view.raw.seats : [];
    return seats.some((seat) => asObject(seat)?.user_id === userId);
  }
  if (view.kind === "gartic" || view.kind === "petitbac") {
    const players = Array.isArray(view.raw.players) ? view.raw.players : [];
    return players.includes(userId);
  }
  return view.you !== null;
}

export function mergeGameState(previous: GameRecord | undefined, payload: GameStatePayload, now: number): Merge | null {
  const delta = asObject(payload.game)?.delta === true;
  const view = delta ? (previous?.view ?? null) : parseView(payload.game);
  if (view === null) {
    return null;
  }
  if (previous !== undefined && payload.rev <= previous.rev) {
    return { record: previous, changed: false, sync: false };
  }
  const block = asObject(asObject(payload.game)?.journal) ?? {};
  const round = asNumber(block.round, 0);
  const from = asNumber(block.from, 0);
  const entries = Array.isArray(block.entries)
    ? block.entries.map((entry) => asObject(entry)).filter((entry): entry is Record<string, unknown> => entry !== null)
    : [];
  const base = previous !== undefined && previous.journalRound === round ? previous.journal : from === 0 && !delta ? [] : null;
  let journal: Record<string, unknown>[];
  let sync = false;
  if (base === null || from > base.length) {
    journal = base ?? previous?.journal ?? [];
    sync = true;
  } else {
    journal = base.slice(0, from).concat(entries);
  }
  return {
    record: {
      sessionId: payload.session_id,
      rev: payload.rev,
      view,
      journal,
      journalRound: delta && sync && previous !== undefined ? previous.journalRound : round,
      receivedAt: delta && previous !== undefined ? previous.receivedAt : now,
    },
    changed: true,
    sync,
  };
}

export function elapsedSince(record: GameRecord, now: number): number {
  return Math.max(0, now - record.receivedAt);
}

export function countdown(ms: number | null | undefined, record: GameRecord, now: number, running: boolean): number | null {
  if (typeof ms !== "number") {
    return null;
  }
  return running ? Math.max(0, ms - elapsedSince(record, now)) : ms;
}

export function formatClock(ms: number): string {
  const safe = Math.max(0, ms);
  if (safe < 20_000) {
    const tenths = Math.floor(safe / 100);
    return `0:${String(Math.floor(tenths / 10)).padStart(2, "0")},${tenths % 10}`;
  }
  const total = Math.floor(safe / 1000);
  const hours = Math.floor(total / 3600);
  const minutes = Math.floor((total % 3600) / 60);
  const seconds = total % 60;
  const tail = `${String(seconds).padStart(2, "0")}`;
  return hours > 0 ? `${hours}:${String(minutes).padStart(2, "0")}:${tail}` : `${minutes}:${tail}`;
}

export function seriesLabel(series: Series): string {
  return series === "bo3" ? "Au meilleur des 3 manches" : series === "bo5" ? "Au meilleur des 5 manches" : "Partie unique";
}

export function scoreText(points: number): string {
  const whole = Math.floor(points / 2);
  return points % 2 === 0 ? String(whole) : `${whole},5`;
}

export function roundNumber(view: GameView): number {
  const finished = view.rounds.length;
  return view.phase === "playing" ? finished + 1 : Math.max(1, finished);
}

const ERRORS: Record<string, string> = {
  malformed: "Action non reconnue par la partie.",
  not_a_player: "Seuls les deux joueurs installés peuvent jouer.",
  not_host: "Seul l'hôte peut régler et lancer la partie.",
  wrong_phase: "Cette action n'est pas possible à ce moment de la partie.",
  not_your_turn: "Ce n'est pas votre tour.",
  illegal_move: "Coup illégal.",
  column_full: "Cette colonne est pleine.",
  invalid_options: "Ces options de partie sont refusées.",
  need_two_players: "Il faut exactement deux joueurs connectés pour lancer la partie.",
  nothing_pending: "Aucune demande en attente.",
  already_asked: "Demande déjà faite : attendez que votre adversaire joue.",
  disabled: "Cette option n'est pas activée pour cette partie.",
  too_many_premoves: "Cinq coups anticipés au plus.",
  no_claim: "Aucune nulle n'est réclamable dans cette position.",
  bot_unavailable: "Ce niveau de bot n'est pas disponible sur ce serveur.",
  invalid_words: "Mots refusés : 2 à 30 lettres chacun, sans chiffres ni balises, 100 au plus.",
  not_drawer: "Seul le dessinateur peut faire cela.",
  already_answered: "Votre réponse est déjà verrouillée.",
  canvas_full: "Le dessin a atteint sa taille maximale.",
  nothing_to_review: "Aucune erreur à réviser : toutes les réponses étaient justes.",
  invalid_bet: "Montant refusé : choisissez une mise entre le minimum et votre tapis.",
  table_full: "La table est complète : 8 places au plus, robots compris.",
  invalid_clue: "Indice refusé : un seul mot de 2 à 24 lettres, différent des mots encore cachés de la grille.",
  not_your_team: "Ce n'est pas le tour de votre équipe.",
  teams_unbalanced: "Équipes incomplètes : chaque équipe doit avoir un Maître-Espion et au moins un agent.",
  invalid_answer: "Réponse refusée : vérifiez sa longueur et son contenu.",
  invalid_categories: "Catégories refusées : 7 à 40 catégories de 2 à 32 caractères, sans doublon.",
  not_ready: "Remplissez d'abord toute votre grille.",
};

export function describeGameError(error: string): string {
  return ERRORS[error] ?? "Action refusée par la partie.";
}

const REFUSALS: Record<string, string> = {
  rate_limited: "Trop d'actions d'un coup : patientez un instant puis rejouez.",
  payload_too_large: "Action trop volumineuse : elle a été ignorée.",
  not_participant: "Vous ne participez plus à cette partie : rejoignez-la de nouveau.",
  unknown_session: "Cette partie est terminée.",
  spectator: "Les spectateurs ne peuvent pas jouer.",
  invalid: "Action non reconnue par la partie.",
};

export function describeRejection(rejection: Pick<GameRejection, "error" | "reason">): string {
  if (rejection.error !== null) {
    return describeGameError(rejection.error);
  }
  return REFUSALS[rejection.reason] ?? "Action refusée par la partie.";
}

export function holdsLiveSeat(view: GameView): boolean {
  if (view.you === null || (view.phase !== "playing" && view.phase !== "round_over")) {
    return false;
  }
  const seats = view.kind === "poker" ? view.board?.seats : null;
  const seat = Array.isArray(seats) ? asObject(seats[view.you]) : null;
  return seat === null || (typeof seat.out !== "number" && seat.left !== true);
}

const ENDINGS: Record<string, string> = {
  four_in_a_row: "quatre jetons alignés",
  board_full: "grille pleine",
  inactivity: "inactivité",
  resignation: "abandon",
  abandon: "départ de la partie",
  checkmate: "échec et mat",
  stalemate: "pat",
  agreement: "nulle d'un commun accord",
  repetition: "triple répétition",
  fivefold_repetition: "quintuple répétition",
  fifty_moves: "règle des 50 coups",
  seventy_five_moves: "règle des 75 coups",
  insufficient_material: "matériel insuffisant",
  timeout: "temps écoulé",
  timeout_vs_insufficient: "temps écoulé contre matériel insuffisant",
  aborted: "partie annulée",
  first_move_timeout: "premier coup non joué à temps",
  engine_failure: "le moteur du bot n'a pas répondu",
  assassin: "l'assassin a été révélé",
  agents: "tous les agents ont été trouvés",
  turns: "les tours sont épuisés",
  forfeit: "équipe incomplète",
};

export function endingText(reason: string): string {
  return ENDINGS[reason] ?? reason.replaceAll("_", " ");
}
