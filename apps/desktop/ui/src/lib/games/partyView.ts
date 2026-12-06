import type { Id } from "../api";
import type { Point, StrokeOp, Tool } from "../whiteboardModel";

export type SketchStage = "choosing" | "drawing" | "recap";
export type TriviaStage = "question" | "reveal" | "standings";
export type QuizSource = "bank" | "import" | "review";

export type SketchRank = { userId: Id; score: number; found: number; drawn: number; rank: number };

export type SketchTurn = {
  number: number;
  round: number;
  stage: SketchStage;
  drawer: Id;
  choices: string[];
  word: string | null;
  mask: (string | null)[];
  deadlineMs: number | null;
  totalMs: number | null;
  found: { userId: Id; points: number }[];
  youFound: boolean;
  guessers: number;
  background: string;
  points: number;
  items: number;
  votes: { up: number; down: number };
  yourVote: boolean | null;
  drawerPoints: number | null;
  ended: string | null;
  drawerPresent: boolean;
};

export type SketchPack = { id: string; name: string; size: number };

export type SketchBoard = {
  solo: boolean;
  round: number;
  rounds: number;
  order: Id[];
  ranking: SketchRank[];
  turn: SketchTurn | null;
  packs: SketchPack[];
  custom: string[];
  words: { word: string; drawer: Id }[];
  pointsMax: number;
  guessMax: number;
  customMax: number;
  customChars: number;
};

export type SketchOptions = {
  rounds: number;
  draw_s: number;
  hints: number;
  pack: string;
  custom_only: boolean;
  solo_s: number;
  announce: boolean;
  gallery: boolean;
  customWords: number;
};

export type FeedEntry =
  | { kind: "chat"; userId: Id; text: string }
  | { kind: "close"; userId: Id; text: string }
  | { kind: "finders"; userId: Id; text: string }
  | { kind: "found"; userId: Id; points: number };

export type TriviaRank = {
  userId: Id;
  score: number;
  correct: number;
  answered: number;
  streak: number;
  bestStreak: number;
  gain: number;
  bonus: number;
  lastCorrect: boolean;
  rank: number;
};

export type TriviaReveal = { answer: number; counts: number[]; explanation: string; source: string };

export type TriviaQuestion = {
  id: string;
  number: number;
  total: number;
  text: string;
  category: string | null;
  choices: string[];
  yourChoice: number | null;
  answered: number;
  players: number;
  reveal: TriviaReveal | null;
};

export type TriviaCategory = { id: string; name: string; size: number };

export type TriviaBoard = {
  solo: boolean;
  stage: TriviaStage;
  source: QuizSource;
  title: string | null;
  question: TriviaQuestion | null;
  deadlineMs: number | null;
  limitMs: number;
  ranking: TriviaRank[];
  categories: TriviaCategory[];
  review: { enabled: boolean; count: number };
  importBytes: number;
  importQuestions: number;
};

export type TriviaOptions = {
  categories: string[];
  count: number;
  answer_s: number;
  source: "bank" | "import";
  announce: boolean;
  review: boolean;
  imported: { title: string; count: number } | null;
};

export const SKETCH_ROUNDS: readonly number[] = [2, 3, 4, 5];
export const SKETCH_DRAW: readonly number[] = [60, 75, 90];
export const SKETCH_HINTS: readonly number[] = [0, 1, 2, 3];
export const SKETCH_SOLO: ReadonlyArray<{ value: number; label: string }> = [
  { value: 60, label: "60 s" },
  { value: 90, label: "90 s" },
  { value: 0, label: "Sans limite" },
];
export const TRIVIA_COUNTS: readonly number[] = [5, 10, 15, 20];
export const TRIVIA_TIMES: readonly number[] = [15, 20];
export const CHOICE_LETTERS: readonly string[] = ["A", "B", "C", "D"];
export const GALLERY_MAX = 8;
export const SKETCH_FLUSH_MS = 60;
export const SKETCH_OPS_PER_ACTION = 24;
export const SKETCH_BYTES_PER_ACTION = 14_000;
export const SKETCH_BACKGROUNDS: readonly string[] = ["#ffffff", "#fef3c7", "#dbeafe", "#dcfce7", "#fce7f3", "#1e293b"];

function asObject(value: unknown): Record<string, unknown> | null {
  return typeof value === "object" && value !== null && !Array.isArray(value) ? (value as Record<string, unknown>) : null;
}

function num(value: unknown, fallback = 0): number {
  return typeof value === "number" && Number.isFinite(value) ? value : fallback;
}

function str(value: unknown): string | null {
  return typeof value === "string" ? value : null;
}

function list(value: unknown): Record<string, unknown>[] {
  return (Array.isArray(value) ? value : []).map(asObject).filter((entry): entry is Record<string, unknown> => entry !== null);
}

function texts(value: unknown): string[] {
  return (Array.isArray(value) ? value : []).filter((entry): entry is string => typeof entry === "string");
}

function stage<T extends string>(value: unknown, known: readonly T[], fallback: T): T {
  return known.find((entry) => entry === value) ?? fallback;
}

function parseTurn(value: unknown): SketchTurn | null {
  const raw = asObject(value);
  const drawer = str(raw?.drawer);
  if (raw === null || drawer === null) {
    return null;
  }
  const votes = asObject(raw.votes) ?? {};
  return {
    number: num(raw.number),
    round: num(raw.round),
    stage: stage(raw.stage, ["choosing", "drawing", "recap"] as const, "choosing"),
    drawer,
    choices: texts(raw.choices),
    word: str(raw.word),
    mask: (Array.isArray(raw.mask) ? raw.mask : []).map((cell) => (typeof cell === "string" ? cell : null)),
    deadlineMs: typeof raw.deadline_ms === "number" ? raw.deadline_ms : null,
    totalMs: typeof raw.total_ms === "number" ? raw.total_ms : null,
    found: list(raw.found)
      .filter((entry) => typeof entry.user_id === "string")
      .map((entry) => ({ userId: String(entry.user_id), points: num(entry.points) })),
    youFound: raw.you_found === true,
    guessers: num(raw.guessers),
    background: str(raw.background) ?? "#ffffff",
    points: num(raw.points),
    items: num(raw.items),
    votes: { up: num(votes.up), down: num(votes.down) },
    yourVote: typeof raw.your_vote === "boolean" ? raw.your_vote : null,
    drawerPoints: typeof raw.drawer_points === "number" ? raw.drawer_points : null,
    ended: str(raw.ended),
    drawerPresent: raw.drawer_present !== false,
  };
}

export function parseSketchBoard(value: unknown): SketchBoard | null {
  const raw = asObject(value);
  if (raw === null) {
    return null;
  }
  const limits = asObject(raw.limits) ?? {};
  return {
    solo: raw.solo === true,
    round: num(raw.round),
    rounds: num(raw.rounds, 3),
    order: texts(raw.order),
    ranking: list(raw.ranking)
      .filter((entry) => typeof entry.user_id === "string")
      .map((entry) => ({
        userId: String(entry.user_id),
        score: num(entry.score),
        found: num(entry.found),
        drawn: num(entry.drawn),
        rank: num(entry.rank, 1),
      })),
    turn: parseTurn(raw.turn),
    packs: list(raw.packs)
      .filter((entry) => typeof entry.id === "string" && typeof entry.name === "string")
      .map((entry) => ({ id: String(entry.id), name: String(entry.name), size: num(entry.size) })),
    custom: texts(raw.custom),
    words: list(raw.words)
      .filter((entry) => typeof entry.word === "string" && typeof entry.drawer === "string")
      .map((entry) => ({ word: String(entry.word), drawer: String(entry.drawer) })),
    pointsMax: num(limits.points, 30_000),
    guessMax: num(limits.guess, 100),
    customMax: num(limits.custom_words, 100),
    customChars: num(limits.custom_chars, 30),
  };
}

export function parseSketchOptions(value: Record<string, unknown>): SketchOptions {
  return {
    rounds: num(value.rounds, 3),
    draw_s: num(value.draw_s, 75),
    hints: num(value.hints, 2),
    pack: str(value.pack) ?? "general",
    custom_only: value.custom_only === true,
    solo_s: num(value.solo_s, 90),
    announce: value.announce !== false,
    gallery: value.gallery !== false,
    customWords: num(value.custom_words),
  };
}

export function sketchOptionsPayload(options: SketchOptions, patch: Partial<SketchOptions> = {}): Record<string, unknown> {
  const merged = { ...options, ...patch };
  return {
    rounds: merged.rounds,
    draw_s: merged.draw_s,
    hints: merged.hints,
    pack: merged.pack,
    custom_only: merged.custom_only,
    solo_s: merged.solo_s,
    announce: merged.announce,
    gallery: merged.gallery,
  };
}

export function maskText(mask: (string | null)[]): string {
  return mask.map((cell) => (cell === null ? "_" : cell === " " ? " " : cell)).join(" ");
}

export function maskLetters(mask: (string | null)[]): number {
  return mask.filter((cell) => cell === null || /\p{L}/u.test(cell)).length;
}

export function hintLetters(mask: (string | null)[]): string[] {
  return mask.flatMap((cell, index) => (cell !== null && /\p{L}/u.test(cell) ? [`${cell} en position ${index + 1}`] : []));
}

export function freshHints(before: (string | null)[], after: (string | null)[]): string[] {
  if (before.length !== after.length) {
    return [];
  }
  return after.flatMap((cell, index) =>
    cell !== null && before[index] === null && /\p{L}/u.test(cell) ? [`${cell} en position ${index + 1}`] : [],
  );
}

export function feedOf(journal: Record<string, unknown>[]): FeedEntry[] {
  const feed: FeedEntry[] = [];
  for (const entry of journal) {
    const user = str(entry.user);
    if (user === null) {
      continue;
    }
    const text = str(entry.text);
    if ((entry.t === "chat" || entry.t === "close" || entry.t === "finders") && text !== null) {
      feed.push({ kind: entry.t, userId: user, text });
    } else if (entry.t === "found") {
      feed.push({ kind: "found", userId: user, points: num(entry.points) });
    }
  }
  return feed;
}

const STROKE_TOOLS: readonly Tool[] = ["pen", "highlighter", "eraser"];

function readPoints(value: unknown): Point[] {
  return (Array.isArray(value) ? value : [])
    .filter((point): point is [number, number] => Array.isArray(point) && point.length === 2 && typeof point[0] === "number" && typeof point[1] === "number")
    .map((point) => [point[0], point[1]]);
}

export class SketchInk {
  strokes = new Map<string, StrokeOp>();
  order: string[] = [];
  hidden = new Set<string>();
  background = "#ffffff";
  consumed = 0;
  round = -1;

  reset(round: number): void {
    this.strokes.clear();
    this.order = [];
    this.hidden.clear();
    this.background = "#ffffff";
    this.consumed = 0;
    this.round = round;
  }

  sync(journal: Record<string, unknown>[], round: number): boolean {
    if (round !== this.round || journal.length < this.consumed) {
      this.reset(round);
    }
    if (journal.length === this.consumed) {
      return false;
    }
    for (const entry of journal.slice(this.consumed)) {
      const op = entry.t === "op" ? asObject(entry.op) : null;
      if (op !== null) {
        this.apply(op);
      }
    }
    this.consumed = journal.length;
    return true;
  }

  apply(op: Record<string, unknown>): void {
    const id = str(op.id);
    if (op.kind === "background" && typeof op.color === "string") {
      this.background = op.color;
    } else if (op.kind === "clear") {
      for (const key of this.order) {
        this.hidden.add(key);
      }
    } else if (op.kind === "remove" && id !== null) {
      this.hidden.add(id);
    } else if (op.kind === "restore" && id !== null) {
      this.hidden.delete(id);
    } else if (op.kind === "stroke" && id !== null) {
      const points = readPoints(op.points);
      const known = this.strokes.get(id);
      if (known !== undefined) {
        known.points.push(...points);
        known.done = op.done === true;
        return;
      }
      const tool = STROKE_TOOLS.find((entry) => entry === op.tool) ?? "pen";
      this.strokes.set(id, {
        kind: "stroke",
        id,
        tool,
        color: str(op.color) ?? "#000000",
        width: num(op.width, 4),
        points,
        done: op.done === true,
      });
      this.order.push(id);
    }
  }

  visible(): StrokeOp[] {
    return this.order
      .filter((id) => !this.hidden.has(id))
      .map((id) => this.strokes.get(id))
      .filter((op): op is StrokeOp => op !== undefined);
  }

  pointsOf(id: string): number {
    return this.strokes.get(id)?.points.length ?? 0;
  }
}

export function chunkStroke(base: Omit<StrokeOp, "points" | "done">, points: Point[], done: boolean, perOp = 256): StrokeOp[] {
  if (points.length === 0) {
    return done ? [{ ...base, points: [], done: true }] : [];
  }
  const chunks: StrokeOp[] = [];
  for (let start = 0; start < points.length; start += perOp) {
    const slice = points.slice(start, start + perOp);
    chunks.push({ ...base, points: slice, done: done && start + perOp >= points.length });
  }
  return chunks;
}

export function packOps(ops: Record<string, unknown>[], maxOps = SKETCH_OPS_PER_ACTION, maxBytes = SKETCH_BYTES_PER_ACTION): Record<string, unknown>[][] {
  const batches: Record<string, unknown>[][] = [];
  let current: Record<string, unknown>[] = [];
  let bytes = 0;
  for (const op of ops) {
    const size = JSON.stringify(op).length + 1;
    if (current.length > 0 && (current.length >= maxOps || bytes + size > maxBytes)) {
      batches.push(current);
      current = [];
      bytes = 0;
    }
    current.push(op);
    bytes += size;
  }
  if (current.length > 0) {
    batches.push(current);
  }
  return batches;
}

function parseRank(entry: Record<string, unknown>): TriviaRank {
  return {
    userId: String(entry.user_id),
    score: num(entry.score),
    correct: num(entry.correct),
    answered: num(entry.answered),
    streak: num(entry.streak),
    bestStreak: num(entry.best_streak),
    gain: num(entry.gain),
    bonus: num(entry.bonus),
    lastCorrect: entry.last_correct === true,
    rank: num(entry.rank, 1),
  };
}

function parseQuestion(value: unknown): TriviaQuestion | null {
  const raw = asObject(value);
  if (raw === null || typeof raw.text !== "string") {
    return null;
  }
  const reveal = asObject(raw.reveal);
  const category = asObject(raw.category);
  return {
    id: str(raw.id) ?? "",
    number: num(raw.number, 1),
    total: num(raw.total, 1),
    text: raw.text,
    category: str(category?.name),
    choices: texts(raw.choices),
    yourChoice: typeof raw.your_choice === "number" ? raw.your_choice : null,
    answered: num(raw.answered),
    players: num(raw.players),
    reveal:
      reveal === null
        ? null
        : {
            answer: num(reveal.answer),
            counts: (Array.isArray(reveal.counts) ? reveal.counts : []).map((count) => num(count)),
            explanation: str(reveal.explanation) ?? "",
            source: str(reveal.source) ?? "",
          },
  };
}

export function parseTriviaBoard(value: unknown): TriviaBoard | null {
  const raw = asObject(value);
  if (raw === null) {
    return null;
  }
  const review = asObject(raw.review) ?? {};
  const limits = asObject(raw.limits) ?? {};
  return {
    solo: raw.solo === true,
    stage: stage(raw.stage, ["question", "reveal", "standings"] as const, "question"),
    source: stage(raw.source, ["bank", "import", "review"] as const, "bank"),
    title: str(raw.title),
    question: parseQuestion(raw.question),
    deadlineMs: typeof raw.deadline_ms === "number" ? raw.deadline_ms : null,
    limitMs: num(raw.limit_ms, 20_000),
    ranking: list(raw.ranking)
      .filter((entry) => typeof entry.user_id === "string")
      .map(parseRank),
    categories: list(raw.categories)
      .filter((entry) => typeof entry.id === "string" && typeof entry.name === "string")
      .map((entry) => ({ id: String(entry.id), name: String(entry.name), size: num(entry.size) })),
    review: { enabled: review.enabled !== false, count: num(review.count) },
    importBytes: num(limits.import_bytes, 262_144),
    importQuestions: num(limits.import_questions, 50),
  };
}

export function parseTriviaOptions(value: Record<string, unknown>): TriviaOptions {
  const imported = asObject(value.import);
  return {
    categories: texts(value.categories),
    count: num(value.count, 10),
    answer_s: num(value.answer_s, 20),
    source: value.source === "import" ? "import" : "bank",
    announce: value.announce !== false,
    review: value.review !== false,
    imported:
      imported !== null && typeof imported.title === "string" ? { title: imported.title, count: num(imported.count) } : null,
  };
}

export function triviaOptionsPayload(options: TriviaOptions, patch: Partial<TriviaOptions> = {}): Record<string, unknown> {
  const merged = { ...options, ...patch };
  return {
    categories: merged.categories,
    count: merged.count,
    answer_s: merged.answer_s,
    source: merged.source,
    announce: merged.announce,
    review: merged.review,
  };
}

export function choiceFromKey(key: string): number | null {
  const index = ["1", "2", "3", "4"].indexOf(key);
  if (index >= 0) {
    return index;
  }
  const letter = CHOICE_LETTERS.indexOf(key.toUpperCase());
  return letter >= 0 ? letter : null;
}

export function successRate(correct: number, total: number): string {
  if (total <= 0) {
    return "0 %";
  }
  return `${Math.round((correct / total) * 100)} %`;
}

export function shareOf(count: number, total: number): number {
  return total <= 0 ? 0 : Math.round((count / total) * 100);
}

export const QUIZ_TEMPLATE = `${JSON.stringify(
  {
    title: "Mon quiz",
    questions: [
      {
        question: "Quelle est la capitale de l'Italie ?",
        choices: ["Rome", "Milan", "Naples", "Turin"],
        answer: 0,
        explanation: "Rome est la capitale de l'Italie depuis 1871.",
        source: "Wikipédia, article « Rome »",
        category: "Géographie",
      },
    ],
  },
  null,
  2,
)}\n`;

const IMPORT_PROBLEMS: Record<string, string> = {
  too_large: "Fichier trop volumineux : 256 Kio au plus.",
  utf8: "Le fichier doit être encodé en UTF-8.",
  json: "Ce n'est pas un JSON valide : vérifiez les virgules, les guillemets et les accolades.",
  schema: "Structure inattendue : suivez le modèle (champs title et questions, rien d'autre).",
  count: "Le quiz doit contenir de 1 à 50 questions.",
  choices: "Il faut exactement 4 choix.",
  duplicate_choice: "Deux choix sont identiques.",
  answer: "La réponse doit être un nombre de 0 à 3 (position du bon choix).",
  html: "Les balises HTML sont refusées : texte brut uniquement.",
  control: "Caractère de contrôle interdit.",
  empty: "Un texte obligatoire est vide.",
  too_long: "Un texte dépasse la longueur permise (question 200, choix 80, explication 300, source 200, titre 80, catégorie 40 caractères).",
};

export function describeImportProblem(message: string): string {
  const [code, at] = message.split("@");
  const text = IMPORT_PROBLEMS[code ?? ""] ?? "Quiz refusé par le serveur.";
  const number = at === undefined ? NaN : Number(at);
  return Number.isInteger(number) && number > 0 ? `Question ${number} : ${text}` : text;
}

export function ordinal(rank: number): string {
  return rank === 1 ? "1er" : `${rank}e`;
}

export function dataUrlBlob(url: string): Blob | null {
  const match = /^data:([^;,]+);base64,(.*)$/.exec(url);
  if (match === null) {
    return null;
  }
  try {
    const binary = atob(match[2]);
    const bytes = new Uint8Array(binary.length);
    for (let index = 0; index < binary.length; index += 1) {
      bytes[index] = binary.charCodeAt(index);
    }
    return new Blob([bytes], { type: match[1] });
  } catch {
    return null;
  }
}

export type GalleryItem = { turn: number; word: string; drawer: Id; url: string; at: number };

export function galleryKey(sessionId: Id): string {
  return `rcord.sketch.gallery.${sessionId}`;
}

export function readGallery(raw: string | null): GalleryItem[] {
  if (raw === null) {
    return [];
  }
  try {
    const parsed: unknown = JSON.parse(raw);
    return list(parsed)
      .filter((entry) => typeof entry.url === "string" && entry.url.startsWith("data:image/png;base64,") && typeof entry.word === "string")
      .map((entry) => ({
        turn: num(entry.turn),
        word: String(entry.word),
        drawer: str(entry.drawer) ?? "",
        url: String(entry.url),
        at: num(entry.at),
      }))
      .slice(-GALLERY_MAX);
  } catch {
    return [];
  }
}

export function addToGallery(items: GalleryItem[], item: GalleryItem): GalleryItem[] {
  return [...items.filter((entry) => entry.turn !== item.turn || entry.at === item.at), item].slice(-GALLERY_MAX);
}

export function sketchFileName(word: string, at: Date): string {
  const safe = word
    .normalize("NFD")
    .replace(/\p{M}/gu, "")
    .replace(/[^A-Za-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .toLowerCase();
  const stamp = `${at.getFullYear()}${String(at.getMonth() + 1).padStart(2, "0")}${String(at.getDate()).padStart(2, "0")}`;
  return `rcord-dessin-${safe === "" ? "sans-titre" : safe}-${stamp}.png`;
}
