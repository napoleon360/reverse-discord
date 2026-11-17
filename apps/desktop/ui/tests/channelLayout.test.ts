import assert from "node:assert/strict";
import { test } from "node:test";
import type { Channel } from "../src/lib/api.ts";
import { applyPlacements, groups, nudge, planMove, spotOf } from "../src/lib/channelLayout.ts";
import { pollDraftError, pollShare } from "../src/lib/pollMath.ts";

function channel(id: string, kind: Channel["kind"], parent: string | null, position: number): Channel {
  return { id, guild_id: "1", name: `salon-${id}`, kind, parent_id: parent, position };
}

const LAYOUT: Channel[] = [
  channel("10", "category", null, 0),
  channel("11", "category", null, 1),
  channel("20", "text", null, 0),
  channel("21", "voice", null, 1),
  channel("30", "text", "10", 0),
  channel("31", "text", "10", 1),
  channel("32", "voice", "10", 2),
  channel("40", "text", "11", 0),
];

function order(channels: Channel[]): string[][] {
  return groups(channels).map((group) => group.channels.map((entry) => entry.id));
}

test("a channel moves inside its category with one placement per changed row", () => {
  const placements = planMove(LAYOUT, "32", { parentId: "10", index: 0 });
  assert.deepEqual(placements, [
    { id: "32", position: 0 },
    { id: "30", position: 1 },
    { id: "31", position: 2 },
  ]);
  assert.deepEqual(order(applyPlacements(LAYOUT, placements))[1], ["32", "30", "31"]);
  assert.deepEqual(planMove(LAYOUT, "31", { parentId: "10", index: 1 }), []);
});

test("a channel dropped in another category renumbers both groups and changes its parent", () => {
  const placements = planMove(LAYOUT, "30", { parentId: "11", index: 1 });
  assert.deepEqual(placements, [
    { id: "30", position: 1, parent_id: "11" },
    { id: "31", position: 0 },
    { id: "32", position: 1 },
  ]);
  const moved = applyPlacements(LAYOUT, placements);
  assert.deepEqual(order(moved), [["20", "21"], ["31", "32"], ["40", "30"]]);
  const loose = planMove(LAYOUT, "40", { parentId: null, index: 0 });
  assert.deepEqual(loose[0], { id: "40", position: 0, parent_id: null });
  assert.deepEqual(order(applyPlacements(LAYOUT, loose))[2], []);
  assert.deepEqual(planMove(LAYOUT, "40", { parentId: "99", index: 0 }), []);
});

test("categories only reorder among categories", () => {
  const placements = planMove(LAYOUT, "11", { parentId: "10", index: 0 });
  assert.deepEqual(placements, [
    { id: "11", position: 0 },
    { id: "10", position: 1 },
  ]);
  assert.deepEqual(order(applyPlacements(LAYOUT, placements)).slice(1), [["40"], ["30", "31", "32"]]);
});

test("keyboard nudges cross category boundaries and stop at the ends", () => {
  assert.deepEqual(spotOf(LAYOUT, "31"), { parentId: "10", index: 1 });
  assert.deepEqual(nudge(LAYOUT, "21", 1), { parentId: "10", index: 0 });
  assert.deepEqual(nudge(LAYOUT, "30", -1), { parentId: null, index: 2 });
  assert.deepEqual(nudge(LAYOUT, "32", 1), { parentId: "11", index: 0 });
  assert.equal(nudge(LAYOUT, "20", -1), null);
  assert.equal(nudge(LAYOUT, "40", 1), null);
  assert.deepEqual(nudge(LAYOUT, "10", 1), { parentId: null, index: 1 });
  assert.equal(nudge(LAYOUT, "11", 1), null);
  const down = nudge(LAYOUT, "21", 1);
  assert.ok(down !== null);
  assert.deepEqual(order(applyPlacements(LAYOUT, planMove(LAYOUT, "21", down)))[1], ["21", "30", "31", "32"]);
});

test("poll shares round against voters and drafts follow the server limits", () => {
  assert.equal(pollShare(0, 0), 0);
  assert.equal(pollShare(1, 3), 33);
  assert.equal(pollShare(2, 3), 67);
  assert.equal(pollShare(5, 4), 100);
  assert.equal(pollDraftError("Quand ?", ["Lundi", "Mardi", ""]), null);
  assert.match(pollDraftError(" ", ["a", "b"]) ?? "", /question/);
  assert.match(pollDraftError("q", ["a", " "]) ?? "", /2 à 10/);
  assert.match(pollDraftError("q", ["a", "a"]) ?? "", /différentes/);
  assert.match(pollDraftError("q", ["a", "é".repeat(56)]) ?? "", /55/);
  assert.equal(pollDraftError("é".repeat(300), ["a", "b"]), null);
});
