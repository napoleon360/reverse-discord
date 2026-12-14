export type ReviewSide = "white" | "black";
export type MoveClass =
  | "book"
  | "brilliant"
  | "great"
  | "best"
  | "excellent"
  | "good"
  | "inaccuracy"
  | "mistake"
  | "miss"
  | "blunder";
export type ReviewPhase = "opening" | "middlegame" | "endgame";
export type Eval = { cp?: number; mate?: number; mated?: ReviewSide };
export type Line = { eval: Eval; uci: string[]; san: string[] };
export type Motif = { kind: string; squares: string[] };
export type ReviewPly = {
  ply: number;
  moveNumber: number;
  side: ReviewSide;
  san: string;
  uci: string;
  fen: string;
  material: number;
  phase: ReviewPhase;
  book: boolean;
  clockMs: number | null;
  eval: Eval | null;
  win: number | null;
  cls: MoveClass | null;
  accuracy: number | null;
  winLoss: number | null;
  best: Line | null;
  alternatives: Line[];
  motifs: Motif[];
  explanation: string | null;
};
export type PhaseScore = { phase: ReviewPhase; moves: number; accuracy: number | null };
export type Performance = { elo: number; label: string; confidence: "low" | "medium" | "high" };
export type ReviewPlayer = {
  side: ReviewSide;
  name: string;
  accuracy: number | null;
  acpl: number | null;
  performance: Performance | null;
  classes: Record<MoveClass, number>;
  phases: PhaseScore[];
};
export type KeyMoment = { ply: number; kind: string; swing: number; title: string; text: string };
export type Opening = { eco: string; name: string; ply: number; bookPlies: number };
export type Report = {
  engine: string | null;
  depth: number | null;
  startFen: string;
  result: string;
  termination: string | null;
  totalPlies: number;
  analyzedPlies: number;
  truncated: boolean;
  opening: Opening | null;
  white: ReviewPlayer;
  black: ReviewPlayer;
  keyMoments: KeyMoment[];
  plies: ReviewPly[];
};
export type Progress = {
  resultId: string;
  status: "queued" | "running" | "ready" | "failed" | "engine_unavailable";
  profile: "quick" | "deep";
  depth: number;
  analyzedPlies: number;
  totalPlies: number;
  error: string | null;
};
export type ClassGlyph = "star" | "thumb" | "check" | "book" | "cross";
export type ClassMeta = { mark: string | null; glyph: ClassGlyph | null; label: string; plural: string };
export type ReviewKey = "first" | "prev" | "next" | "last" | "play" | "flip";
export type Verdict = "best" | "good" | "wrong";
export type ArrowPrefs = { best: boolean; played: boolean; threat: boolean };
export type Retry = { ply: number; hint: 0 | 1 | 2; attempts: number; solved: boolean; verdict: Verdict | null; tried: string | null };

export const START_FEN = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
export const WIN_SLOPE = 0.00368208;
export const GOOD_LOSS = 2;
export const CHESS_EXERCISE_STREAK = 4;
export const CLASS_ORDER: readonly MoveClass[] = [
  "brilliant",
  "great",
  "best",
  "excellent",
  "good",
  "book",
  "inaccuracy",
  "mistake",
  "miss",
  "blunder",
];
export const RETRY_CLASSES: readonly MoveClass[] = ["inaccuracy", "mistake", "miss", "blunder"];
export const CLASS_META: Readonly<Record<MoveClass, ClassMeta>> = {
  brilliant: { mark: "!!", glyph: null, label: "Coup brillant", plural: "Brillants" },
  great: { mark: "!", glyph: null, label: "Très bon coup", plural: "Très bons coups" },
  best: { mark: null, glyph: "star", label: "Meilleur coup", plural: "Meilleurs coups" },
  excellent: { mark: null, glyph: "thumb", label: "Excellent", plural: "Excellents" },
  good: { mark: null, glyph: "check", label: "Bon coup", plural: "Bons coups" },
  book: { mark: null, glyph: "book", label: "Théorie", plural: "Théorie" },
  inaccuracy: { mark: "?!", glyph: null, label: "Imprécision", plural: "Imprécisions" },
  mistake: { mark: "?", glyph: null, label: "Erreur", plural: "Erreurs" },
  miss: { mark: null, glyph: "cross", label: "Occasion manquée", plural: "Occasions manquées" },
  blunder: { mark: "??", glyph: null, label: "Gaffe", plural: "Gaffes" },
};
export const PHASE_LABELS: Readonly<Record<ReviewPhase, string>> = {
  opening: "Ouverture",
  middlegame: "Milieu de jeu",
  endgame: "Finale",
};
export const CONFIDENCE_LABELS: Readonly<Record<Performance["confidence"], string>> = {
  low: "confiance faible",
  medium: "confiance moyenne",
  high: "confiance élevée",
};
export const MOTIF_LABELS: Readonly<Record<string, string>> = {
  fork: "Fourchette",
  pin: "Clouage",
  skewer: "Enfilade",
  discovered_attack: "Attaque à la découverte",
  hanging_piece: "Pièce en prise",
  forced_mate: "Mat forcé",
  missed_mate: "Mat manqué",
  material_gain: "Gain de matériel",
  promotion: "Promotion",
  king_safety: "Sécurité du roi",
  castling: "Roque",
  sacrifice: "Sacrifice",
};

const CLASS_SET = new Set<string>(CLASS_ORDER);
const NUMBER = new Intl.NumberFormat("fr-FR", { minimumFractionDigits: 1, maximumFractionDigits: 1 });
const FRENCH_LETTERS: Record<string, string> = { K: "R", Q: "D", R: "T", B: "F", N: "C" };

function asObject(value: unknown): Record<string, unknown> | null {
  return typeof value === "object" && value !== null && !Array.isArray(value) ? (value as Record<string, unknown>) : null;
}

function asNumber(value: unknown): number | null {
  return typeof value === "number" && Number.isFinite(value) ? value : null;
}

function asText(value: unknown): string | null {
  return typeof value === "string" ? value : null;
}

function asSide(value: unknown): ReviewSide {
  return value === "black" ? "black" : "white";
}

function asClass(value: unknown): MoveClass | null {
  return typeof value === "string" && CLASS_SET.has(value) ? (value as MoveClass) : null;
}

function asPhase(value: unknown): ReviewPhase {
  return value === "middlegame" || value === "endgame" ? value : "opening";
}

export function parseEval(value: unknown): Eval | null {
  const raw = asObject(value);
  if (raw === null) {
    return null;
  }
  const cp = asNumber(raw.cp);
  const mate = asNumber(raw.mate);
  if (cp !== null) {
    return { cp };
  }
  if (mate !== null) {
    return { mate };
  }
  if (raw.mated === "white" || raw.mated === "black") {
    return { mated: raw.mated };
  }
  return null;
}

export function parseLine(value: unknown): Line | null {
  const raw = asObject(value);
  const evaluation = parseEval(raw?.eval);
  if (raw === null || evaluation === null || !Array.isArray(raw.uci) || !Array.isArray(raw.san)) {
    return null;
  }
  const uci = raw.uci.filter((entry): entry is string => typeof entry === "string" && /^[a-h][1-8][a-h][1-8][qrbn]?$/.test(entry));
  const san = raw.san.filter((entry): entry is string => typeof entry === "string");
  return uci.length === 0 ? null : { eval: evaluation, uci, san: san.slice(0, uci.length) };
}

function parseCounts(value: unknown): Record<MoveClass, number> {
  const raw = asObject(value) ?? {};
  const counts = {} as Record<MoveClass, number>;
  for (const cls of CLASS_ORDER) {
    counts[cls] = asNumber(raw[cls]) ?? 0;
  }
  return counts;
}

function parsePlayer(value: unknown, side: ReviewSide): ReviewPlayer {
  const raw = asObject(value) ?? {};
  const performance = asObject(raw.performance);
  const confidence = performance?.confidence;
  return {
    side,
    name: asText(raw.name) ?? (side === "white" ? "Blancs" : "Noirs"),
    accuracy: asNumber(raw.accuracy),
    acpl: asNumber(raw.acpl),
    performance:
      performance !== null && asNumber(performance.elo) !== null
        ? {
            elo: asNumber(performance.elo) ?? 0,
            label: asText(performance.label) ?? "Performance estimée sur la partie",
            confidence: confidence === "high" || confidence === "medium" ? confidence : "low",
          }
        : null,
    classes: parseCounts(raw.classes),
    phases: (Array.isArray(raw.phases) ? raw.phases : [])
      .map((entry) => asObject(entry))
      .filter((entry): entry is Record<string, unknown> => entry !== null)
      .map((entry) => ({ phase: asPhase(entry.phase), moves: asNumber(entry.moves) ?? 0, accuracy: asNumber(entry.accuracy) })),
  };
}

export function parsePly(value: unknown): ReviewPly | null {
  const raw = asObject(value);
  const ply = asNumber(raw?.ply);
  const uci = asText(raw?.uci);
  const fen = asText(raw?.fen);
  if (raw === null || ply === null || uci === null || fen === null) {
    return null;
  }
  return {
    ply,
    moveNumber: asNumber(raw.move_number) ?? Math.ceil(ply / 2),
    side: asSide(raw.side),
    san: asText(raw.san) ?? uci,
    uci,
    fen,
    material: asNumber(raw.material) ?? 0,
    phase: asPhase(raw.phase),
    book: raw.book === true,
    clockMs: asNumber(raw.clock_ms),
    eval: parseEval(raw.eval),
    win: asNumber(raw.win_chance),
    cls: asClass(raw.class),
    accuracy: asNumber(raw.accuracy),
    winLoss: asNumber(raw.win_loss),
    best: parseLine(raw.best),
    alternatives: (Array.isArray(raw.alternatives) ? raw.alternatives : []).map(parseLine).filter((line): line is Line => line !== null),
    motifs: (Array.isArray(raw.motifs) ? raw.motifs : [])
      .map((entry) => asObject(entry))
      .filter((entry): entry is Record<string, unknown> => entry !== null && typeof entry.kind === "string")
      .map((entry) => ({
        kind: String(entry.kind),
        squares: Array.isArray(entry.squares) ? entry.squares.filter((square): square is string => typeof square === "string") : [],
      })),
    explanation: asText(raw.explanation),
  };
}

export function parseReport(value: unknown): Report | null {
  const raw = asObject(value);
  if (raw === null || !Array.isArray(raw.plies)) {
    return null;
  }
  const opening = asObject(raw.opening);
  const plies = raw.plies.map(parsePly).filter((entry): entry is ReviewPly => entry !== null);
  return {
    engine: asText(raw.engine),
    depth: asNumber(raw.depth),
    startFen: asText(raw.start_fen) ?? START_FEN,
    result: asText(raw.result) ?? "*",
    termination: asText(raw.termination),
    totalPlies: asNumber(raw.total_plies) ?? plies.length,
    analyzedPlies: asNumber(raw.analyzed_plies) ?? 0,
    truncated: raw.truncated === true,
    opening:
      opening !== null && typeof opening.eco === "string" && typeof opening.name === "string"
        ? { eco: opening.eco, name: opening.name, ply: asNumber(opening.ply) ?? 0, bookPlies: asNumber(opening.book_plies) ?? 0 }
        : null,
    white: parsePlayer(raw.white, "white"),
    black: parsePlayer(raw.black, "black"),
    keyMoments: (Array.isArray(raw.key_moments) ? raw.key_moments : [])
      .map((entry) => asObject(entry))
      .filter((entry): entry is Record<string, unknown> => entry !== null && typeof entry.ply === "number")
      .map((entry) => ({
        ply: Number(entry.ply),
        kind: asText(entry.kind) ?? "turning_point",
        swing: asNumber(entry.swing) ?? 0,
        title: asText(entry.title) ?? "",
        text: asText(entry.text) ?? "",
      })),
    plies,
  };
}

export function parseProgress(value: unknown): Progress | null {
  const raw = asObject(value);
  const status = raw?.status;
  if (
    raw === null ||
    typeof raw.result_id !== "string" ||
    (status !== "queued" && status !== "running" && status !== "ready" && status !== "failed" && status !== "engine_unavailable")
  ) {
    return null;
  }
  return {
    resultId: raw.result_id,
    status,
    profile: raw.profile === "deep" ? "deep" : "quick",
    depth: asNumber(raw.depth) ?? 0,
    analyzedPlies: asNumber(raw.analyzed_plies) ?? 0,
    totalPlies: asNumber(raw.total_plies) ?? 0,
    error: asText(raw.error),
  };
}

export function winChance(evaluation: Eval | null): number | null {
  if (evaluation === null) {
    return null;
  }
  if (evaluation.cp !== undefined) {
    return 50 + 50 * (2 / (1 + Math.exp(-WIN_SLOPE * evaluation.cp)) - 1);
  }
  if (evaluation.mate !== undefined) {
    return evaluation.mate > 0 ? 100 : 0;
  }
  if (evaluation.mated !== undefined) {
    return evaluation.mated === "white" ? 0 : 100;
  }
  return null;
}

export function moverWin(evaluation: Eval, side: ReviewSide): number {
  const white = winChance(evaluation) ?? 50;
  return side === "white" ? white : 100 - white;
}

export function evalText(evaluation: Eval | null): string {
  if (evaluation === null) {
    return "–";
  }
  if (evaluation.mated !== undefined) {
    return evaluation.mated === "white" ? "0-1" : "1-0";
  }
  if (evaluation.mate !== undefined) {
    return evaluation.mate > 0 ? `M${evaluation.mate}` : `-M${Math.abs(evaluation.mate)}`;
  }
  const pawns = (evaluation.cp ?? 0) / 100;
  const shown = Math.abs(pawns).toFixed(1);
  if (shown === "0.0") {
    return "0.0";
  }
  return `${pawns > 0 ? "+" : "-"}${shown}`;
}

export function spokenEval(evaluation: Eval | null): string {
  if (evaluation === null) {
    return "pas d'évaluation";
  }
  if (evaluation.mated !== undefined) {
    return evaluation.mated === "white" ? "les Blancs sont mat" : "les Noirs sont mat";
  }
  if (evaluation.mate !== undefined) {
    const moves = Math.abs(evaluation.mate);
    return `mat en ${moves} pour les ${evaluation.mate > 0 ? "Blancs" : "Noirs"}`;
  }
  const pawns = (evaluation.cp ?? 0) / 100;
  if (Math.abs(pawns) < 0.05) {
    return "égalité";
  }
  const amount = NUMBER.format(Math.abs(pawns));
  return `avantage ${pawns > 0 ? "Blancs" : "Noirs"} de ${amount} pion${Math.abs(pawns) >= 2 ? "s" : ""}`;
}

export function barShare(evaluation: Eval | null): number {
  const white = winChance(evaluation);
  if (white === null) {
    return 50;
  }
  if (evaluation?.cp === undefined) {
    return white;
  }
  return Math.min(97, Math.max(3, white));
}

export function evalAt(report: Report, index: number): Eval | null {
  if (index < 0) {
    return report.analyzedPlies > 0 ? { cp: 0 } : null;
  }
  return report.plies[index]?.eval ?? null;
}

export function winsOf(report: Report): number[] {
  const wins: number[] = [50];
  let last = 50;
  for (const ply of report.plies) {
    const value = ply.win ?? winChance(ply.eval);
    if (value !== null) {
      last = value;
    }
    wins.push(last);
  }
  return wins;
}

export type CurvePoint = { ply: number; x: number; y: number };

export function curvePoints(wins: readonly number[], width: number, height: number): CurvePoint[] {
  const count = Math.max(1, wins.length - 1);
  return wins.map((win, ply) => ({
    ply,
    x: (ply / count) * width,
    y: height * (1 - Math.min(100, Math.max(0, win)) / 100),
  }));
}

export function curveLine(points: readonly CurvePoint[]): string {
  return points.map((point, index) => `${index === 0 ? "M" : "L"}${point.x.toFixed(2)} ${point.y.toFixed(2)}`).join(" ");
}

export function curveArea(points: readonly CurvePoint[], height: number): string {
  if (points.length === 0) {
    return "";
  }
  const last = points[points.length - 1];
  return `${curveLine(points)} L${(last?.x ?? 0).toFixed(2)} ${height} L0 ${height} Z`;
}

export function plyAtX(x: number, plies: number, width: number): number {
  if (plies <= 0 || width <= 0) {
    return 0;
  }
  return Math.min(plies, Math.max(0, Math.round((x / width) * plies)));
}

export function reviewKey(event: { key: string; ctrlKey: boolean; metaKey: boolean; altKey: boolean }): ReviewKey | null {
  if (event.ctrlKey || event.metaKey || event.altKey) {
    return null;
  }
  switch (event.key) {
    case "ArrowUp":
    case "Home":
      return "first";
    case "ArrowLeft":
      return "prev";
    case "ArrowRight":
      return "next";
    case "ArrowDown":
    case "End":
      return "last";
    case " ":
    case "Spacebar":
      return "play";
    case "f":
    case "F":
      return "flip";
    default:
      return null;
  }
}

export function stepIndex(key: ReviewKey, current: number, plies: number): number {
  if (key === "first") {
    return -1;
  }
  if (key === "last") {
    return plies - 1;
  }
  if (key === "prev") {
    return Math.max(-1, current - 1);
  }
  if (key === "next") {
    return Math.min(plies - 1, current + 1);
  }
  return current;
}

export function retryable(ply: ReviewPly | undefined): boolean {
  return (
    ply !== undefined &&
    ply.cls !== null &&
    RETRY_CLASSES.includes(ply.cls) &&
    ply.best !== null &&
    ply.best.uci[0] !== undefined &&
    ply.best.uci[0] !== ply.uci
  );
}

export function retryLines(ply: ReviewPly): Line[] {
  return ply.best === null ? [] : [ply.best, ...ply.alternatives];
}

export function judge(uci: string, lines: readonly Line[], side: ReviewSide): Verdict {
  const best = lines[0];
  if (best === undefined) {
    return "wrong";
  }
  if (best.uci[0] === uci) {
    return "best";
  }
  const alternative = lines.find((line) => line.uci[0] === uci);
  if (alternative !== undefined && moverWin(best.eval, side) - moverWin(alternative.eval, side) <= GOOD_LOSS) {
    return "good";
  }
  return "wrong";
}

export function startRetry(ply: number): Retry {
  return { ply, hint: 0, attempts: 0, solved: false, verdict: null, tried: null };
}

export function tryMove(state: Retry, uci: string, lines: readonly Line[], side: ReviewSide): Retry {
  if (state.solved) {
    return state;
  }
  const verdict = judge(uci, lines, side);
  return { ...state, attempts: state.attempts + 1, verdict, tried: uci, solved: verdict !== "wrong" };
}

export function nextHint(state: Retry): Retry {
  return state.solved ? state : { ...state, hint: state.hint === 0 ? 1 : 2 };
}

export function retryFeedback(state: Retry, bestSan: string): string {
  if (state.verdict === "best") {
    return "Bravo, c'est le meilleur coup !";
  }
  if (state.verdict === "good") {
    return `Bon coup ! Le meilleur était ${frenchSan(bestSan)}.`;
  }
  if (state.verdict === "wrong") {
    return "Presque, réessayez.";
  }
  return "";
}

export function frenchSan(san: string): string {
  let shown = "";
  for (const char of san) {
    shown += char === "O" ? char : (FRENCH_LETTERS[char] ?? char);
  }
  return shown;
}

export function moveLabel(moveNumber: number, side: ReviewSide, san: string): string {
  return `${moveNumber}${side === "white" ? "." : "…"} ${frenchSan(san)}`;
}

export function percentText(value: number | null): string {
  return value === null ? "–" : `${NUMBER.format(value)} %`;
}

export function acplText(value: number | null): string {
  return value === null ? "–" : String(Math.round(value));
}

export function phaseBand(accuracy: number | null): "excellent" | "good" | "fair" | "poor" | null {
  if (accuracy === null) {
    return null;
  }
  if (accuracy >= 90) {
    return "excellent";
  }
  if (accuracy >= 75) {
    return "good";
  }
  return accuracy >= 60 ? "fair" : "poor";
}

export function classIndices(plies: readonly ReviewPly[], cls: MoveClass, side: ReviewSide): number[] {
  return plies.flatMap((ply, index) => (ply.cls === cls && ply.side === side ? [index] : []));
}

export function nextIndexOf(indices: readonly number[], current: number): number | null {
  if (indices.length === 0) {
    return null;
  }
  return indices.find((index) => index > current) ?? indices[0] ?? null;
}

export function classButtonLabel(cls: MoveClass, count: number, side: string): string {
  return `${CLASS_META[cls].plural} des ${side} : ${count}${count > 0 ? ", aller au coup" : ""}`;
}

export function tourLabel(index: number, total: number): string {
  return `Moments clés (${index + 1}/${total})`;
}

export function progressText(progress: Progress | null): string {
  if (progress === null) {
    return "Préparation du bilan…";
  }
  if (progress.status === "queued") {
    return "Bilan en file d'attente : l'analyse démarre dès qu'un moteur se libère.";
  }
  if (progress.status === "running") {
    const target = Math.max(1, Math.min(progress.totalPlies, 300));
    return `Analyse Stockfish en cours : coup ${Math.min(progress.analyzedPlies + 1, target)} / ${target}`;
  }
  return "";
}

export function progressShare(progress: Progress | null): number {
  if (progress === null || progress.status !== "running") {
    return 0;
  }
  const target = Math.max(1, Math.min(progress.totalPlies, 300));
  return Math.min(100, Math.round((progress.analyzedPlies / target) * 100));
}

export function failureText(progress: Progress): string {
  if (progress.error === "interrupted") {
    return "L'analyse a été interrompue, par exemple par un redémarrage du serveur. Vous pouvez la relancer.";
  }
  return "Le moteur d'analyse n'a pas répondu. Vous pouvez relancer l'analyse.";
}

export function reviewPgnName(white: string, black: string, date: Date): string {
  const clean = (name: string): string => name.replace(/[^\p{L}\p{N}_-]+/gu, "_").slice(0, 32) || "joueur";
  const day = `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, "0")}-${String(date.getDate()).padStart(2, "0")}`;
  return `rcord_bilan_${clean(white)}_contre_${clean(black)}_${day}.pgn`;
}

export function reviewLink(resultId: string): string {
  return `rcord://review/${resultId}`;
}

export function exerciseDueText(dueAt: number, now: number): string {
  if (dueAt <= now) {
    return "À faire maintenant";
  }
  const days = Math.round((dueAt - now) / 86_400);
  return days <= 1 ? "À revoir demain" : `À revoir dans ${days} jours`;
}

export type ReviewSpeed = "slow" | "normal" | "fast";

export const REVIEW_SPEEDS: readonly { value: ReviewSpeed; label: string; autoplay: number; line: number }[] = [
  { value: "slow", label: "Lente", autoplay: 2000, line: 1500 },
  { value: "normal", label: "Normale", autoplay: 1200, line: 900 },
  { value: "fast", label: "Rapide", autoplay: 600, line: 450 },
];

const SPEED_KEY = "rcord.chess.review.speed";

export function speedDelay(speed: ReviewSpeed, line: boolean): number {
  const entry = REVIEW_SPEEDS.find((option) => option.value === speed) ?? REVIEW_SPEEDS[1];
  return line ? entry.line : entry.autoplay;
}

export function parseReviewSpeed(raw: string | null): ReviewSpeed {
  return REVIEW_SPEEDS.find((option) => option.value === raw)?.value ?? "normal";
}

export function readReviewSpeed(): ReviewSpeed {
  try {
    return parseReviewSpeed(localStorage.getItem(SPEED_KEY));
  } catch {
    return "normal";
  }
}

export function storeReviewSpeed(speed: ReviewSpeed): void {
  try {
    localStorage.setItem(SPEED_KEY, speed);
  } catch {
    return;
  }
}

const ARROWS_KEY = "rcord.chess.review.arrows";
export const DEFAULT_ARROWS: ArrowPrefs = { best: true, played: true, threat: false };

export function parseArrowPrefs(raw: string | null): ArrowPrefs {
  try {
    const value = asObject(JSON.parse(raw ?? "null"));
    if (value === null) {
      return { ...DEFAULT_ARROWS };
    }
    const flag = (key: keyof ArrowPrefs): boolean => (typeof value[key] === "boolean" ? (value[key] as boolean) : DEFAULT_ARROWS[key]);
    return { best: flag("best"), played: flag("played"), threat: flag("threat") };
  } catch {
    return { ...DEFAULT_ARROWS };
  }
}

export function readArrowPrefs(): ArrowPrefs {
  try {
    return parseArrowPrefs(localStorage.getItem(ARROWS_KEY));
  } catch {
    return { ...DEFAULT_ARROWS };
  }
}

export function storeArrowPrefs(prefs: ArrowPrefs): void {
  try {
    localStorage.setItem(ARROWS_KEY, JSON.stringify(prefs));
  } catch {
    return;
  }
}

export async function copyPgnText(text: string, clipboard: { writeText: (value: string) => Promise<void> } | undefined): Promise<string> {
  if (text.trim() === "") {
    return "Aucun PGN à copier pour cette partie.";
  }
  if (clipboard === undefined) {
    return "Copie refusée par le navigateur.";
  }
  try {
    await clipboard.writeText(text);
    return "PGN annoté copié dans le presse-papiers.";
  } catch {
    return "Copie refusée par le navigateur.";
  }
}

export type CardTrouble = "offline" | "busy" | "denied";

export function cardTrouble(status: number | null): CardTrouble {
  if (status === null || status >= 500) {
    return "offline";
  }
  return status === 429 ? "busy" : "denied";
}

export type ResultLookup = { outcome: "found"; id: string } | { outcome: "missing" | "unreachable"; id: null };

export async function lookUpResult(
  find: () => Promise<string | null>,
  current: () => boolean,
  pause: () => Promise<void>,
  tries: number,
): Promise<ResultLookup | null> {
  let unreachable = false;
  for (let attempt = 0; attempt < tries; attempt += 1) {
    if (attempt > 0) {
      await pause();
      if (!current()) {
        return null;
      }
    }
    try {
      const found = await find();
      if (!current()) {
        return null;
      }
      if (found !== null) {
        return { outcome: "found", id: found };
      }
      unreachable = false;
    } catch {
      if (!current()) {
        return null;
      }
      unreachable = true;
    }
  }
  return { outcome: unreachable ? "unreachable" : "missing", id: null };
}

export type ExerciseTally = { total: number; due: number; mastered: number };
export type TalliedExercise = { mastered: boolean; dueAt: number };

export function retally(tally: ExerciseTally, now: number, before: TalliedExercise | null, after: TalliedExercise | null): ExerciseTally {
  const present = (entry: TalliedExercise | null): number => (entry === null ? 0 : 1);
  const due = (entry: TalliedExercise | null): number => (entry !== null && !entry.mastered && entry.dueAt <= now ? 1 : 0);
  const mastered = (entry: TalliedExercise | null): number => (entry !== null && entry.mastered ? 1 : 0);
  return {
    total: Math.max(0, tally.total - present(before) + present(after)),
    due: Math.max(0, tally.due - due(before) + due(after)),
    mastered: Math.max(0, tally.mastered - mastered(before) + mastered(after)),
  };
}

export type ReviewStore = Pick<Storage, "getItem" | "setItem" | "removeItem">;

export const REVIEW_OWNER_KEY = "rcord.chess.review.owner";

export function claimReview(storage: () => ReviewStore, me: string | null): boolean {
  try {
    const store = storage();
    const owner = store.getItem(REVIEW_OWNER_KEY);
    if (owner !== null && owner !== me) {
      store.removeItem(REVIEW_OWNER_KEY);
      return false;
    }
    if (me !== null) {
      store.setItem(REVIEW_OWNER_KEY, me);
    }
    return true;
  } catch {
    return true;
  }
}

export function releaseReview(storage: () => ReviewStore): void {
  try {
    storage().removeItem(REVIEW_OWNER_KEY);
  } catch {
    return;
  }
}
