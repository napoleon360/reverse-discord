import type { Id } from "../api";
import type { Team } from "./codenamesView";

export type RecordLine = { userId: Id; score: number; previous: number | null; server: boolean };

export type CodenamesResult = {
  kind: "codenames";
  mode: "versus" | "coop";
  winner: Team | null;
  reason: string | null;
  teams: Record<Team, Id[]>;
  spymasters: Record<Team, Id | null>;
  remaining: Record<Team, number> | null;
  clues: number;
  turns: number;
};

export type ExcerptStroke = { color: string; width: number; tool: "pen" | "highlighter" | "eraser"; path: string };

export type ExcerptPage =
  | { task: "write"; author: Id | null; text: string; blank: boolean }
  | { task: "draw"; author: Id | null; background: string; blank: boolean; strokes: ExcerptStroke[] };

export type GarticResult = {
  kind: "gartic";
  solo: boolean;
  players: Id[];
  notebooks: number;
  steps: number;
  notebook: { owner: Id | null; pages: ExcerptPage[] } | null;
};

export type PetitBacResult = {
  kind: "petitbac";
  solo: boolean;
  rounds: number;
  letters: string[];
  ranking: { userId: Id; score: number; rank: number }[];
};

export type PartyResult = CodenamesResult | GarticResult | PetitBacResult;

const COLOR = /^#[0-9a-f]{6}$/i;
const INK = "#0f172a";
const PAPER = "#f8fafc";

function asObject(value: unknown): Record<string, unknown> | null {
  return typeof value === "object" && value !== null && !Array.isArray(value) ? (value as Record<string, unknown>) : null;
}

function asNumber(value: unknown, fallback: number): number {
  return typeof value === "number" && Number.isFinite(value) ? value : fallback;
}

function asId(value: unknown): Id | null {
  return typeof value === "string" && value !== "" ? value : null;
}

function ids(value: unknown): Id[] {
  return Array.isArray(value) ? value.filter((entry): entry is Id => typeof entry === "string") : [];
}

function team(value: unknown): Team | null {
  return value === "red" || value === "blue" ? value : null;
}

export function parseRecords(value: unknown): RecordLine[] {
  if (!Array.isArray(value)) {
    return [];
  }
  return value
    .map((entry) => asObject(entry))
    .filter((entry): entry is Record<string, unknown> => entry !== null && typeof entry.user_id === "string")
    .map((entry) => ({
      userId: String(entry.user_id),
      score: asNumber(entry.score, 0),
      previous: typeof entry.previous === "number" ? entry.previous : null,
      server: entry.server === true,
    }));
}

export function safeColor(value: unknown, fallback: string): string {
  return typeof value === "string" && COLOR.test(value) ? value : fallback;
}

export function strokePath(flat: unknown, grid: number): string {
  if (!Array.isArray(flat) || flat.length < 2) {
    return "";
  }
  const parts: string[] = [];
  for (let index = 0; index + 1 < flat.length; index += 2) {
    const x = flat[index];
    const y = flat[index + 1];
    if (typeof x !== "number" || typeof y !== "number" || !Number.isFinite(x) || !Number.isFinite(y)) {
      continue;
    }
    parts.push(`${parts.length === 0 ? "M" : "L"}${Math.round(x * grid)} ${Math.round(y * grid)}`);
  }
  if (parts.length === 1) {
    parts.push(parts[0]?.replace("M", "L") ?? "");
  }
  return parts.join(" ");
}

function parseStroke(value: unknown, grid: number): ExcerptStroke | null {
  const raw = asObject(value);
  if (raw === null) {
    return null;
  }
  const path = strokePath(raw.p, grid);
  if (path === "") {
    return null;
  }
  const tool = raw.t === "highlighter" || raw.t === "eraser" ? raw.t : "pen";
  return { color: safeColor(raw.c, INK), width: Math.min(40, Math.max(1, asNumber(raw.w, 6))), tool, path };
}

function parsePage(value: unknown, grid: number): ExcerptPage | null {
  const raw = asObject(value);
  if (raw === null) {
    return null;
  }
  const author = asId(raw.author);
  const blank = raw.blank === true;
  if (raw.task === "draw") {
    const strokes = (Array.isArray(raw.strokes) ? raw.strokes : []).map((stroke) => parseStroke(stroke, grid)).filter((stroke): stroke is ExcerptStroke => stroke !== null);
    return { task: "draw", author, background: safeColor(raw.background, PAPER), blank: blank || strokes.length === 0, strokes };
  }
  return { task: "write", author, text: typeof raw.text === "string" ? raw.text : "", blank };
}

export function parseNotebook(value: unknown): GarticResult["notebook"] {
  const raw = asObject(value);
  if (raw === null || !Array.isArray(raw.pages)) {
    return null;
  }
  const grid = Math.max(1, asNumber(raw.grid, 1));
  const pages = raw.pages.map((page) => parsePage(page, grid)).filter((page): page is ExcerptPage => page !== null);
  return pages.length === 0 ? null : { owner: asId(raw.owner), pages };
}

export function strokeStyle(stroke: ExcerptStroke, background: string): { color: string; width: number; opacity: number } {
  if (stroke.tool === "eraser") {
    return { color: background, width: stroke.width * 4, opacity: 1 };
  }
  if (stroke.tool === "highlighter") {
    return { color: stroke.color, width: stroke.width * 3, opacity: 0.35 };
  }
  return { color: stroke.color, width: stroke.width, opacity: 1 };
}

export function parsePartyResult(raw: Record<string, unknown>): PartyResult | null {
  if (raw.kind === "codenames") {
    const teams = asObject(raw.teams) ?? {};
    const spymasters = asObject(raw.spymasters) ?? {};
    const remaining = asObject(raw.remaining);
    return {
      kind: "codenames",
      mode: raw.mode === "coop" ? "coop" : "versus",
      winner: team(raw.winner),
      reason: typeof raw.reason === "string" ? raw.reason : null,
      teams: { red: ids(teams.red), blue: ids(teams.blue) },
      spymasters: { red: asId(spymasters.red), blue: asId(spymasters.blue) },
      remaining: remaining === null ? null : { red: asNumber(remaining.red, 0), blue: asNumber(remaining.blue, 0) },
      clues: asNumber(raw.clues, 0),
      turns: asNumber(raw.turns, 0),
    };
  }
  if (raw.kind === "gartic") {
    return {
      kind: "gartic",
      solo: raw.solo === true,
      players: ids(raw.players),
      notebooks: asNumber(raw.notebooks, 0),
      steps: asNumber(raw.steps, 0),
      notebook: parseNotebook(raw.notebook),
    };
  }
  if (raw.kind === "petitbac") {
    const rows = (Array.isArray(raw.ranking) ? raw.ranking : [])
      .map((entry) => asObject(entry))
      .filter((entry): entry is Record<string, unknown> => entry !== null && typeof entry.user_id === "string")
      .map((entry) => ({ userId: String(entry.user_id), score: asNumber(entry.score, 0) }));
    return {
      kind: "petitbac",
      solo: raw.solo === true,
      rounds: asNumber(raw.rounds, 0),
      letters: Array.isArray(raw.letters) ? raw.letters.filter((letter): letter is string => typeof letter === "string") : [],
      ranking: rows.map((row) => ({ ...row, rank: rows.findIndex((other) => other.score === row.score) + 1 })),
    };
  }
  return null;
}

export function partyLabel(result: PartyResult): string {
  if (result.kind === "codenames") {
    return `Mots Codés · ${result.mode === "coop" ? "coopération" : "équipes"}`;
  }
  if (result.kind === "gartic") {
    return `Téléphone Arabe Dessiné · ${result.notebooks} carnet${result.notebooks > 1 ? "s" : ""} · ${result.steps} étape${result.steps > 1 ? "s" : ""}`;
  }
  const letters = result.letters.length === 0 ? "" : ` · ${result.letters.join(", ")}`;
  return `Petit Bac · ${result.rounds} manche${result.rounds > 1 ? "s" : ""}${letters}`;
}

export function recordLine(record: RecordLine, name: string, unit: string): string {
  const previous = record.previous === null ? "premier record" : `ancien record ${record.previous}`;
  return `${record.server ? "Record du serveur" : "Record personnel"} : ${name}, ${record.score} ${unit} (${previous})`;
}
