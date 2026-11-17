import assert from "node:assert/strict";
import { test } from "node:test";
import { BUILTIN_SOUNDS, SOUND_MAX_SECONDS, builtinSound, renderBuiltin } from "../src/lib/soundboard.ts";

test("the six built-in sounds are short, distinct and match the server catalogue", () => {
  assert.deepEqual(
    BUILTIN_SOUNDS.map((sound) => sound.key),
    ["airhorn", "applause", "drumroll", "chime", "tada", "sad-trombone"],
  );
  for (const sound of BUILTIN_SOUNDS) {
    assert.ok(sound.durationMs > 0 && sound.durationMs <= SOUND_MAX_SECONDS * 1000, sound.key);
    assert.equal(builtinSound(sound.key), sound);
  }
  assert.equal(builtinSound("vuvuzela"), null);
  assert.equal(renderBuiltin("vuvuzela"), null);
});

test("every built-in sound renders audible, bounded and deterministic samples", () => {
  for (const sound of BUILTIN_SOUNDS) {
    const samples = renderBuiltin(sound.key);
    assert.ok(samples !== null, sound.key);
    assert.equal(samples.length, Math.round((sound.durationMs / 1000) * 48_000), sound.key);
    let peak = 0;
    let energy = 0;
    for (const sample of samples) {
      assert.ok(Number.isFinite(sample), sound.key);
      peak = Math.max(peak, Math.abs(sample));
      energy += sample * sample;
    }
    assert.ok(Math.abs(peak - 0.8) < 1e-6, `${sound.key} peaks at ${peak}`);
    assert.ok(Math.sqrt(energy / samples.length) > 0.02, `${sound.key} is audible`);
    assert.deepEqual(renderBuiltin(sound.key), samples, `${sound.key} is deterministic`);
  }
});
