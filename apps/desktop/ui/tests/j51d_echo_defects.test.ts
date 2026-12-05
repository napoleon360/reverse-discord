import assert from "node:assert/strict";
import test from "node:test";
import { busiestHour, parseAfk, parseRecapScope, parseTimerDuration } from "../src/lib/companion.ts";
import { calculate, formatNumber, parseWhen, zoneLookup } from "../src/lib/echoMath.ts";

const NOW_MS = Date.UTC(2026, 11, 5, 12, 0, 0);
const NOW = NOW_MS / 1000;
const PARIS = "Europe/Paris";

function delay(input: string): number | null {
  const found = parseWhen(input, NOW_MS, PARIS);
  return found.ok ? found.at - NOW : null;
}

function value(source: string): number | null {
  const found = calculate(source);
  return found.ok ? found.value : null;
}

function failure(source: string): string | null {
  const found = calculate(source);
  return found.ok ? null : found.error;
}

test("E-02 and E-03: a reminder reads 1h30 and 18h30 as clock times but 23h as a duration", () => {
  assert.equal(parseTimerDuration("1h30"), 5_400);
  assert.equal(delay("1h30 thé"), 12 * 3_600 + 1_800);
  assert.equal(delay("18h30 thé"), 5 * 3_600 + 1_800);
  assert.equal(delay("23h thé"), 23 * 3_600);
});

test("E-04 and E-05: 25h is a duration, English moments are refused", () => {
  assert.equal(delay("25h thé"), 25 * 3_600);
  assert.equal(delay("in 2h tea"), null);
  assert.equal(delay("tomorrow 9am tea"), null);
});

test("E-09: the AI recap stops at 50 messages while the local recap reads 100", () => {
  assert.deepEqual(parseRecapScope("100"), { kind: "latest", count: 100 });
  assert.deepEqual(parseRecapScope("ia 50"), { kind: "ai", count: 50 });
  assert.equal(parseRecapScope("ia 100"), null);
});

test("E-10: an absence of 0m keeps 0m as its reason", () => {
  assert.deepEqual(parseAfk("0m"), { ok: true, afk: { kind: "set", reason: "0m", durationSecs: null } });
});

test("E-15: the busiest hour of a half-hour zone loses its minutes", () => {
  const hours = new Array<number>(24).fill(0);
  hours[10] = 5;
  assert.equal(busiestHour(hours, 330), 15);
});

test("E-17 and E-18: timer fields at 60 and beyond are accepted", () => {
  assert.equal(parseTimerDuration("0:61"), 61);
  assert.equal(parseTimerDuration("1:61:00"), 7_260);
  assert.equal(parseTimerDuration("99:00"), 5_940);
  assert.equal(parseTimerDuration("1h90"), 9_000);
});

test("E-19 and E-20: city names and fixed offsets are unknown zones", () => {
  assert.equal(zoneLookup("Kolkata", PARIS), null);
  assert.notEqual(zoneLookup("Asia/Kolkata", PARIS), null);
  assert.equal(zoneLookup("UTC+2", PARIS), null);
});

test("E-21 to E-25: calculator noise, separators and quoting", () => {
  const sine = value("sin(pi)");
  assert.notEqual(sine, null);
  assert.equal(formatNumber(sine ?? 0, "fr-FR"), "1.224647e-16");
  assert.ok((value("tan(pi/2)") ?? 0) > 1e16);
  assert.equal(value("max(3,7)"), 3.7);
  assert.equal(failure("×2"), "Opérateur inattendu : « * ».");
  assert.notEqual(failure("1 000 + 1"), null);
});
