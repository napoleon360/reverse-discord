import assert from "node:assert/strict";
import { test } from "node:test";
import { captureSlot } from "../src/lib/captureSlot.ts";

type Capture = MediaStream & { stopped: number };

const capture = (): Capture => ({ stopped: 0 }) as Capture;

const slot = () => captureSlot((stream) => void ((stream as Capture).stopped += 1));

test("a camera or a microphone that opens after its screen was closed is stopped at once", async () => {
  const place = slot();
  const late = capture();
  const opening = Promise.withResolvers<MediaStream>();
  const asked = place.open(() => opening.promise);
  place.close();
  opening.resolve(late);
  assert.equal(await asked, null);
  assert.equal(late.stopped, 1);
  place.close();
  assert.equal(late.stopped, 1);
});

test("a capture kept by its screen is stopped once, when the screen closes or opens another one", async () => {
  const place = slot();
  const [first, second] = [capture(), capture()];
  assert.equal(await place.open(async () => first), first);
  assert.equal(first.stopped, 0);
  assert.equal(await place.open(async () => second), second);
  assert.deepEqual([first.stopped, second.stopped], [1, 0]);
  place.close();
  place.close();
  assert.deepEqual([first.stopped, second.stopped], [1, 1]);
});

test("of two openings asked in a row, only the last one keeps its capture", async () => {
  const place = slot();
  const [slow, quick] = [capture(), capture()];
  const opening = Promise.withResolvers<MediaStream>();
  const first = place.open(() => opening.promise);
  assert.equal(await place.open(async () => quick), quick);
  opening.resolve(slow);
  assert.equal(await first, null);
  assert.deepEqual([slow.stopped, quick.stopped], [1, 0]);
});

test("a refusal of the device goes through, and the next opening works", async () => {
  const place = slot();
  await assert.rejects(place.open(async () => Promise.reject(new Error("refused"))), /refused/);
  assert.equal(await place.open(async () => null), null);
  const next = capture();
  assert.equal(await place.open(async () => next), next);
});
