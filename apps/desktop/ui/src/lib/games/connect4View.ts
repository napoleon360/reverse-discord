export const COLUMNS = 7;
export const ROWS = 6;
export const TURN_CHOICES: ReadonlyArray<{ value: number; label: string }> = [
  { value: 15, label: "15 s" },
  { value: 30, label: "30 s" },
  { value: 60, label: "60 s" },
  { value: 0, label: "Illimité" },
];

export type Disc = { column: number; row: number; seat: number; auto: boolean };

export type Connect4Board = {
  grid: (number | null)[][];
  turn: number;
  winning: Array<[number, number]>;
  last: Disc | null;
  timerMs: number | null;
  turnMs: number | null;
  strikes: [number, number];
  moves: number;
  full: boolean[];
  over: boolean;
};

function seatOrNull(value: unknown): number | null {
  return value === 0 || value === 1 ? value : null;
}

export function parseDisc(value: unknown): Disc | null {
  const raw = typeof value === "object" && value !== null ? (value as Record<string, unknown>) : null;
  if (raw === null || typeof raw.column !== "number" || typeof raw.row !== "number") {
    return null;
  }
  return { column: raw.column, row: raw.row, seat: seatOrNull(raw.seat) ?? 0, auto: raw.auto === true };
}

export function parseConnect4(value: Record<string, unknown> | null): Connect4Board | null {
  if (value === null || !Array.isArray(value.grid)) {
    return null;
  }
  const grid: (number | null)[][] = [];
  for (let column = 0; column < COLUMNS; column += 1) {
    const cells = Array.isArray(value.grid[column]) ? (value.grid[column] as unknown[]) : [];
    const parsed: (number | null)[] = [];
    for (let row = 0; row < ROWS; row += 1) {
      parsed.push(seatOrNull(cells[row]));
    }
    grid.push(parsed);
  }
  const winning = Array.isArray(value.winning)
    ? value.winning.filter(
        (cell): cell is [number, number] =>
          Array.isArray(cell) && cell.length === 2 && typeof cell[0] === "number" && typeof cell[1] === "number",
      )
    : [];
  const strikes = Array.isArray(value.strikes) ? value.strikes : [];
  const full = Array.isArray(value.full) ? value.full : [];
  return {
    grid,
    turn: seatOrNull(value.turn) ?? 0,
    winning,
    last: parseDisc(value.last),
    timerMs: typeof value.timer_ms === "number" ? value.timer_ms : null,
    turnMs: typeof value.turn_ms === "number" ? value.turn_ms : null,
    strikes: [typeof strikes[0] === "number" ? strikes[0] : 0, typeof strikes[1] === "number" ? strikes[1] : 0],
    moves: typeof value.moves === "number" ? value.moves : 0,
    full: Array.from({ length: COLUMNS }, (_, column) => full[column] === true),
    over: value.over === true,
  };
}

export function landingRow(board: Connect4Board, column: number): number | null {
  const cells = board.grid[column];
  if (cells === undefined) {
    return null;
  }
  const row = cells.findIndex((cell) => cell === null);
  return row === -1 ? null : row;
}

export function isWinning(board: Connect4Board, column: number, row: number): boolean {
  return board.winning.some(([winColumn, winRow]) => winColumn === column && winRow === row);
}

export function nextColumn(board: Connect4Board, from: number, step: number): number {
  for (let offset = 1; offset <= COLUMNS; offset += 1) {
    const column = (((from + step * offset) % COLUMNS) + COLUMNS) % COLUMNS;
    if (!board.full[column]) {
      return column;
    }
  }
  return from;
}

export function describeColumn(board: Connect4Board, column: number, colors: [string, string]): string {
  const cells = board.grid[column] ?? [];
  const first = cells.filter((cell) => cell === 0).length;
  const second = cells.filter((cell) => cell === 1).length;
  const free = cells.filter((cell) => cell === null).length;
  const parts = [`Colonne ${column + 1}`];
  if (first > 0) {
    parts.push(`${first} ${colors[0]}`);
  }
  if (second > 0) {
    parts.push(`${second} ${colors[1]}`);
  }
  parts.push(free === 0 ? "pleine" : `${free} place${free > 1 ? "s" : ""} libre${free > 1 ? "s" : ""}`);
  return parts.join(", ");
}
