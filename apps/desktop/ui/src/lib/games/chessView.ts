export type Side = "white" | "black";
export type PieceKind = "p" | "n" | "b" | "r" | "q" | "k";
export type Piece = { side: Side; kind: PieceKind };
export type Squares = (Piece | null)[];
export type MarkColor = "red" | "green" | "blue" | "yellow";
export type Arrow = { from: number; to: number; color: MarkColor };
export type Highlight = { square: number; color: MarkColor };
export type Captures = { white: PieceKind[]; black: PieceKind[]; advantage: number };
export type Ply = { uci: string; san: string; fen: string; color: Side; clock_ms: number | null; premove: boolean };
export type Segment = { x1: number; y1: number; x2: number; y2: number };

export const START_FEN = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
export const FILES = "abcdefgh";
export const PROMOTIONS: readonly PieceKind[] = ["q", "r", "b", "n"];
export const VALUES: Record<PieceKind, number> = { p: 1, n: 3, b: 3, r: 5, q: 9, k: 0 };
export const PREMOVES_MAX = 5;

const START_COUNT: Record<PieceKind, number> = { p: 8, n: 2, b: 2, r: 2, q: 1, k: 1 };
const ORDER: readonly PieceKind[] = ["p", "n", "b", "r", "q"];

const NAMES: Record<PieceKind, string> = {
  p: "Pion",
  n: "Cavalier",
  b: "Fou",
  r: "Tour",
  q: "Dame",
  k: "Roi",
};

const FRENCH_LETTERS: Record<string, string> = { K: "R", Q: "D", R: "T", B: "F", N: "C" };
const WHITE_FIGURINES: Record<string, string> = { K: "♔", Q: "♕", R: "♖", B: "♗", N: "♘" };
const BLACK_FIGURINES: Record<string, string> = { K: "♚", Q: "♛", R: "♜", B: "♝", N: "♞" };

export function squareName(index: number): string {
  return `${FILES[index % 8] ?? "a"}${Math.floor(index / 8) + 1}`;
}

export function squareIndex(name: string): number | null {
  if (!/^[a-h][1-8]$/.test(name)) {
    return null;
  }
  return (Number(name[1]) - 1) * 8 + FILES.indexOf(name[0] ?? "a");
}

export function fileOf(index: number): number {
  return index % 8;
}

export function rankOf(index: number): number {
  return Math.floor(index / 8);
}

export function lightSquare(index: number): boolean {
  return (fileOf(index) + rankOf(index)) % 2 === 1;
}

export function parseFen(fen: string): { squares: Squares; turn: Side } {
  const squares: Squares = new Array<Piece | null>(64).fill(null);
  const [placement = "", turn = "w"] = fen.trim().split(/\s+/);
  const ranks = placement.split("/");
  ranks.forEach((row, offset) => {
    const rank = 7 - offset;
    let file = 0;
    for (const char of row) {
      if (/[1-8]/.test(char)) {
        file += Number(char);
        continue;
      }
      const lower = char.toLowerCase();
      if (file < 8 && rank >= 0 && "pnbrqk".includes(lower)) {
        squares[rank * 8 + file] = { side: char === lower ? "black" : "white", kind: lower as PieceKind };
      }
      file += 1;
    }
  });
  return { squares, turn: turn === "b" ? "black" : "white" };
}

export function pieceLabel(piece: Piece): string {
  return `${NAMES[piece.kind]} ${piece.side === "white" ? "blanc" : "noir"}`;
}

export function pieceKindName(kind: PieceKind): string {
  return NAMES[kind];
}

export function sideName(side: Side): string {
  return side === "white" ? "Blancs" : "Noirs";
}

export function displaySan(san: string, side: Side, figurines: boolean): string {
  const table = figurines ? (side === "white" ? WHITE_FIGURINES : BLACK_FIGURINES) : FRENCH_LETTERS;
  let shown = "";
  for (const char of san) {
    shown += char === "O" ? char : (table[char] ?? char);
  }
  return shown;
}

export function spokenSan(san: string): string {
  if (san.startsWith("O-O-O")) {
    return `grand roque${san.includes("#") ? ", échec et mat" : san.includes("+") ? ", échec" : ""}`;
  }
  if (san.startsWith("O-O")) {
    return `petit roque${san.includes("#") ? ", échec et mat" : san.includes("+") ? ", échec" : ""}`;
  }
  const letter = /^[KQRBN]/.exec(san)?.[0];
  const kinds: Record<string, PieceKind> = { K: "k", Q: "q", R: "r", B: "b", N: "n" };
  const piece = letter === undefined ? "Pion" : NAMES[kinds[letter] ?? "p"];
  const promotion = /=([QRBN])/.exec(san)?.[1];
  const target = /([a-h][1-8])(?:=[QRBN])?[+#]?$/.exec(san)?.[1] ?? "";
  const parts = [piece, san.includes("x") ? `prend en ${target}` : `en ${target}`];
  if (promotion !== undefined) {
    parts.push(`promu en ${NAMES[kinds[promotion] ?? "q"].toLowerCase()}`);
  }
  if (san.includes("#")) {
    parts.push("échec et mat");
  } else if (san.includes("+")) {
    parts.push("échec");
  }
  return parts.join(", ");
}

export function applyUci(squares: Squares, uci: string): Squares {
  const from = squareIndex(uci.slice(0, 2));
  const to = squareIndex(uci.slice(2, 4));
  if (from === null || to === null) {
    return squares;
  }
  const next = squares.slice();
  const piece = next[from] ?? null;
  if (piece === null) {
    return next;
  }
  const promotion = uci[4];
  if (piece.kind === "k" && Math.abs(fileOf(to) - fileOf(from)) === 2) {
    const rank = rankOf(from);
    const kingside = fileOf(to) > fileOf(from);
    const rookFrom = rank * 8 + (kingside ? 7 : 0);
    const rookTo = rank * 8 + (kingside ? 5 : 3);
    next[rookTo] = next[rookFrom] ?? null;
    next[rookFrom] = null;
  }
  if (piece.kind === "p" && fileOf(to) !== fileOf(from) && next[to] === null) {
    next[rankOf(from) * 8 + fileOf(to)] = null;
  }
  next[to] =
    promotion !== undefined && "qrbn".includes(promotion) ? { side: piece.side, kind: promotion as PieceKind } : piece;
  next[from] = null;
  return next;
}

export function captures(squares: Squares): Captures {
  const counts: Record<Side, Record<PieceKind, number>> = {
    white: { p: 0, n: 0, b: 0, r: 0, q: 0, k: 0 },
    black: { p: 0, n: 0, b: 0, r: 0, q: 0, k: 0 },
  };
  let material = 0;
  for (const piece of squares) {
    if (piece !== null) {
      counts[piece.side][piece.kind] += 1;
      material += piece.side === "white" ? VALUES[piece.kind] : -VALUES[piece.kind];
    }
  }
  const taken = (victim: Side): PieceKind[] => {
    const own = counts[victim];
    let promoted = 0;
    for (const kind of ORDER) {
      if (kind !== "p") {
        promoted += Math.max(0, own[kind] - START_COUNT[kind]);
      }
    }
    const list: PieceKind[] = [];
    for (const kind of ORDER) {
      const missing = Math.max(0, START_COUNT[kind] - own[kind] - (kind === "p" ? promoted : 0));
      for (let count = 0; count < missing; count += 1) {
        list.push(kind);
      }
    }
    return list;
  };
  return { white: taken("black"), black: taken("white"), advantage: material };
}

export function premoveTargets(squares: Squares, from: number, side: Side): number[] {
  const piece = squares[from];
  if (piece === null || piece === undefined || piece.side !== side) {
    return [];
  }
  const file = fileOf(from);
  const rank = rankOf(from);
  const found = new Set<number>();
  const add = (targetFile: number, targetRank: number): boolean => {
    if (targetFile < 0 || targetFile > 7 || targetRank < 0 || targetRank > 7) {
      return false;
    }
    found.add(targetRank * 8 + targetFile);
    return true;
  };
  const slide = (steps: Array<[number, number]>): void => {
    for (const [df, dr] of steps) {
      let distance = 1;
      while (add(file + df * distance, rank + dr * distance)) {
        distance += 1;
      }
    }
  };
  if (piece.kind === "p") {
    const forward = side === "white" ? 1 : -1;
    add(file, rank + forward);
    if (rank === (side === "white" ? 1 : 6)) {
      add(file, rank + forward * 2);
    }
    add(file - 1, rank + forward);
    add(file + 1, rank + forward);
  } else if (piece.kind === "n") {
    for (const [df, dr] of [
      [1, 2],
      [2, 1],
      [2, -1],
      [1, -2],
      [-1, -2],
      [-2, -1],
      [-2, 1],
      [-1, 2],
    ] as Array<[number, number]>) {
      add(file + df, rank + dr);
    }
  } else if (piece.kind === "k") {
    for (let df = -1; df <= 1; df += 1) {
      for (let dr = -1; dr <= 1; dr += 1) {
        if (df !== 0 || dr !== 0) {
          add(file + df, rank + dr);
        }
      }
    }
    if (file === 4 && rank === (side === "white" ? 0 : 7)) {
      add(2, rank);
      add(6, rank);
    }
  } else {
    const straight: Array<[number, number]> = [
      [1, 0],
      [-1, 0],
      [0, 1],
      [0, -1],
    ];
    const diagonal: Array<[number, number]> = [
      [1, 1],
      [1, -1],
      [-1, 1],
      [-1, -1],
    ];
    slide(piece.kind === "b" ? diagonal : piece.kind === "r" ? straight : [...straight, ...diagonal]);
  }
  found.delete(from);
  return [...found].sort((left, right) => left - right);
}

export function legalTargets(legal: readonly string[], from: number): number[] {
  const name = squareName(from);
  const found = new Set<number>();
  for (const uci of legal) {
    if (uci.startsWith(name)) {
      const target = squareIndex(uci.slice(2, 4));
      if (target !== null) {
        found.add(target);
      }
    }
  }
  return [...found];
}

export function needsPromotion(squares: Squares, from: number, to: number): boolean {
  const piece = squares[from];
  return piece?.kind === "p" && rankOf(to) === (piece.side === "white" ? 7 : 0);
}

export function moveUci(from: number, to: number, promotion: PieceKind | null): string {
  return `${squareName(from)}${squareName(to)}${promotion ?? ""}`;
}

export function boardPoint(index: number, flipped: boolean): { x: number; y: number } {
  const file = fileOf(index);
  const rank = rankOf(index);
  return flipped ? { x: 7 - file + 0.5, y: rank + 0.5 } : { x: file + 0.5, y: 7 - rank + 0.5 };
}

export function arrowPath(arrow: Arrow, flipped: boolean): Segment[] {
  const start = boardPoint(arrow.from, flipped);
  const end = boardPoint(arrow.to, flipped);
  const df = Math.abs(fileOf(arrow.to) - fileOf(arrow.from));
  const dr = Math.abs(rankOf(arrow.to) - rankOf(arrow.from));
  if ((df === 1 && dr === 2) || (df === 2 && dr === 1)) {
    const corner = dr === 2 ? { x: start.x, y: end.y } : { x: end.x, y: start.y };
    return [
      { x1: start.x, y1: start.y, x2: corner.x, y2: corner.y },
      { x1: corner.x, y1: corner.y, x2: end.x, y2: end.y },
    ];
  }
  return [{ x1: start.x, y1: start.y, x2: end.x, y2: end.y }];
}

export function toggleArrow(arrows: readonly Arrow[], next: Arrow): Arrow[] {
  const same = arrows.find((arrow) => arrow.from === next.from && arrow.to === next.to);
  const others = arrows.filter((arrow) => arrow !== same);
  return same !== undefined && same.color === next.color ? others : [...others, next];
}

export function toggleHighlight(marks: readonly Highlight[], next: Highlight): Highlight[] {
  const same = marks.find((mark) => mark.square === next.square);
  const others = marks.filter((mark) => mark !== same);
  return same !== undefined && same.color === next.color ? others : [...others, next];
}

export function markColor(event: { shiftKey: boolean; ctrlKey: boolean; altKey: boolean; metaKey: boolean }): MarkColor {
  if (event.shiftKey) {
    return "green";
  }
  if (event.ctrlKey || event.metaKey) {
    return "yellow";
  }
  return event.altKey ? "blue" : "red";
}

export function stepSquare(index: number, key: string, flipped: boolean): number {
  const direction = flipped ? -1 : 1;
  let file = fileOf(index);
  let rank = rankOf(index);
  if (key === "ArrowUp") {
    rank += direction;
  } else if (key === "ArrowDown") {
    rank -= direction;
  } else if (key === "ArrowRight") {
    file += direction;
  } else if (key === "ArrowLeft") {
    file -= direction;
  } else if (key === "Home") {
    file = flipped ? 7 : 0;
  } else if (key === "End") {
    file = flipped ? 0 : 7;
  }
  return Math.min(7, Math.max(0, rank)) * 8 + Math.min(7, Math.max(0, file));
}

export function parsePlies(journal: readonly Record<string, unknown>[]): Ply[] {
  return journal.map((entry) => ({
    uci: typeof entry.uci === "string" ? entry.uci : "",
    san: typeof entry.san === "string" ? entry.san : "",
    fen: typeof entry.fen === "string" ? entry.fen : START_FEN,
    color: entry.color === "black" ? "black" : "white",
    clock_ms: typeof entry.clock_ms === "number" ? entry.clock_ms : null,
    premove: entry.premove === true,
  }));
}

export function moveRows(plies: readonly Ply[]): Array<{ number: number; white: number | null; black: number | null }> {
  const rows: Array<{ number: number; white: number | null; black: number | null }> = [];
  plies.forEach((ply, index) => {
    const last = rows[rows.length - 1];
    if (ply.color === "black" && last !== undefined && last.black === null) {
      last.black = index;
    } else {
      rows.push({
        number: rows.length + 1,
        white: ply.color === "white" ? index : null,
        black: ply.color === "black" ? index : null,
      });
    }
  });
  return rows;
}

export function timeControlLabel(baseSeconds: number, incrementSeconds: number): string {
  if (baseSeconds === 0) {
    return "Sans pendule";
  }
  const minutes = baseSeconds / 60;
  const shown = Number.isInteger(minutes) ? String(minutes) : minutes.toLocaleString("fr-FR", { maximumFractionDigits: 1 });
  return `${shown} min + ${incrementSeconds} s`;
}

export function timeControlFamily(baseSeconds: number, incrementSeconds: number): string {
  if (baseSeconds === 0) {
    return "Amicale";
  }
  const estimate = baseSeconds + 40 * incrementSeconds;
  if (estimate < 180) {
    return "Bullet";
  }
  if (estimate < 600) {
    return "Blitz";
  }
  return estimate < 3600 ? "Rapide" : "Classique";
}

export function pgnFileName(white: string, black: string, date: Date): string {
  const clean = (name: string): string => name.replace(/[^\p{L}\p{N}_-]+/gu, "_").slice(0, 32) || "joueur";
  const day = `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, "0")}-${String(date.getDate()).padStart(2, "0")}`;
  return `rcord_${clean(white)}_contre_${clean(black)}_${day}.pgn`;
}
