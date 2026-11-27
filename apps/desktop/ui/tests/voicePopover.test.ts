import assert from "node:assert/strict";
import test from "node:test";
import {
  COMPACT_MAX_HEIGHT,
  LARGE_MAX_HEIGHT,
  PING_FLOOR_MS,
  PING_HISTORY,
  POPOVER_GAP,
  POPOVER_MARGIN,
  POPOVER_WIDTHS,
  isCompact,
  nearestPoint,
  nextPopover,
  noisePatch,
  pingCeiling,
  pingSummary,
  placeLabel,
  popoverFrame,
  pushSample,
  signalOf,
  sparkline,
  voiceStatus,
} from "../src/lib/voicePopover.ts";
import type { Box } from "../src/lib/voicePopover.ts";

const DESKTOP = { width: 1280, height: 860 };
const DOCK = { left: 80, top: 702, right: 320, bottom: 794 };
const COLUMN_RIGHT = 328;

function overlaps(first: Box, second: Box): boolean {
  return first.left < second.right && second.left < first.right && first.top < second.bottom && second.top < first.bottom;
}

test("only one popover is open at a time and the same trigger closes it", () => {
  assert.equal(nextPopover("none", "soundboard"), "soundboard");
  assert.equal(nextPopover("soundboard", "connection"), "connection");
  assert.equal(nextPopover("connection", "connection"), "none");
  assert.equal(nextPopover("audio", "activities"), "activities");
  assert.equal(nextPopover("activities", "none"), "none");
  assert.equal(isCompact("connection"), true);
  assert.equal(isCompact("audio"), true);
  assert.equal(isCompact("soundboard"), false);
  assert.equal(isCompact("screen"), false);
});

test("large popovers open beside the channel column, aligned with the bottom of the dock", () => {
  const frame = popoverFrame("soundboard", DOCK, COLUMN_RIGHT, DESKTOP);
  assert.equal(frame.side, "beside");
  assert.equal(frame.left, COLUMN_RIGHT + POPOVER_GAP);
  assert.equal(frame.bottom, DESKTOP.height - DOCK.bottom);
  assert.equal(frame.width, POPOVER_WIDTHS.soundboard);
  assert.equal(frame.maxHeight, LARGE_MAX_HEIGHT);
  const box = {
    left: frame.left,
    right: frame.left + frame.width,
    bottom: DESKTOP.height - frame.bottom,
    top: DESKTOP.height - frame.bottom - frame.maxHeight,
  };
  assert.equal(overlaps(box, { left: 72, right: COLUMN_RIGHT, top: 0, bottom: DESKTOP.height }), false);
  assert.ok(box.top >= POPOVER_MARGIN);
});

test("compact popovers stay short and narrow", () => {
  const frame = popoverFrame("connection", DOCK, COLUMN_RIGHT, DESKTOP);
  assert.equal(frame.side, "beside");
  assert.equal(frame.maxHeight, COMPACT_MAX_HEIGHT);
  assert.ok(frame.width >= 260 && frame.width <= 300);
  const short = popoverFrame("audio", { left: 80, top: 300, right: 320, bottom: 392 }, COLUMN_RIGHT, {
    width: 1280,
    height: 480,
  });
  assert.equal(short.maxHeight, Math.floor(480 * 0.45));
});

test("a narrow window shrinks the popover instead of covering the channel column", () => {
  const frame = popoverFrame("soundboard", DOCK, COLUMN_RIGHT, { width: 640, height: 860 });
  assert.equal(frame.side, "beside");
  assert.equal(frame.left, COLUMN_RIGHT + POPOVER_GAP);
  assert.equal(frame.width, 640 - COLUMN_RIGHT - POPOVER_GAP - POPOVER_MARGIN);
});

test("without room beside the column, the popover opens above the dock inside the viewport", () => {
  const phone = { width: 390, height: 844 };
  const dock = { left: 78, top: 600, right: 382, bottom: 712 };
  const frame = popoverFrame("soundboard", dock, null, phone);
  assert.equal(frame.side, "above");
  assert.equal(frame.width, phone.width - 2 * POPOVER_MARGIN);
  assert.equal(frame.left, POPOVER_MARGIN);
  assert.equal(frame.bottom, phone.height - dock.top + POPOVER_GAP);
  assert.equal(frame.maxHeight, Math.min(LARGE_MAX_HEIGHT, dock.top - POPOVER_GAP - POPOVER_MARGIN));
  const low = popoverFrame("soundboard", { left: 78, top: 300, right: 382, bottom: 412 }, null, phone);
  assert.equal(low.maxHeight, 300 - POPOVER_GAP - POPOVER_MARGIN);
  const compact = popoverFrame("connection", dock, null, phone);
  assert.equal(compact.left, dock.left);
  assert.ok(compact.left + compact.width <= phone.width - POPOVER_MARGIN);
  const tight = popoverFrame("activities", DOCK, 1200, DESKTOP);
  assert.equal(tight.side, "above");
});

test("the connection label follows the link, including a reconnection", () => {
  const base = { connected: true, reconnecting: false, transport: "direct", mode: "p2p", link: null } as const;
  assert.deepEqual(voiceStatus(base), { label: "Voix connectée", tone: "ok" });
  assert.deepEqual(voiceStatus({ ...base, connected: false }), { label: "Connexion…", tone: "pending" });
  assert.deepEqual(voiceStatus({ ...base, connected: false, reconnecting: true }), {
    label: "Reconnexion…",
    tone: "pending",
  });
  assert.deepEqual(voiceStatus({ ...base, mode: "sfu", link: "failed" }), { label: "Liaison interrompue", tone: "bad" });
  assert.deepEqual(voiceStatus({ ...base, mode: "sfu", link: "connecting", reconnecting: true }), {
    label: "Reconnexion…",
    tone: "pending",
  });
  assert.deepEqual(voiceStatus({ ...base, mode: "sfu", link: "failed", transport: "relay" }), {
    label: "Voix connectée",
    tone: "ok",
  });
});

test("network bars turn yellow on latency and red on errors", () => {
  assert.deepEqual(signalOf("ok", "good"), { bars: 3, tone: "ok" });
  assert.deepEqual(signalOf("ok", null), { bars: 3, tone: "ok" });
  assert.deepEqual(signalOf("ok", "fair"), { bars: 2, tone: "pending" });
  assert.deepEqual(signalOf("ok", "poor"), { bars: 1, tone: "bad" });
  assert.deepEqual(signalOf("pending", "good"), { bars: 2, tone: "pending" });
  assert.deepEqual(signalOf("bad", "good"), { bars: 1, tone: "bad" });
});

test("the ping history keeps the last samples and summarises them", () => {
  let history: number[] = [];
  history = pushSample(history, null);
  history = pushSample(history, Number.NaN);
  history = pushSample(history, -4);
  assert.deepEqual(history, []);
  for (let index = 0; index < PING_HISTORY + 5; index += 1) {
    history = pushSample(history, index);
  }
  assert.equal(history.length, PING_HISTORY);
  assert.equal(history[0], 5);
  assert.deepEqual(pingSummary([]), { last: null, average: null, peak: null });
  assert.deepEqual(pingSummary([10, 20, 60]), { last: 60, average: 30, peak: 60 });
  assert.equal(pingCeiling(null), PING_FLOOR_MS);
  assert.equal(pingCeiling(12), PING_FLOOR_MS);
  assert.equal(pingCeiling(51), 75);
  assert.equal(pingCeiling(140), 150);
});

test("the sparkline is drawn right-aligned inside its box", () => {
  assert.deepEqual(sparkline([], 256, 56), { line: "", area: "", points: [], ceiling: PING_FLOOR_MS });
  const chart = sparkline([25, 50], 256, 56);
  assert.equal(chart.ceiling, PING_FLOOR_MS);
  assert.equal(chart.points.length, 2);
  assert.equal(chart.points[1].x, 256);
  assert.equal(chart.points[1].y, 2);
  assert.equal(chart.points[0].y, 28);
  assert.ok(chart.line.startsWith("M"));
  assert.ok(chart.area.endsWith("Z"));
  for (const point of sparkline([400, 3, 90], 200, 40).points) {
    assert.ok(point.x >= 0 && point.x <= 200 && point.y >= 0 && point.y <= 40);
  }
  assert.equal(nearestPoint([], 10), null);
  assert.equal(nearestPoint([{ x: 0 }, { x: 50 }, { x: 100 }], 70), 1);
  assert.equal(nearestPoint([{ x: 0 }, { x: 50 }, { x: 100 }], 90), 2);
});

test("noise suppression from the dock switches to the custom profile when needed", () => {
  assert.deepEqual(noisePatch("custom", false), { noiseSuppression: false });
  assert.deepEqual(noisePatch("isolation", false), { inputProfile: "custom", noiseSuppression: false });
  assert.deepEqual(noisePatch("studio", true), { inputProfile: "custom", noiseSuppression: true });
});

test("the place line names the channel and the server, or the private call", () => {
  assert.equal(placeLabel("général", "Mon serveur", false), "général / Mon serveur");
  assert.equal(placeLabel(null, "Mon serveur", false), "Salon vocal / Mon serveur");
  assert.equal(placeLabel("général", null, false), "général");
  assert.equal(placeLabel("Bob", null, true), "Appel privé / Bob");
  assert.equal(placeLabel(null, null, true), "Appel privé / Appel");
});
