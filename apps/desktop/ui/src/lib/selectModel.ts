export type SelectOption<T> = { value: T; label: string; disabled?: boolean; hint?: string; emoji?: string };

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

export type SelectPlacement = { top: number; left: number; width: number; maxHeight: number; above: boolean };

export function placeList(
  anchor: { top: number; bottom: number; left: number; width: number },
  viewport: { width: number; height: number },
  wanted: number,
  gap = 4,
  margin = 8,
): SelectPlacement {
  const below = viewport.height - anchor.bottom - gap - margin;
  const over = anchor.top - gap - margin;
  const above = below < Math.min(wanted, 160) && over > below;
  const room = Math.max(above ? over : below, 96);
  const maxHeight = Math.min(wanted, room);
  const width = Math.min(Math.max(anchor.width, 160), viewport.width - margin * 2);
  const left = Math.min(Math.max(anchor.left, margin), Math.max(viewport.width - width - margin, margin));
  const top = above ? Math.max(anchor.top - gap - maxHeight, margin) : anchor.bottom + gap;
  return { top, left, width, maxHeight, above };
}
