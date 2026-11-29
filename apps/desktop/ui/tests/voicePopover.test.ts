import assert from "node:assert/strict";
import test from "node:test";
import {
  COMPACT_MAX_HEIGHT,
  LARGE_MAX_HEIGHT,
  PING_FLOOR_MS,
  PING_HISTORY,
  PING_WINDOW_MS,
  POPOVER_GAP,
  POPOVER_MARGIN,
  POPOVER_WIDTHS,
  isCompact,
  latencyChart,
  nearestPoint,
  nextPopover,
  noisePatch,
  pingCeiling,
  pingSummary,
  pingTooltip,
  placeLabel,
  popoverFrame,
  pushPing,
  signalOf,
  voiceNode,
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
  assert.equal(isCompact("connection"), false);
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

test("compact popovers stay short and narrow, the connection popover has room for its tabs", () => {
  const frame = popoverFrame("audio", DOCK, COLUMN_RIGHT, DESKTOP);
  assert.equal(frame.side, "beside");
  assert.equal(frame.maxHeight, COMPACT_MAX_HEIGHT);
  assert.ok(frame.width >= 260 && frame.width <= 300);
  const connection = popoverFrame("connection", DOCK, COLUMN_RIGHT, DESKTOP);
  assert.equal(isCompact("connection"), false);
  assert.equal(connection.width, POPOVER_WIDTHS.connection);
  assert.ok(connection.maxHeight > COMPACT_MAX_HEIGHT && connection.maxHeight <= LARGE_MAX_HEIGHT);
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
  const compact = popoverFrame("audio", dock, null, phone);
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

test("the ping history keeps timed samples inside one minute and summarises them", () => {
  let history = pushPing([], null, 1_000);
  history = pushPing(history, Number.NaN, 2_000);
  history = pushPing(history, -4, 3_000);
  assert.deepEqual(history, []);
  for (let index = 0; index < PING_HISTORY + 5; index += 1) {
    history = pushPing(history, index, 10_000 + index * 1_000);
  }
  assert.equal(history.length, PING_HISTORY);
  assert.equal(history[0].ms, 5);
  const later = pushPing(history, 7, 10_000 + 34_000 + PING_WINDOW_MS + 1);
  assert.deepEqual(later, [{ at: 10_000 + 34_000 + PING_WINDOW_MS + 1, ms: 7 }]);
  assert.equal(pushPing(history, 7, 10_000 + 34_000 + PING_WINDOW_MS).length, 2);
  assert.deepEqual(pushPing([{ at: 5_000, ms: 3 }], 9, 4_000), [{ at: 4_000, ms: 9 }]);
  assert.deepEqual(pingSummary([]), { last: null, average: null, peak: null });
  assert.deepEqual(pingSummary([10, 20, 60]), { last: 60, average: 30, peak: 60 });
  assert.equal(pingCeiling(null), PING_FLOOR_MS);
  assert.equal(pingCeiling(12), PING_FLOOR_MS);
  assert.equal(pingCeiling(51), 75);
  assert.equal(pingCeiling(140), 150);
});

test("the latency chart has a time axis over the last minute and a millisecond scale", () => {
  const empty = latencyChart([], 60_000, 300, 72);
  assert.equal(empty.line, "");
  assert.equal(empty.points.length, 0);
  assert.deepEqual(empty.yTicks.map((tick) => tick.label), ["50 ms", "25 ms", "0 ms"]);
  assert.deepEqual(empty.xTicks.map((tick) => tick.label), ["-60 s", "-45 s", "-30 s", "-15 s", "maintenant"]);
  assert.deepEqual(empty.xTicks.map((tick) => tick.position), [0, 75, 150, 225, 300]);
  const now = 100_000;
  const chart = latencyChart(
    [
      { at: now - 90_000, ms: 900 },
      { at: now - 30_000, ms: 25 },
      { at: now, ms: 120 },
    ],
    now,
    300,
    72,
  );
  assert.equal(chart.points.length, 2, "samples older than a minute are not drawn");
  assert.equal(chart.ceiling, 125);
  assert.equal(chart.points[0].x, 150);
  assert.equal(chart.points[1].x, 300);
  assert.equal(chart.points[1].ms, 120);
  assert.ok(chart.points[1].y < chart.points[0].y, "a higher latency is drawn higher");
  assert.equal(chart.yTicks[0].position, 2);
  assert.equal(chart.yTicks[2].position, 70);
  assert.ok(chart.line.startsWith("M150 "));
  assert.ok(chart.area.endsWith("Z"));
  for (const point of chart.points) {
    assert.ok(point.x >= 0 && point.x <= 300 && point.y >= 0 && point.y <= 72);
  }
  assert.equal(nearestPoint([], 10), null);
  assert.equal(nearestPoint([{ x: 0 }, { x: 50 }, { x: 100 }], 70), 1);
  assert.equal(nearestPoint([{ x: 0 }, { x: 50 }, { x: 100 }], 90), 2);
});

test("the signal tooltip shows the latency in milliseconds or says why it cannot", () => {
  assert.equal(pingTooltip(true, false, 12.4), "12 ms");
  assert.equal(pingTooltip(true, false, 0), "0 ms");
  assert.equal(pingTooltip(true, false, null), "Latence en cours de mesure");
  assert.equal(pingTooltip(true, true, null), "Latence indisponible par le relais");
  assert.equal(pingTooltip(false, false, 40), "Connexion en cours");
});

test("the voice node names the transport and the host it goes through", () => {
  assert.deepEqual(voiceNode("sfu", "direct", "pi.local:50000", "https://pi.local"), {
    kind: "sfu",
    host: "pi.local:50000",
    label: "sfu · pi.local:50000",
  });
  assert.equal(voiceNode("p2p", "direct", null, "http://127.0.0.1:8080").label, "p2p · signalisation par 127.0.0.1:8080");
  assert.equal(voiceNode("sfu", "relay", "pi.local:50000", "https://pi.local").label, "relais · pi.local");
  assert.equal(voiceNode(null, "pending", null, "https://pi.local").kind, null);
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
