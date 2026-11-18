export const WINDOW_MAX = 120;
export const WINDOW_STEP = 40;
export const WINDOW_LEAD = 20;

export type Span = { start: number; end: number };

export type Frame = { kind: "latest" } | { kind: "range"; firstId: string; lastId: string };

export const LATEST: Frame = { kind: "latest" };

function compare(left: string, right: string): number {
  if (left.length !== right.length) {
    return left.length - right.length;
  }
  return left < right ? -1 : left > right ? 1 : 0;
}

export function firstAtOrAfter(ids: readonly string[], id: string): number {
  let low = 0;
  let high = ids.length;
  while (low < high) {
    const middle = (low + high) >> 1;
    if (compare(ids[middle], id) < 0) {
      low = middle + 1;
    } else {
      high = middle;
    }
  }
  return low;
}

export function lastAtOrBefore(ids: readonly string[], id: string): number {
  const index = firstAtOrAfter(ids, id);
  return index < ids.length && ids[index] === id ? index : index - 1;
}

export function spanOf(ids: readonly string[], frame: Frame): Span {
  const count = ids.length;
  if (count <= WINDOW_MAX || frame.kind === "latest") {
    return { start: Math.max(0, count - WINDOW_MAX), end: count };
  }
  const start = firstAtOrAfter(ids, frame.firstId);
  const end = lastAtOrBefore(ids, frame.lastId) + 1;
  if (end > start) {
    return { start, end: Math.min(end, start + WINDOW_MAX) };
  }
  const from = Math.max(0, Math.min(start, count - WINDOW_MAX));
  return { start: from, end: from + WINDOW_MAX };
}

function frameOf(ids: readonly string[], start: number, end: number): Frame {
  if (end >= ids.length) {
    return LATEST;
  }
  return { kind: "range", firstId: ids[start], lastId: ids[end - 1] };
}

export function frozen(ids: readonly string[], span: Span): Frame {
  if (span.end <= span.start) {
    return LATEST;
  }
  return { kind: "range", firstId: ids[span.start], lastId: ids[span.end - 1] };
}

export function around(ids: readonly string[], index: number, lead: number = WINDOW_MAX / 2): Frame {
  const count = ids.length;
  if (count <= WINDOW_MAX) {
    return LATEST;
  }
  const start = Math.max(0, Math.min(index - lead, count - WINDOW_MAX));
  return frameOf(ids, start, start + WINDOW_MAX);
}

export function earlier(ids: readonly string[], span: Span): Frame {
  const start = Math.max(0, span.start - WINDOW_STEP);
  return frameOf(ids, start, Math.min(ids.length, start + WINDOW_MAX));
}

export function later(ids: readonly string[], span: Span): Frame {
  const end = Math.min(ids.length, span.end + WINDOW_STEP);
  return frameOf(ids, Math.max(0, end - WINDOW_MAX), end);
}
