export type Point = { x: number; y: number };
export type Size = { width: number; height: number };
export type Box = { left: number; top: number; right: number; bottom: number };
export type Placement = { left: number; top: number };

export const MENU_MARGIN = 8;

function fit(start: number, length: number, limit: number, margin: number): number {
  const last = limit - margin - length;
  return Math.round(Math.max(margin, Math.min(start, last)));
}

export function placeMenu(anchor: Point, menu: Size, viewport: Size, margin = MENU_MARGIN): Placement {
  const overflowsRight = anchor.x + menu.width > viewport.width - margin;
  const overflowsBottom = anchor.y + menu.height > viewport.height - margin;
  const left = overflowsRight ? anchor.x - menu.width : anchor.x;
  const top = overflowsBottom ? anchor.y - menu.height : anchor.y;
  return {
    left: fit(left, menu.width, viewport.width, margin),
    top: fit(top, menu.height, viewport.height, margin),
  };
}

export function placeSubmenu(parent: Box, menu: Size, viewport: Size, margin = MENU_MARGIN): Placement {
  const fitsRight = parent.right + menu.width <= viewport.width - margin;
  const fitsLeft = parent.left - menu.width >= margin;
  const left = fitsRight || !fitsLeft ? parent.right : parent.left - menu.width;
  return {
    left: fit(left, menu.width, viewport.width, margin),
    top: fit(parent.top, menu.height, viewport.height, margin),
  };
}

export function stepIndex(count: number, current: number, key: string): number | null {
  if (count <= 0) {
    return null;
  }
  if (key === "Home") {
    return 0;
  }
  if (key === "End") {
    return count - 1;
  }
  if (key === "ArrowDown") {
    return current < 0 ? 0 : (current + 1) % count;
  }
  if (key === "ArrowUp") {
    return current < 0 ? count - 1 : (current + count - 1) % count;
  }
  return null;
}
