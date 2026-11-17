import assert from "node:assert/strict";
import { test } from "node:test";
import { CLOSED_GATE, GATE_HOLD_MS, isFresh, stepGate, transmits } from "../src/lib/voiceGate.ts";

const THRESHOLD = 0.02;

test("the gate opens on speech and closes after the 180 ms hold below the threshold", () => {
  assert.equal(GATE_HOLD_MS, 180);
  let gate = stepGate(CLOSED_GATE, 0.001, THRESHOLD, 0);
  assert.equal(gate.open, false);
  gate = stepGate(gate, 0.05, THRESHOLD, 20);
  assert.deepEqual(gate, { open: true, loudAt: 20 });
  for (let now = 40; now < 20 + GATE_HOLD_MS; now += 20) {
    gate = stepGate(gate, 0.001, THRESHOLD, now);
    assert.equal(gate.open, true, `still open at ${now} ms`);
  }
  gate = stepGate(gate, 0.001, THRESHOLD, 20 + GATE_HOLD_MS);
  assert.equal(gate.open, false);
  gate = stepGate(gate, 0.02, THRESHOLD, 500);
  assert.equal(gate.open, true);
  gate = stepGate(gate, 0.019, THRESHOLD, 600);
  assert.equal(gate.open, true);
  gate = stepGate(gate, 0.03, THRESHOLD, 650);
  gate = stepGate(gate, 0, THRESHOLD, 829);
  assert.equal(gate.open, true);
  gate = stepGate(gate, 0, THRESHOLD, 830);
  assert.equal(gate.open, false);
});

test("broken levels never open the gate and a zero threshold always does", () => {
  assert.equal(stepGate(CLOSED_GATE, Number.NaN, THRESHOLD, 0).open, false);
  assert.equal(stepGate(CLOSED_GATE, Number.POSITIVE_INFINITY, THRESHOLD, 0).open, false);
  assert.equal(stepGate(CLOSED_GATE, 0, 0, 0).open, true);
  assert.equal(stepGate(CLOSED_GATE, 0.4, 0.5, 0).open, false);
});

test("the microphone is sent only while transmitting, with the gate failing open", () => {
  const base = { transmitting: true, activation: true, gateOpen: false, fresh: true, playing: false };
  assert.equal(transmits(base), false);
  assert.equal(transmits({ ...base, gateOpen: true }), true);
  assert.equal(transmits({ ...base, fresh: false }), true);
  assert.equal(transmits({ ...base, playing: true }), true);
  assert.equal(transmits({ ...base, activation: false }), true);
  assert.equal(transmits({ ...base, transmitting: false, gateOpen: true, playing: true }), false);
  assert.equal(isFresh(null, 0), false);
  assert.equal(isFresh(100, 1_100), true);
  assert.equal(isFresh(100, 1_101), false);
});
