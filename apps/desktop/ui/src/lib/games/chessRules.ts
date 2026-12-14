import type { Piece, PieceKind, Side, Squares } from "./chessView";

export type Castling = { K: boolean; Q: boolean; k: boolean; q: boolean };
export type Position = {
  squares: Squares;
  turn: Side;
  castling: Castling;
  ep: number | null;
  halfmove: number;
  fullmove: number;
};
export type Move = {
  from: number;
  to: number;
  piece: PieceKind;
  captured: PieceKind | null;
  promotion: PieceKind | null;
  castle: "king" | "queen" | null;
  enPassant: boolean;
};

const FILES = "abcdefgh";
const KNIGHT: ReadonlyArray<[number, number]> = [
  [1, 2],
  [2, 1],
  [2, -1],
  [1, -2],
  [-1, -2],
  [-2, -1],
  [-2, 1],
  [-1, 2],
];
const KING: ReadonlyArray<[number, number]> = [
  [1, 0],
  [1, 1],
  [0, 1],
  [-1, 1],
  [-1, 0],
  [-1, -1],
  [0, -1],
  [1, -1],
];
const ROOK: ReadonlyArray<[number, number]> = [
  [1, 0],
  [-1, 0],
  [0, 1],
  [0, -1],
];
const BISHOP: ReadonlyArray<[number, number]> = [
  [1, 1],
  [1, -1],
  [-1, 1],
  [-1, -1],
];
const LETTERS: Record<PieceKind, string> = { p: "", n: "N", b: "B", r: "R", q: "Q", k: "K" };
const PROMOTION_ORDER: readonly PieceKind[] = ["q", "r", "b", "n"];

function at(file: number, rank: number): number | null {
  return file >= 0 && file < 8 && rank >= 0 && rank < 8 ? rank * 8 + file : null;
}

function nameOf(index: number): string {
  return `${FILES[index % 8] ?? "a"}${Math.floor(index / 8) + 1}`;
}

function indexOf(name: string): number | null {
  if (!/^[a-h][1-8]$/.test(name)) {
    return null;
  }
  return (Number(name[1]) - 1) * 8 + FILES.indexOf(name[0] ?? "a");
}

export function other(side: Side): Side {
  return side === "white" ? "black" : "white";
}

export function fromFen(fen: string): Position | null {
  const [placement, turn = "w", rights = "-", ep = "-", half = "0", full = "1"] = fen.trim().split(/\s+/);
  const ranks = (placement ?? "").split("/");
  if (ranks.length !== 8 || (turn !== "w" && turn !== "b")) {
    return null;
  }
  const squares: Squares = new Array<Piece | null>(64).fill(null);
  for (let offset = 0; offset < 8; offset += 1) {
    const rank = 7 - offset;
    let file = 0;
    for (const char of ranks[offset] ?? "") {
      if (/[1-8]/.test(char)) {
        file += Number(char);
        continue;
      }
      const lower = char.toLowerCase();
      if (!"pnbrqk".includes(lower) || file > 7) {
        return null;
      }
      squares[rank * 8 + file] = { side: char === lower ? "black" : "white", kind: lower as PieceKind };
      file += 1;
    }
    if (file !== 8) {
      return null;
    }
  }
  const kings = squares.filter((piece) => piece?.kind === "k");
  if (kings.filter((piece) => piece?.side === "white").length !== 1 || kings.filter((piece) => piece?.side === "black").length !== 1) {
    return null;
  }
  return {
    squares,
    turn: turn === "b" ? "black" : "white",
    castling: { K: rights.includes("K"), Q: rights.includes("Q"), k: rights.includes("k"), q: rights.includes("q") },
    ep: ep === "-" ? null : indexOf(ep),
    halfmove: Number.isFinite(Number(half)) ? Number(half) : 0,
    fullmove: Number.isFinite(Number(full)) && Number(full) > 0 ? Number(full) : 1,
  };
}

export function toFen(position: Position): string {
  const rows: string[] = [];
  for (let rank = 7; rank >= 0; rank -= 1) {
    let row = "";
    let empty = 0;
    for (let file = 0; file < 8; file += 1) {
      const piece = position.squares[rank * 8 + file] ?? null;
      if (piece === null) {
        empty += 1;
        continue;
      }
      if (empty > 0) {
        row += String(empty);
        empty = 0;
      }
      row += piece.side === "white" ? piece.kind.toUpperCase() : piece.kind;
    }
    rows.push(empty > 0 ? `${row}${empty}` : row);
  }
  const { K, Q, k, q } = position.castling;
  const rights = `${K ? "K" : ""}${Q ? "Q" : ""}${k ? "k" : ""}${q ? "q" : ""}` || "-";
  const ep = position.ep === null ? "-" : nameOf(position.ep);
  return `${rows.join("/")} ${position.turn === "white" ? "w" : "b"} ${rights} ${ep} ${position.halfmove} ${position.fullmove}`;
}

export function attacked(squares: Squares, square: number, by: Side): boolean {
  const file = square % 8;
  const rank = Math.floor(square / 8);
  const holds = (index: number | null, kinds: string): boolean => {
    if (index === null) {
      return false;
    }
    const piece = squares[index] ?? null;
    return piece !== null && piece.side === by && kinds.includes(piece.kind);
  };
  const pawnRank = by === "white" ? rank - 1 : rank + 1;
  if (holds(at(file - 1, pawnRank), "p") || holds(at(file + 1, pawnRank), "p")) {
    return true;
  }
  if (KNIGHT.some(([df, dr]) => holds(at(file + df, rank + dr), "n"))) {
    return true;
  }
  if (KING.some(([df, dr]) => holds(at(file + df, rank + dr), "k"))) {
    return true;
  }
  const ray = (steps: ReadonlyArray<[number, number]>, kinds: string): boolean =>
    steps.some(([df, dr]) => {
      for (let distance = 1; distance < 8; distance += 1) {
        const index = at(file + df * distance, rank + dr * distance);
        if (index === null) {
          return false;
        }
        const piece = squares[index] ?? null;
        if (piece !== null) {
          return piece.side === by && kinds.includes(piece.kind);
        }
      }
      return false;
    });
  return ray(ROOK, "rq") || ray(BISHOP, "bq");
}

export function kingSquare(squares: Squares, side: Side): number {
  return squares.findIndex((piece) => piece?.kind === "k" && piece.side === side);
}

export function inCheck(position: Position, side: Side = position.turn): boolean {
  const king = kingSquare(position.squares, side);
  return king >= 0 && attacked(position.squares, king, other(side));
}

function pseudoMoves(position: Position): Move[] {
  const moves: Move[] = [];
  const { squares, turn } = position;
  const add = (from: number, to: number, piece: PieceKind, extra: Partial<Move> = {}): void => {
    const target = squares[to] ?? null;
    moves.push({
      from,
      to,
      piece,
      captured: target?.kind ?? null,
      promotion: null,
      castle: null,
      enPassant: false,
      ...extra,
    });
  };
  for (let from = 0; from < 64; from += 1) {
    const piece = squares[from] ?? null;
    if (piece === null || piece.side !== turn) {
      continue;
    }
    const file = from % 8;
    const rank = Math.floor(from / 8);
    if (piece.kind === "p") {
      const dir = turn === "white" ? 1 : -1;
      const last = turn === "white" ? 7 : 0;
      const pawnTo = (to: number, extra: Partial<Move> = {}): void => {
        if (Math.floor(to / 8) === last) {
          for (const promotion of PROMOTION_ORDER) {
            add(from, to, "p", { ...extra, promotion });
          }
        } else {
          add(from, to, "p", extra);
        }
      };
      const ahead = at(file, rank + dir);
      if (ahead !== null && squares[ahead] === null) {
        pawnTo(ahead);
        const home = turn === "white" ? 1 : 6;
        const twice = at(file, rank + 2 * dir);
        if (rank === home && twice !== null && squares[twice] === null) {
          add(from, twice, "p");
        }
      }
      for (const df of [-1, 1]) {
        const target = at(file + df, rank + dir);
        if (target === null) {
          continue;
        }
        const victim = squares[target] ?? null;
        if (victim !== null && victim.side !== turn) {
          pawnTo(target);
        } else if (victim === null && position.ep === target) {
          add(from, target, "p", { captured: "p", enPassant: true });
        }
      }
      continue;
    }
    if (piece.kind === "n" || piece.kind === "k") {
      for (const [df, dr] of piece.kind === "n" ? KNIGHT : KING) {
        const target = at(file + df, rank + dr);
        if (target !== null && squares[target]?.side !== turn) {
          add(from, target, piece.kind);
        }
      }
      if (piece.kind === "k") {
        const home = turn === "white" ? 0 : 56;
        const enemy = other(turn);
        const rights = turn === "white" ? [position.castling.K, position.castling.Q] : [position.castling.k, position.castling.q];
        if (from === home + 4 && !attacked(squares, from, enemy)) {
          const rook = (index: number): boolean => squares[index]?.kind === "r" && squares[index]?.side === turn;
          if (
            rights[0] === true &&
            squares[home + 5] === null &&
            squares[home + 6] === null &&
            rook(home + 7) &&
            !attacked(squares, home + 5, enemy) &&
            !attacked(squares, home + 6, enemy)
          ) {
            add(from, home + 6, "k", { castle: "king" });
          }
          if (
            rights[1] === true &&
            squares[home + 3] === null &&
            squares[home + 2] === null &&
            squares[home + 1] === null &&
            rook(home) &&
            !attacked(squares, home + 3, enemy) &&
            !attacked(squares, home + 2, enemy)
          ) {
            add(from, home + 2, "k", { castle: "queen" });
          }
        }
      }
      continue;
    }
    const steps = piece.kind === "b" ? BISHOP : piece.kind === "r" ? ROOK : [...ROOK, ...BISHOP];
    for (const [df, dr] of steps) {
      for (let distance = 1; distance < 8; distance += 1) {
        const target = at(file + df * distance, rank + dr * distance);
        if (target === null) {
          break;
        }
        const occupant = squares[target] ?? null;
        if (occupant === null) {
          add(from, target, piece.kind);
          continue;
        }
        if (occupant.side !== turn) {
          add(from, target, piece.kind);
        }
        break;
      }
    }
  }
  return moves;
}

export function play(position: Position, move: Move): Position {
  const squares = position.squares.slice();
  const mover = squares[move.from] ?? null;
  if (mover === null) {
    return position;
  }
  squares[move.from] = null;
  if (move.enPassant) {
    squares[move.to + (position.turn === "white" ? -8 : 8)] = null;
  }
  squares[move.to] = move.promotion === null ? mover : { side: mover.side, kind: move.promotion };
  if (move.castle !== null) {
    const home = position.turn === "white" ? 0 : 56;
    const [rookFrom, rookTo] = move.castle === "king" ? [home + 7, home + 5] : [home, home + 3];
    squares[rookTo] = squares[rookFrom] ?? null;
    squares[rookFrom] = null;
  }
  const castling = { ...position.castling };
  const touch = (index: number): void => {
    if (index === 4) {
      castling.K = false;
      castling.Q = false;
    } else if (index === 60) {
      castling.k = false;
      castling.q = false;
    } else if (index === 7) {
      castling.K = false;
    } else if (index === 0) {
      castling.Q = false;
    } else if (index === 63) {
      castling.k = false;
    } else if (index === 56) {
      castling.q = false;
    }
  };
  touch(move.from);
  touch(move.to);
  const double = move.piece === "p" && Math.abs(move.to - move.from) === 16;
  return {
    squares,
    turn: other(position.turn),
    castling,
    ep: double ? (move.from + move.to) / 2 : null,
    halfmove: move.piece === "p" || move.captured !== null ? 0 : position.halfmove + 1,
    fullmove: position.turn === "black" ? position.fullmove + 1 : position.fullmove,
  };
}

export function legalMoves(position: Position): Move[] {
  return pseudoMoves(position).filter((move) => !inCheck(play(position, move), position.turn));
}

export function moveUci(move: Move): string {
  return `${nameOf(move.from)}${nameOf(move.to)}${move.promotion ?? ""}`;
}

export function findUci(position: Position, uci: string): Move | null {
  const from = indexOf(uci.slice(0, 2));
  const to = indexOf(uci.slice(2, 4));
  const promotion = uci.length > 4 ? (uci[4] as PieceKind) : null;
  if (from === null || to === null) {
    return null;
  }
  return legalMoves(position).find((move) => move.from === from && move.to === to && move.promotion === promotion) ?? null;
}

export function san(position: Position, move: Move): string {
  let text: string;
  if (move.castle !== null) {
    text = move.castle === "king" ? "O-O" : "O-O-O";
  } else if (move.piece === "p") {
    text = move.captured !== null ? `${FILES[move.from % 8] ?? ""}x${nameOf(move.to)}` : nameOf(move.to);
    if (move.promotion !== null) {
      text += `=${LETTERS[move.promotion]}`;
    }
  } else {
    const rivals = legalMoves(position).filter(
      (candidate) => candidate.piece === move.piece && candidate.to === move.to && candidate.from !== move.from,
    );
    let marker = "";
    if (rivals.length > 0) {
      const sameFile = rivals.some((candidate) => candidate.from % 8 === move.from % 8);
      const sameRank = rivals.some((candidate) => Math.floor(candidate.from / 8) === Math.floor(move.from / 8));
      if (!sameFile) {
        marker = FILES[move.from % 8] ?? "";
      } else if (!sameRank) {
        marker = String(Math.floor(move.from / 8) + 1);
      } else {
        marker = nameOf(move.from);
      }
    }
    text = `${LETTERS[move.piece]}${marker}${move.captured !== null ? "x" : ""}${nameOf(move.to)}`;
  }
  const next = play(position, move);
  if (inCheck(next)) {
    text += legalMoves(next).length === 0 ? "#" : "+";
  }
  return text;
}

export function outcome(position: Position): "checkmate" | "stalemate" | null {
  if (legalMoves(position).length > 0) {
    return null;
  }
  return inCheck(position) ? "checkmate" : "stalemate";
}

export function perft(position: Position, depth: number): number {
  if (depth === 0) {
    return 1;
  }
  const moves = legalMoves(position);
  if (depth === 1) {
    return moves.length;
  }
  return moves.reduce((total, move) => total + perft(play(position, move), depth - 1), 0);
}

export function targetsFrom(position: Position, from: number): number[] {
  return [...new Set(legalMoves(position).filter((move) => move.from === from).map((move) => move.to))];
}
