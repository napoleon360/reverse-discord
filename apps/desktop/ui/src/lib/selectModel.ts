export type SelectOption<T> = {
  value: T;
  label: string;
  disabled?: boolean;
  hint?: string;
  emoji?: string;
  paths?: readonly string[];
};

export type SelectAction =
  | "open"
  | "close"
  | "commit"
  | "commit-leave"
  | "next"
  | "previous"
  | "first"
  | "last"
  | "page-down"
  | "page-up"
  | "type";

export type SelectKey = { key: string; altKey?: boolean; ctrlKey?: boolean; metaKey?: boolean };

export const SELECT_PAGE = 8;
export const TYPEAHEAD_RESET_MS = 700;

type Pickable = { disabled?: boolean };

function usable(option: Pickable | undefined): boolean {
  return option !== undefined && option.disabled !== true;
}

export function indexOfValue<T>(options: readonly SelectOption<T>[], value: T): number {
  return options.findIndex((option) => Object.is(option.value, value));
}

export function edgeOption(options: readonly Pickable[], edge: "first" | "last"): number {
  if (edge === "first") {
    return options.findIndex(usable);
  }
  for (let index = options.length - 1; index >= 0; index -= 1) {
    if (usable(options[index])) {
      return index;
    }
  }
  return -1;
}

export function stepOption(options: readonly Pickable[], current: number, delta: number): number {
  if (options.length === 0) {
    return -1;
  }
  if (current < 0 || current >= options.length) {
    return edgeOption(options, delta >= 0 ? "first" : "last");
  }
  const direction = delta >= 0 ? 1 : -1;
  let remaining = Math.abs(delta);
  let index = current;
  let landed = current;
  while (remaining > 0) {
    index += direction;
    if (index < 0 || index >= options.length) {
      break;
    }
    if (usable(options[index])) {
      landed = index;
      remaining -= 1;
    }
  }
  return usable(options[landed]) ? landed : edgeOption(options, direction > 0 ? "last" : "first");
}

export function foldLabel(value: string): string {
  return value
    .normalize("NFD")
    .replace(/[̀-ͯ]/g, "")
    .toLowerCase();
}

export function typeahead(options: readonly SelectOption<unknown>[], query: string, from: number): number {
  const folded = foldLabel(query);
  if (folded === "" || options.length === 0) {
    return -1;
  }
  const repeated = folded.length > 1 && [...folded].every((char) => char === folded[0]);
  const needle = repeated ? folded[0] : folded;
  const start = repeated || folded.length === 1 ? from + 1 : Math.max(from, 0);
  for (let offset = 0; offset < options.length; offset += 1) {
    const index = (((start + offset) % options.length) + options.length) % options.length;
    const option = options[index];
    if (usable(option) && foldLabel(option.label).trimStart().startsWith(needle)) {
      return index;
    }
  }
  return -1;
}

export function printable(key: string): boolean {
  return [...key].length === 1 && key.trim() !== "";
}

export function selectAction(event: SelectKey, open: boolean): SelectAction | null {
  if (event.ctrlKey === true || event.metaKey === true) {
    return null;
  }
  switch (event.key) {
    case "ArrowDown":
      return open ? (event.altKey === true ? null : "next") : "open";
    case "ArrowUp":
      return open ? (event.altKey === true ? "commit" : "previous") : "open";
    case "Enter":
    case " ":
      return open ? "commit" : "open";
    case "Escape":
      return open ? "close" : null;
    case "Tab":
      return open ? "commit-leave" : null;
    case "Home":
      return open ? "first" : null;
    case "End":
      return open ? "last" : null;
    case "PageDown":
      return open ? "page-down" : null;
    case "PageUp":
      return open ? "page-up" : null;
    default:
      return printable(event.key) && event.altKey !== true ? "type" : null;
  }
}

export const SELECT_GAP = 4;
export const SELECT_MARGIN = 8;
export const SELECT_WIDTH_MIN = 160;
export const SELECT_HEIGHT_MIN = 96;

export type SelectPlacement = {
  top: number | null;
  bottom: number | null;
  left: number;
  width: number;
  maxHeight: number;
  above: boolean;
};

export function placeList(
  anchor: { top: number; bottom: number; left: number; width: number },
  viewport: { width: number; height: number },
  wanted: number,
  content: number = wanted,
): SelectPlacement {
  const needed = Math.min(wanted, content > 0 ? content : wanted);
  const below = viewport.height - anchor.bottom - SELECT_GAP - SELECT_MARGIN;
  const over = anchor.top - SELECT_GAP - SELECT_MARGIN;
  const above = below < needed && over > below;
  const maxHeight = Math.min(wanted, Math.max(above ? over : below, SELECT_HEIGHT_MIN));
  const width = Math.min(Math.max(anchor.width, SELECT_WIDTH_MIN), Math.max(viewport.width - SELECT_MARGIN * 2, 0));
  const left = Math.min(Math.max(anchor.left, SELECT_MARGIN), Math.max(viewport.width - width - SELECT_MARGIN, SELECT_MARGIN));
  return {
    top: above ? null : anchor.bottom + SELECT_GAP,
    bottom: above ? viewport.height - anchor.top + SELECT_GAP : null,
    left,
    width,
    maxHeight,
    above,
  };
}

export function clippedBy(
  anchor: { top: number; bottom: number; left: number; right: number },
  frame: { top: number; bottom: number; left: number; right: number },
): boolean {
  return anchor.bottom <= frame.top || anchor.top >= frame.bottom || anchor.right <= frame.left || anchor.left >= frame.right;
}
