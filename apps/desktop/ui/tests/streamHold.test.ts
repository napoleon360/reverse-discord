import assert from "node:assert/strict";
import { test } from "node:test";
import { STREAM_HOLD_MS, holdDecision } from "../src/lib/streamHold.ts";

const live = { present: true, sameChannel: true, broadcasting: true };
const gone = { present: false, sameChannel: false, broadcasting: false };
const back = { present: true, sameChannel: true, broadcasting: false };
const elsewhere = { present: true, sameChannel: false, broadcasting: true };

test("a streamer who keeps streaming keeps the viewer and an explicit stop drops it", () => {
  assert.equal(holdDecision(live, null, 0), "keep");
  assert.equal(holdDecision(back, null, 0), "drop");
});

test("a gateway cut holds the stream for ten seconds and resumes it on return", () => {
  assert.equal(STREAM_HOLD_MS, 10_000);
  assert.equal(holdDecision(gone, null, 1_000), "hold");
  assert.equal(holdDecision(elsewhere, null, 1_000), "hold");
  assert.equal(holdDecision(gone, 1_000, 5_000), "hold");
  assert.equal(holdDecision(back, 1_000, 6_000), "hold");
  assert.equal(holdDecision(elsewhere, 1_000, 6_000), "hold");
  assert.equal(holdDecision(live, 1_000, 7_000), "resume");
  assert.equal(holdDecision(live, 1_000, 10_999), "resume");
  assert.equal(holdDecision(live, 1_000, 11_000), "drop");
  assert.equal(holdDecision(back, 1_000, 11_000), "drop");
  assert.equal(holdDecision(gone, 0, 60_000), "drop");
});
