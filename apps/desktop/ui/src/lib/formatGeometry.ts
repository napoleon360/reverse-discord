import type { FormatTarget } from "./formatKeys";

export type CaretPoint = { x: number; y: number; height: number };

export type BarPlacement = { left: number; top: number; below: boolean };

const COPIED = [
  "boxSizing",
  "width",
  "borderTopWidth",
  "borderRightWidth",
  "borderBottomWidth",
  "borderLeftWidth",
  "borderStyle",
  "paddingTop",
  "paddingRight",
  "paddingBottom",
  "paddingLeft",
  "fontStyle",
  "fontVariant",
  "fontWeight",
  "fontStretch",
  "fontSize",
  "lineHeight",
  "fontFamily",
  "textAlign",
  "textTransform",
  "textIndent",
  "letterSpacing",
  "wordSpacing",
  "tabSize",
] as const;

export function caretPoint(field: FormatTarget, index: number): CaretPoint {
  const single = field instanceof HTMLInputElement;
  const style = getComputedStyle(field);
  const mirror = document.createElement("div");
  for (const name of COPIED) {
    mirror.style[name] = style[name];
  }
  mirror.style.position = "fixed";
  mirror.style.top = "0";
  mirror.style.left = "-10000px";
  mirror.style.visibility = "hidden";
  mirror.style.whiteSpace = single ? "pre" : "pre-wrap";
  mirror.style.overflowWrap = single ? "normal" : "break-word";
  mirror.style.overflow = "hidden";
  mirror.style.height = "auto";
  mirror.textContent = field.value.slice(0, index);
  const marker = document.createElement("span");
  marker.textContent = field.value.slice(index, index + 1) || ".";
  mirror.append(marker);
  document.body.append(mirror);
  const box = field.getBoundingClientRect();
  const borderTop = Number.parseFloat(style.borderTopWidth) || 0;
  const borderLeft = Number.parseFloat(style.borderLeftWidth) || 0;
  const fontSize = Number.parseFloat(style.fontSize) || 16;
  const lineHeight = Number.parseFloat(style.lineHeight) || fontSize * 1.375;
  const point = {
    x: box.left + borderLeft + marker.offsetLeft - field.scrollLeft,
    y: box.top + borderTop + marker.offsetTop - field.scrollTop,
    height: lineHeight,
  };
  mirror.remove();
  return point;
}

export function clampNumber(value: number, low: number, high: number): number {
  return Math.min(Math.max(value, low), Math.max(low, high));
}

export function placeBar(
  field: DOMRect,
  start: CaretPoint,
  end: CaretPoint,
  bar: { width: number; height: number },
  viewport: { width: number; height: number },
  touch: boolean,
): BarPlacement {
  const margin = viewport.width < 768 ? 16 : 8;
  const gap = 8;
  const top = clampNumber(Math.min(start.y, end.y), field.top, field.bottom);
  const bottom = clampNumber(Math.max(start.y, end.y) + end.height, field.top, field.bottom);
  const sameLine = Math.abs(start.y - end.y) < 1;
  const anchor = sameLine ? (start.x + end.x) / 2 : start.x;
  const left = clampNumber(anchor - bar.width / 2, margin, viewport.width - bar.width - margin);
  const roomAbove = top - gap - bar.height >= margin;
  const roomBelow = bottom + gap + bar.height <= viewport.height - margin;
  const below = touch ? roomBelow || !roomAbove : !roomAbove && roomBelow;
  const wanted = below ? bottom + gap : top - gap - bar.height;
  return { left, top: clampNumber(wanted, margin, viewport.height - bar.height - margin), below };
}
