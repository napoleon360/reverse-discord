export type SwipeAxis = "pending" | "horizontal" | "vertical";

export type Point = { x: number; y: number };

export const AXIS_LOCK_PX = 12;
export const HORIZONTAL_RATIO = 1.6;
export const REPLY_TRIGGER_PX = 64;
export const REPLY_MAX_PX = 96;
export const EDGE_ZONE_PX = 28;
export const DRAWER_TRIGGER_PX = 72;

export function lockAxis(start: Point, current: Point): SwipeAxis {
  const dx = Math.abs(current.x - start.x);
  const dy = Math.abs(current.y - start.y);
  if (dx < AXIS_LOCK_PX && dy < AXIS_LOCK_PX) {
    return "pending";
  }
  return dx >= dy * HORIZONTAL_RATIO ? "horizontal" : "vertical";
}

export function settleAxis(previous: SwipeAxis, start: Point, current: Point): SwipeAxis {
  return previous === "pending" ? lockAxis(start, current) : previous;
}

export function replyOffset(axis: SwipeAxis, dx: number): number {
  if (axis !== "horizontal" || dx <= 0) {
    return 0;
  }
  if (dx <= REPLY_TRIGGER_PX) {
    return Math.round(dx);
  }
  const extra = (dx - REPLY_TRIGGER_PX) * 0.35;
  return Math.round(Math.min(REPLY_MAX_PX, REPLY_TRIGGER_PX + extra));
}

export function replyProgress(axis: SwipeAxis, dx: number): number {
  const offset = replyOffset(axis, dx);
  return Math.min(1, offset / REPLY_TRIGGER_PX);
}

export function replyTriggered(axis: SwipeAxis, dx: number): boolean {
  return axis === "horizontal" && dx >= REPLY_TRIGGER_PX;
}

export function fromLeftEdge(start: Point): boolean {
  return start.x >= 0 && start.x <= EDGE_ZONE_PX;
}

export type DrawerIntent = "open" | "close" | null;

export function drawerIntent(open: boolean, start: Point, end: Point, axis: SwipeAxis): DrawerIntent {
  if (axis !== "horizontal") {
    return null;
  }
  const dx = end.x - start.x;
  if (!open && fromLeftEdge(start) && dx >= DRAWER_TRIGGER_PX) {
    return "open";
  }
  if (open && dx <= -DRAWER_TRIGGER_PX) {
    return "close";
  }
  return null;
}

export function messageIdOf(elementId: string): string | null {
  const found = /^message-(\d{1,20})$/.exec(elementId);
  return found === null ? null : found[1];
}
