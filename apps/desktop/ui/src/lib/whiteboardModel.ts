export const BOARD_WIDTH = 1600;
export const BOARD_HEIGHT = 900;
export const POINTS_PER_OP = 256;
export const POINTS_PER_STROKE = 4096;
export const TEXT_MAX_CHARS = 200;
export const LINE_WIDTH_MAX = 48;
export const FLUSH_MS = 50;
export const CURSOR_MS = 100;
export const BOARD_COLORS: readonly string[] = [
  "#f8fafc", "#0f172a", "#ef4444", "#f97316", "#facc15", "#22c55e", "#06b6d4", "#3b82f6", "#a855f7", "#ec4899",
];

export type Point = [number, number];
export type Tool = "pen" | "highlighter" | "eraser";
export type ShapeKind = "line" | "arrow" | "rect" | "ellipse";
export type StrokeOp = { kind: "stroke"; id: string; tool: Tool; color: string; width: number; points: Point[]; done: boolean };
export type ShapeOp = { kind: "shape"; id: string; shape: ShapeKind; color: string; width: number; from: Point; to: Point };
export type TextOp = { kind: "text"; id: string; color: string; size: number; at: Point; text: string };
export type DrawnOp = StrokeOp | ShapeOp | TextOp;
export type BoardOp =
  | DrawnOp
  | { kind: "remove"; id: string }
  | { kind: "clear" }
  | { kind: "cursor"; x: number; y: number };
export type BoardItem = { author: string; op: DrawnOp };
export type DrawPhase = "start" | "update" | "end";
export type RemoteCursor = { x: number; y: number; color: string; name: string };

export type Painter = {
  save(): void;
  restore(): void;
  beginPath(): void;
  moveTo(x: number, y: number): void;
  lineTo(x: number, y: number): void;
  stroke(): void;
  fill(): void;
  arc(x: number, y: number, radius: number, start: number, end: number): void;
  rect(x: number, y: number, width: number, height: number): void;
  ellipse(x: number, y: number, rx: number, ry: number, rotation: number, start: number, end: number): void;
  fillText(text: string, x: number, y: number): void;
  globalAlpha: number;
  globalCompositeOperation: string;
  strokeStyle: string | CanvasGradient | CanvasPattern;
  fillStyle: string | CanvasGradient | CanvasPattern;
  lineWidth: number;
  lineCap: CanvasLineCap;
  lineJoin: CanvasLineJoin;
  font: string;
  textBaseline: CanvasTextBaseline;
};

const COLOR = /^#[0-9a-f]{6}$/i;
const ID = /^[A-Za-z0-9_-]{1,32}$/;
const TOOLS: readonly Tool[] = ["pen", "highlighter", "eraser"];
const SHAPES: readonly ShapeKind[] = ["line", "arrow", "rect", "ellipse"];

export function clampPoint(x: number, y: number): Point {
  const fit = (value: number, max: number): number =>
    Number.isFinite(value) ? Math.min(Math.max(Math.round(value), 0), max) : 0;
  return [fit(x, BOARD_WIDTH), fit(y, BOARD_HEIGHT)];
}

function readPoint(value: unknown): Point | null {
  if (!Array.isArray(value) || value.length !== 2) {
    return null;
  }
  const [x, y] = value;
  if (!Number.isInteger(x) || !Number.isInteger(y)) {
    return null;
  }
  return x >= 0 && x <= BOARD_WIDTH && y >= 0 && y <= BOARD_HEIGHT ? [x, y] : null;
}

function readWidth(value: unknown): number | null {
  return Number.isInteger(value) && (value as number) >= 1 && (value as number) <= LINE_WIDTH_MAX ? (value as number) : null;
}

export function readBoardOp(value: unknown): BoardOp | null {
  if (typeof value !== "object" || value === null) {
    return null;
  }
  const op = value as Record<string, unknown>;
  const id = typeof op.id === "string" && ID.test(op.id) ? op.id : null;
  const color = typeof op.color === "string" && COLOR.test(op.color) ? op.color : null;
  switch (op.kind) {
    case "stroke": {
      const width = readWidth(op.width);
      const tool = TOOLS.find((entry) => entry === op.tool) ?? null;
      if (id === null || color === null || width === null || tool === null || !Array.isArray(op.points)) {
        return null;
      }
      const points: Point[] = [];
      for (const raw of op.points) {
        const point = readPoint(raw);
        if (point === null) {
          return null;
        }
        points.push(point);
      }
      return { kind: "stroke", id, tool, color, width, points, done: op.done === true };
    }
    case "shape": {
      const width = readWidth(op.width);
      const shape = SHAPES.find((entry) => entry === op.shape) ?? null;
      const from = readPoint(op.from);
      const to = readPoint(op.to);
      if (id === null || color === null || width === null || shape === null || from === null || to === null) {
        return null;
      }
      return { kind: "shape", id, shape, color, width, from, to };
    }
    case "text": {
      const at = readPoint(op.at);
      const size = Number.isInteger(op.size) ? (op.size as number) : null;
      if (id === null || color === null || at === null || size === null || size < 8 || size > 96) {
        return null;
      }
      if (typeof op.text !== "string" || op.text.trim() === "" || Array.from(op.text).length > TEXT_MAX_CHARS) {
        return null;
      }
      return { kind: "text", id, color, size, at, text: op.text };
    }
    case "remove":
      return id === null ? null : { kind: "remove", id };
    case "clear":
      return { kind: "clear" };
    case "cursor": {
      const point = readPoint([op.x, op.y]);
      return point === null ? null : { kind: "cursor", x: point[0], y: point[1] };
    }
    default:
      return null;
  }
}

function cloneOp(op: DrawnOp): DrawnOp {
  if (op.kind === "stroke") {
    return { ...op, points: op.points.map((point) => [point[0], point[1]] as Point) };
  }
  if (op.kind === "shape") {
    return { ...op, from: [op.from[0], op.from[1]], to: [op.to[0], op.to[1]] };
  }
  return { ...op, at: [op.at[0], op.at[1]] };
}

export class BoardModel {
  items: BoardItem[] = [];

  load(items: BoardItem[]): void {
    this.items = items.map((item) => ({ author: item.author, op: cloneOp(item.op) }));
  }

  find(id: string): number {
    return this.items.findIndex((item) => item.op.id === id);
  }

  apply(author: string, op: BoardOp): boolean {
    if (op.kind === "cursor") {
      return false;
    }
    if (op.kind === "clear") {
      const changed = this.items.length > 0;
      this.items = [];
      return changed;
    }
    if (op.kind === "remove") {
      const index = this.find(op.id);
      if (index < 0) {
        return false;
      }
      this.items.splice(index, 1);
      return true;
    }
    const index = this.find(op.id);
    if (index < 0) {
      this.items.push({ author, op: cloneOp(op) });
      return true;
    }
    const existing = this.items[index];
    if (existing.author !== author || existing.op.kind !== op.kind) {
      return false;
    }
    if (existing.op.kind === "stroke" && op.kind === "stroke") {
      if (existing.op.done || existing.op.points.length + op.points.length > POINTS_PER_STROKE) {
        return false;
      }
      existing.op.points.push(...op.points.map((point) => [point[0], point[1]] as Point));
      existing.op.done = op.done;
      return true;
    }
    this.items[index] = { author, op: cloneOp(op) };
    return true;
  }

  ownedBy(author: string): BoardItem[] {
    return this.items.filter((item) => item.author === author);
  }
}

export class History {
  done: BoardItem[] = [];
  undone: BoardItem[] = [];

  record(item: BoardItem): void {
    this.done.push({ author: item.author, op: cloneOp(item.op) });
    this.undone = [];
  }

  undo(board: BoardModel): BoardItem | null {
    const item = this.done.pop() ?? null;
    if (item === null) {
      return null;
    }
    const index = board.find(item.op.id);
    if (index >= 0) {
      board.items.splice(index, 1);
    }
    this.undone.push(item);
    return item;
  }

  redo(board: BoardModel): BoardItem | null {
    const item = this.undone.pop() ?? null;
    if (item === null) {
      return null;
    }
    board.items.push({ author: item.author, op: cloneOp(item.op) });
    this.done.push(item);
    return item;
  }

  get canUndo(): boolean {
    return this.done.length > 0;
  }

  get canRedo(): boolean {
    return this.undone.length > 0;
  }
}

export function splitStroke(op: StrokeOp): StrokeOp[] {
  if (op.points.length <= POINTS_PER_OP) {
    return [op];
  }
  const parts: StrokeOp[] = [];
  for (let start = 0; start < op.points.length; start += POINTS_PER_OP) {
    const points = op.points.slice(start, start + POINTS_PER_OP);
    parts.push({ ...op, points, done: op.done && start + POINTS_PER_OP >= op.points.length });
  }
  return parts;
}

export function itemOps(item: BoardItem): DrawnOp[] {
  return item.op.kind === "stroke" ? splitStroke(item.op) : [item.op];
}

export class StrokeBatcher {
  pending: Point[] = [];
  last: Point | null = null;

  add(point: Point): boolean {
    if (this.last !== null && this.last[0] === point[0] && this.last[1] === point[1]) {
      return false;
    }
    this.last = point;
    this.pending.push(point);
    return true;
  }

  take(limit = POINTS_PER_OP): Point[] {
    return this.pending.splice(0, limit);
  }
}

export function nextItemId(prefix: string, counter: number): string {
  const clean = prefix.replace(/[^A-Za-z0-9]/g, "").slice(-8) || "u";
  return `${clean}-${Date.now().toString(36).slice(-5)}${counter.toString(36)}`.slice(0, 32);
}

export function cursorColor(userId: string): string {
  let hash = 0;
  for (const character of userId) {
    hash = (hash * 31 + character.charCodeAt(0)) >>> 0;
  }
  return `hsl(${hash % 360} 85% 60%)`;
}

function strokePath(painter: Painter, points: Point[], scale: number, width: number): void {
  if (points.length === 1) {
    painter.beginPath();
    painter.arc(points[0][0] * scale, points[0][1] * scale, (width * scale) / 2, 0, Math.PI * 2);
    painter.fill();
    return;
  }
  painter.beginPath();
  painter.moveTo(points[0][0] * scale, points[0][1] * scale);
  for (const [x, y] of points.slice(1)) {
    painter.lineTo(x * scale, y * scale);
  }
  painter.stroke();
}

function arrowHead(painter: Painter, from: Point, to: Point, scale: number, width: number): void {
  const angle = Math.atan2(to[1] - from[1], to[0] - from[0]);
  const length = Math.max(12, width * 3) * scale;
  painter.beginPath();
  painter.moveTo(to[0] * scale, to[1] * scale);
  painter.lineTo(to[0] * scale - length * Math.cos(angle - Math.PI / 7), to[1] * scale - length * Math.sin(angle - Math.PI / 7));
  painter.moveTo(to[0] * scale, to[1] * scale);
  painter.lineTo(to[0] * scale - length * Math.cos(angle + Math.PI / 7), to[1] * scale - length * Math.sin(angle + Math.PI / 7));
  painter.stroke();
}

export function paintOp(painter: Painter, op: DrawnOp, scale: number): void {
  painter.save();
  painter.lineCap = "round";
  painter.lineJoin = "round";
  if (op.kind === "stroke") {
    painter.strokeStyle = op.color;
    painter.fillStyle = op.color;
    painter.lineWidth = op.width * scale;
    if (op.tool === "highlighter") {
      painter.globalAlpha = 0.35;
      painter.lineWidth = op.width * 3 * scale;
    }
    if (op.tool === "eraser") {
      painter.globalCompositeOperation = "destination-out";
      painter.lineWidth = op.width * 4 * scale;
    }
    if (op.points.length > 0) {
      strokePath(painter, op.points, scale, painter.lineWidth / scale);
    }
  } else if (op.kind === "shape") {
    painter.strokeStyle = op.color;
    painter.lineWidth = op.width * scale;
    const [fx, fy] = op.from;
    const [tx, ty] = op.to;
    painter.beginPath();
    if (op.shape === "rect") {
      painter.rect(Math.min(fx, tx) * scale, Math.min(fy, ty) * scale, Math.abs(tx - fx) * scale, Math.abs(ty - fy) * scale);
      painter.stroke();
    } else if (op.shape === "ellipse") {
      painter.ellipse(((fx + tx) / 2) * scale, ((fy + ty) / 2) * scale, (Math.abs(tx - fx) / 2) * scale, (Math.abs(ty - fy) / 2) * scale, 0, 0, Math.PI * 2);
      painter.stroke();
    } else {
      painter.moveTo(fx * scale, fy * scale);
      painter.lineTo(tx * scale, ty * scale);
      painter.stroke();
      if (op.shape === "arrow") {
        arrowHead(painter, op.from, op.to, scale, op.width);
      }
    }
  } else {
    painter.fillStyle = op.color;
    painter.font = `600 ${op.size * scale}px system-ui, sans-serif`;
    painter.textBaseline = "top";
    painter.fillText(op.text, op.at[0] * scale, op.at[1] * scale);
  }
  painter.restore();
}

export function paintItems(painter: Painter, items: BoardItem[], scale: number): void {
  for (const item of items) {
    paintOp(painter, item.op, scale);
  }
}
