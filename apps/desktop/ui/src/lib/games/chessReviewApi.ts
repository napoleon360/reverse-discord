import { idSegment, request } from "../api";
import type { Id } from "../api";
import { parseLine, parseProgress, parseReport } from "./chessReviewView";
import type { Line, MoveClass, Progress, Report, ReviewSide } from "./chessReviewView";

export type ReviewState = { progress: Progress | null; report: Report | null };
export type ResultFacts = {
  sessionId: Id | null;
  channelId: Id | null;
  guildId: Id | null;
  seats: Id[];
  whiteSeat: number;
  botSeat: number | null;
  createdAt: number;
};
export type ReviewCard = {
  resultId: Id;
  status: Progress["status"] | null;
  white: { name: string; accuracy: number | null };
  black: { name: string; accuracy: number | null };
  opening: { eco: string; name: string } | null;
  totalPlies: number;
};
export type Exercise = {
  resultId: Id;
  ply: number;
  moveNumber: number;
  side: ReviewSide;
  fen: string;
  playedUci: string;
  playedSan: string;
  cls: MoveClass;
  lines: Line[];
  opponent: string;
  opening: string | null;
  attempts: number;
  successes: number;
  streak: number;
  mastered: boolean;
  dueAt: number;
  lastAttemptAt: number | null;
  createdAt: number;
};
export type ExerciseList = { exercises: Exercise[]; total: number; due: number; mastered: number; now: number };

function record(value: unknown): Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value) ? (value as Record<string, unknown>) : {};
}

function count(value: unknown): number {
  return typeof value === "number" && Number.isFinite(value) ? value : 0;
}

function maybeNumber(value: unknown): number | null {
  return typeof value === "number" && Number.isFinite(value) ? value : null;
}

const reviewPath = (resultId: Id): string => `/activities/results/${idSegment(resultId)}/review`;

export async function readReview(resultId: Id): Promise<ReviewState> {
  const body = record(await request<unknown>("GET", reviewPath(resultId)));
  return { progress: parseProgress(body.progress), report: parseReport(body.report) };
}

export async function launchReview(resultId: Id, profile: "quick" | "deep"): Promise<Progress | null> {
  return parseProgress(await request<unknown>("POST", reviewPath(resultId), { profile }));
}

export async function reviewStatus(resultId: Id): Promise<Progress | null> {
  return parseProgress(await request<unknown>("GET", `${reviewPath(resultId)}/status`));
}

export async function annotatedPgn(resultId: Id): Promise<string> {
  const body = record(await request<unknown>("GET", `${reviewPath(resultId)}/pgn`));
  return typeof body.pgn === "string" ? body.pgn : "";
}

export async function reviewCard(resultId: Id): Promise<ReviewCard> {
  const body = record(await request<unknown>("GET", `${reviewPath(resultId)}/card`));
  const player = (value: unknown): { name: string; accuracy: number | null } => {
    const raw = record(value);
    return { name: typeof raw.name === "string" ? raw.name : "?", accuracy: maybeNumber(raw.accuracy) };
  };
  const opening = record(body.opening);
  const progress = parseProgress({ result_id: String(resultId), status: body.status });
  return {
    resultId: typeof body.result_id === "string" ? body.result_id : String(resultId),
    status: progress?.status ?? null,
    white: player(body.white),
    black: player(body.black),
    opening: typeof opening.eco === "string" && typeof opening.name === "string" ? { eco: opening.eco, name: opening.name } : null,
    totalPlies: count(body.total_plies),
  };
}

export async function resultFacts(resultId: Id): Promise<ResultFacts | null> {
  const body = record(await request<unknown>("GET", `/activities/results/${idSegment(resultId)}`));
  const result = record(body.result);
  const summary = record(result.summary);
  if (summary.kind !== "chess" || !Array.isArray(summary.seats)) {
    return null;
  }
  const white = record(summary.record).white;
  const bot = record(summary.bot);
  return {
    sessionId: typeof result.session_id === "string" ? result.session_id : null,
    channelId: typeof result.channel_id === "string" ? result.channel_id : null,
    guildId: typeof result.guild_id === "string" ? result.guild_id : null,
    seats: summary.seats.map((seat) => String(seat)),
    whiteSeat: white === 1 ? 1 : 0,
    botSeat: typeof bot.seat === "number" ? bot.seat : null,
    createdAt: count(result.created_at),
  };
}

export async function sessionResult(sessionId: Id, match: number): Promise<Id | null> {
  const body = record(await request<unknown>("GET", `/activities/${idSegment(sessionId)}/result?match=${Math.max(0, Math.trunc(match))}`));
  return typeof body.result_id === "string" ? body.result_id : null;
}

function parseExercise(value: unknown): Exercise | null {
  const raw = record(value);
  const cls = raw.class;
  if (
    typeof raw.result_id !== "string" ||
    typeof raw.fen !== "string" ||
    typeof raw.played_uci !== "string" ||
    (cls !== "mistake" && cls !== "miss" && cls !== "blunder" && cls !== "inaccuracy")
  ) {
    return null;
  }
  const lines = (Array.isArray(raw.lines) ? raw.lines : []).map(parseLine).filter((line): line is Line => line !== null);
  if (lines.length === 0) {
    return null;
  }
  return {
    resultId: raw.result_id,
    ply: count(raw.ply),
    moveNumber: count(raw.move_number),
    side: raw.side === "black" ? "black" : "white",
    fen: raw.fen,
    playedUci: raw.played_uci,
    playedSan: typeof raw.played_san === "string" ? raw.played_san : raw.played_uci,
    cls,
    lines,
    opponent: typeof raw.opponent === "string" ? raw.opponent : "?",
    opening: typeof raw.opening === "string" ? raw.opening : null,
    attempts: count(raw.attempts),
    successes: count(raw.successes),
    streak: count(raw.streak),
    mastered: raw.mastered === true,
    dueAt: count(raw.due_at),
    lastAttemptAt: maybeNumber(raw.last_attempt_at),
    createdAt: count(raw.created_at),
  };
}

export async function listExercises(): Promise<ExerciseList> {
  const body = record(await request<unknown>("GET", "/activities/chess/exercises"));
  return {
    exercises: (Array.isArray(body.exercises) ? body.exercises : []).map(parseExercise).filter((entry): entry is Exercise => entry !== null),
    total: count(body.total),
    due: count(body.due),
    mastered: count(body.mastered),
    now: count(body.now),
  };
}

const exercisePath = (resultId: Id, ply: number): string => `/activities/chess/exercises/${idSegment(resultId)}/${Math.trunc(ply)}`;

export async function recordAttempt(resultId: Id, ply: number, solved: boolean, hinted: boolean): Promise<Exercise | null> {
  return parseExercise(await request<unknown>("POST", `${exercisePath(resultId, ply)}/attempts`, { solved, hinted }));
}

export async function dismissExercise(resultId: Id, ply: number): Promise<void> {
  await request<unknown>("DELETE", exercisePath(resultId, ply));
}
