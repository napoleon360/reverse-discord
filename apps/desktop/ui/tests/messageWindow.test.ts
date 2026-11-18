import assert from "node:assert/strict";
import { test } from "node:test";
import {
  LATEST,
  WINDOW_MAX,
  WINDOW_STEP,
  around,
  earlier,
  firstAtOrAfter,
  frozen,
  lastAtOrBefore,
  later,
  spanOf,
} from "../src/lib/messageWindow.ts";

function ids(count: number, from = 1000): string[] {
  return Array.from({ length: count }, (_, index) => String(from + index * 3));
}

test("short histories are rendered whole whatever the frame", () => {
  const list = ids(WINDOW_MAX);
  assert.deepEqual(spanOf(list, LATEST), { start: 0, end: WINDOW_MAX });
  assert.deepEqual(spanOf(list, around(list, 10)), { start: 0, end: WINDOW_MAX });
  assert.deepEqual(spanOf([], LATEST), { start: 0, end: 0 });
});

test("the latest frame keeps the newest messages", () => {
  const list = ids(400);
  assert.deepEqual(spanOf(list, LATEST), { start: 280, end: 400 });
});

test("a range frame is stable when older messages are prepended or newer appended", () => {
  const list = ids(300, 10_000);
  const frame = around(list, 150);
  const span = spanOf(list, frame);
  assert.equal(span.end - span.start, WINDOW_MAX);
  const grown = [...ids(50, 1000), ...list, ...ids(20, 99_000)];
  const moved = spanOf(grown, frame);
  assert.equal(moved.start, span.start + 50);
  assert.equal(moved.end, span.end + 50);
});

test("stepping earlier and later moves by one step and reaches the newest as latest", () => {
  const list = ids(400);
  const top = spanOf(list, around(list, 0));
  assert.deepEqual(top, { start: 0, end: WINDOW_MAX });
  const down = spanOf(list, later(list, top));
  assert.deepEqual(down, { start: WINDOW_STEP, end: WINDOW_MAX + WINDOW_STEP });
  const back = spanOf(list, earlier(list, down));
  assert.deepEqual(back, top);
  assert.deepEqual(later(list, spanOf(list, around(list, 390))), LATEST);
});

test("deleted boundaries fall back to the nearest remaining messages", () => {
  const list = ids(300);
  const frame = around(list, 100);
  const span = spanOf(list, frame);
  const trimmed = list.filter((_, index) => index !== span.start && index !== span.end - 1);
  const after = spanOf(trimmed, frame);
  assert.equal(after.start, span.start);
  assert.equal(after.end, span.end - 2);
  const emptied = list.filter((_, index) => index < span.start || index >= span.end);
  const fallback = spanOf(emptied, frame);
  assert.equal(fallback.end - fallback.start, WINDOW_MAX);
});

test("freezing keeps the current span, and the binary searches agree with the list", () => {
  const list = ids(200);
  const span = spanOf(list, LATEST);
  assert.deepEqual(spanOf([...list, ...ids(5, 999_999)], frozen(list, span)), span);
  assert.equal(firstAtOrAfter(list, list[37]), 37);
  assert.equal(firstAtOrAfter(list, String(Number(list[37]) + 1)), 38);
  assert.equal(lastAtOrBefore(list, String(Number(list[37]) + 1)), 37);
  assert.equal(lastAtOrBefore(list, "1"), -1);
  assert.equal(firstAtOrAfter(list, "99999999999"), list.length);
});
