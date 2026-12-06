import assert from "node:assert/strict";
import { test } from "node:test";
import { SELECT_GAP, SELECT_MARGIN, SELECT_WIDTH_MIN, clippedBy, placeList } from "../src/lib/selectModel.ts";

const DESKTOP = { width: 1440, height: 900 };
const PHONE = { width: 390, height: 844 };

test("a list opened under its trigger starts right below it and keeps its width", () => {
  const placed = placeList({ top: 200, bottom: 230, left: 403, width: 400 }, DESKTOP, 320, 190);
  assert.equal(placed.above, false);
  assert.equal(placed.top, 230 + SELECT_GAP);
  assert.equal(placed.bottom, null);
  assert.equal(placed.left, 403);
  assert.equal(placed.width, 400);
  assert.equal(placed.maxHeight, 320);
});

test("a short list opened over its trigger is anchored by its bottom edge, whatever its height", () => {
  for (const content of [190, 285, 320, 900]) {
    const placed = placeList({ top: 743, bottom: 773, left: 403, width: 400 }, DESKTOP, 320, content);
    assert.equal(placed.above, true, String(content));
    assert.equal(placed.top, null);
    assert.equal(placed.bottom, 900 - 743 + SELECT_GAP);
    assert.equal(placed.left, 403);
    assert.ok(placed.maxHeight <= 743 - SELECT_GAP - SELECT_MARGIN);
  }
});

test("a list that fits under its trigger stays there even near the bottom of the window", () => {
  const fits = placeList({ top: 700, bottom: 730, left: 20, width: 300 }, DESKTOP, 320, 150);
  assert.equal(fits.above, false);
  assert.equal(fits.top, 734);
  const tight = placeList({ top: 700, bottom: 730, left: 20, width: 300 }, DESKTOP, 320, 170);
  assert.equal(tight.above, true);
  const three = [671, 707, 743].map((top) => placeList({ top, bottom: top + 30, left: 403, width: 400 }, DESKTOP, 320, 190));
  for (const [index, placed] of three.entries()) {
    const top = [671, 707, 743][index] ?? 0;
    assert.equal(placed.above ? placed.bottom : placed.top, placed.above ? 900 - top + SELECT_GAP : top + 30 + SELECT_GAP);
  }
});

test("the list never leaves the window and never grows past it", () => {
  const wide = placeList({ top: 100, bottom: 144, left: 12, width: 366 }, PHONE, 320, 400);
  assert.equal(wide.width, 366);
  assert.equal(wide.left, 12);
  const overflowing = placeList({ top: 100, bottom: 144, left: 300, width: 200 }, PHONE, 320, 400);
  assert.equal(overflowing.left + overflowing.width, 390 - SELECT_MARGIN);
  const huge = placeList({ top: 100, bottom: 144, left: 0, width: 800 }, PHONE, 320, 400);
  assert.equal(huge.width, 390 - SELECT_MARGIN * 2);
  assert.equal(huge.left, SELECT_MARGIN);
  const narrow = placeList({ top: 100, bottom: 130, left: 40, width: 60 }, DESKTOP, 320, 100);
  assert.equal(narrow.width, SELECT_WIDTH_MIN);
  const cramped = placeList({ top: 60, bottom: 90, left: 40, width: 200 }, { width: 800, height: 150 }, 320, 300);
  assert.equal(cramped.above, false);
  assert.equal(cramped.maxHeight, 96);
});

test("a trigger scrolled out of its frame is reported as clipped", () => {
  const frame = { top: 60, bottom: 800, left: 330, right: 1190 };
  assert.equal(clippedBy({ top: 400, bottom: 430, left: 403, right: 803 }, frame), false);
  assert.equal(clippedBy({ top: 61, bottom: 91, left: 403, right: 803 }, frame), false);
  assert.equal(clippedBy({ top: 20, bottom: 50, left: 403, right: 803 }, frame), true);
  assert.equal(clippedBy({ top: 30, bottom: 60, left: 403, right: 803 }, frame), true);
  assert.equal(clippedBy({ top: 800, bottom: 830, left: 403, right: 803 }, frame), true);
  assert.equal(clippedBy({ top: 400, bottom: 430, left: 1190, right: 1300 }, frame), true);
});
