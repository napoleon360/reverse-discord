import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import {
  NATIVE_COMMANDS,
  ONBOARDING_STEPS,
  TIMER_MAX_ACTIVE,
  afkNoticeDraft,
  isAiCommand,
  nativeCommands,
  nativeSuggestions,
  onboardingAfter,
  parseEchoCommand,
  parsePoll,
  parseRecapCount,
  parseTimer,
  parseTimerDuration,
  quotedArguments,
  statsDraft,
  timerClock,
} from "../src/lib/companion.ts";
import { calculate, convertUnits, convertZone, formatNumber, looksLikeClock, wallClockToUnix, zoneName } from "../src/lib/echoMath.ts";
import { PLAIN_CONTEXT, parseMessage, plainExcerpt, stampText } from "../src/lib/markdown.ts";
import type { InlineNode } from "../src/lib/markdown.ts";
import { SOUND_EVENTS, SOUND_LABELS } from "../src/lib/soundfx.ts";
import {
  TIMESTAMP_STYLES,
  formatTimestamp,
  fullTimestamp,
  isoTimestamp,
  readTimestampToken,
  relativeTimestamp,
  timestampToken,
  validUnix,
} from "../src/lib/timestamps.ts";

const MOMENT = 1_782_923_400;
const NOW = MOMENT * 1000;
const UTC = { locale: "fr-FR", timeZone: "UTC" };

function intl(options: Intl.DateTimeFormatOptions, locale = "fr-FR", timeZone = "UTC"): string {
  return new Intl.DateTimeFormat(locale, { ...options, timeZone }).format(new Date(MOMENT * 1000));
}

test("each Discord timestamp style is rendered with Intl in the reader's language and zone", () => {
  assert.deepEqual([...TIMESTAMP_STYLES], ["t", "T", "d", "D", "f", "F", "R"]);
  assert.equal(formatTimestamp(MOMENT, "t", NOW, UTC), intl({ hour: "2-digit", minute: "2-digit" }));
  assert.equal(formatTimestamp(MOMENT, "t", NOW, UTC), "16:30");
  assert.equal(formatTimestamp(MOMENT, "T", NOW, UTC), "16:30:00");
  assert.equal(formatTimestamp(MOMENT, "d", NOW, UTC), "01/07/2026");
  assert.equal(formatTimestamp(MOMENT, "D", NOW, UTC), intl({ day: "numeric", month: "long", year: "numeric" }));
  assert.ok(formatTimestamp(MOMENT, "D", NOW, UTC).includes("juillet 2026"));
  assert.equal(
    formatTimestamp(MOMENT, "f", NOW, UTC),
    intl({ day: "numeric", month: "long", year: "numeric", hour: "2-digit", minute: "2-digit" }),
  );
  const full = formatTimestamp(MOMENT, "F", NOW, UTC);
  assert.ok(full.startsWith("mercredi"), full);
  assert.ok(full.includes("16:30"), full);
  const paris = formatTimestamp(MOMENT, "t", NOW, { locale: "fr-FR", timeZone: "Europe/Paris" });
  assert.equal(paris, "18:30");
  const tokyo = formatTimestamp(MOMENT, "f", NOW, { locale: "en-US", timeZone: "Asia/Tokyo", hour12: true });
  assert.equal(tokyo, intl({ day: "numeric", month: "long", year: "numeric", hour: "2-digit", minute: "2-digit", hour12: true }, "en-US", "Asia/Tokyo"));
  assert.ok(/AM|PM/.test(tokyo), tokyo);
  const tooltip = fullTimestamp(MOMENT, { locale: "fr-FR", timeZone: "Europe/Paris" });
  assert.ok(tooltip.includes("mercredi") && tooltip.includes("18:30:00"), tooltip);
  assert.equal(isoTimestamp(MOMENT), "2026-07-01T16:30:00.000Z");
});

test("relative timestamps speak like Discord and follow the clock", () => {
  assert.equal(relativeTimestamp(MOMENT + 2 * 3_600, NOW, "fr-FR"), "dans 2 heures");
  assert.equal(relativeTimestamp(MOMENT - 5 * 60, NOW, "fr-FR"), "il y a 5 minutes");
  assert.equal(relativeTimestamp(MOMENT - 5 * 60, NOW, "en-US"), "5 minutes ago");
  assert.equal(relativeTimestamp(MOMENT + 3 * 86_400, NOW, "fr-FR"), "dans 3 jours");
  assert.equal(relativeTimestamp(MOMENT - 630, NOW, "fr-FR"), "il y a 11 minutes");
  assert.equal(relativeTimestamp(MOMENT + 630, NOW, "fr-FR"), "dans 11 minutes");
  assert.equal(relativeTimestamp(MOMENT - 50 * 60, NOW, "fr-FR"), "il y a 1 heure");
  assert.equal(relativeTimestamp(MOMENT - 400 * 86_400, NOW, "fr-FR"), "il y a 1 an");
  assert.equal(relativeTimestamp(MOMENT, NOW, "fr-FR"), new Intl.RelativeTimeFormat("fr-FR", { numeric: "auto" }).format(0, "second"));
  const later = NOW + 4 * 60_000;
  assert.equal(formatTimestamp(MOMENT - 60, "R", later, UTC), "il y a 5 minutes");
  assert.equal(formatTimestamp(MOMENT - 60, "R", NOW, UTC), "il y a 1 minute");
});

test("timestamp tokens are bounded and invalid dates never throw", () => {
  assert.equal(timestampToken(MOMENT), `<t:${MOMENT}>`);
  assert.equal(timestampToken(MOMENT, "R"), `<t:${MOMENT}:R>`);
  assert.deepEqual(readTimestampToken(`<t:${MOMENT}:F>`), { seconds: MOMENT, style: "F" });
  assert.deepEqual(readTimestampToken(`<t:${MOMENT}>`), { seconds: MOMENT, style: "f" });
  assert.equal(readTimestampToken(`<t:${MOMENT}:x>`), null);
  assert.equal(readTimestampToken("<t:9999999999999>"), null);
  assert.ok(validUnix(-1));
  assert.ok(!validUnix(1.5));
  assert.equal(formatTimestamp(9_999_999_999_999, "F", NOW, UTC), "date invalide");
  assert.equal(fullTimestamp(Number.NaN, UTC), "date invalide");
  assert.equal(formatTimestamp(MOMENT, "f", NOW, { locale: "fr-FR", timeZone: "Mars/Olympus" }), new Date(MOMENT * 1000).toISOString());
});

test("markdown turns timestamp tokens into nodes outside code and keeps a readable excerpt", () => {
  const parsed = parseMessage(`Rendez-vous <t:${MOMENT}:R> puis \`<t:${MOMENT}>\` et <t:${MOMENT}:Q>`, PLAIN_CONTEXT);
  const block = parsed.blocks[0];
  assert.equal(block.kind, "paragraph");
  const nodes = block.kind === "paragraph" ? block.children : [];
  const stamps = nodes.filter((node): node is Extract<InlineNode, { kind: "timestamp" }> => node.kind === "timestamp");
  assert.equal(stamps.length, 1);
  assert.deepEqual(stamps[0], { kind: "timestamp", seconds: MOMENT, style: "R" });
  assert.ok(nodes.some((node) => node.kind === "code" && node.text === `<t:${MOMENT}>`));
  assert.ok(nodes.some((node) => node.kind === "text" && node.text.includes(`<t:${MOMENT}:Q>`)));
  const huge = parseMessage("<t:9999999999999>", PLAIN_CONTEXT).blocks[0];
  assert.ok(huge.kind === "paragraph" && huge.children.every((node) => node.kind === "text"));
  const escaped = parseMessage(`\\<t:${MOMENT}>`, PLAIN_CONTEXT).blocks[0];
  assert.ok(escaped.kind === "paragraph" && escaped.children.every((node) => node.kind === "text"));
  const excerpt = plainExcerpt(`Départ <t:${MOMENT}:F>`);
  assert.ok(!excerpt.includes("<t:"), excerpt);
  assert.ok(excerpt.includes(stampText(MOMENT, "F")), excerpt);
});

test("the calculator is a dedicated recursive parser without eval", () => {
  assert.deepEqual(calculate("(2 + 3) * 4^2"), { ok: true, value: 80 });
  assert.deepEqual(calculate("-2^2"), { ok: true, value: -4 });
  assert.deepEqual(calculate("2^3^2"), { ok: true, value: 512 });
  assert.deepEqual(calculate("2^-1"), { ok: true, value: 0.5 });
  assert.deepEqual(calculate("17 % 5"), { ok: true, value: 2 });
  assert.deepEqual(calculate("sqrt(16) + abs(-3) + round(2.5)"), { ok: true, value: 10 });
  assert.deepEqual(calculate("3,5 × 2 − 1"), { ok: true, value: 6 });
  assert.deepEqual(calculate("2 ** 10"), { ok: true, value: 1024 });
  assert.deepEqual(calculate("pi * 0"), { ok: true, value: 0 });
  for (const zero of ["1 / 0", "5 % 0", "1/(2-2)"]) {
    assert.deepEqual(calculate(zero), { ok: false, error: "Division par zéro impossible." }, zero);
  }
  for (const broken of ["", "2 +", "(1 + 2", "1 + 2)", "foo(2)", "alert(1)", "constructor", "2 3", "1e400", "sqrt(-4)", "x".repeat(201), "1;2", "this.x", "[1]"]) {
    const result = calculate(broken);
    assert.equal(result.ok, false, broken);
  }
  assert.equal(calculate("(".repeat(60) + "1" + ")".repeat(60)).ok, false);
  const source = readFileSync(new URL("../src/lib/echoMath.ts", import.meta.url), "utf8");
  assert.ok(!/\beval\s*\(/.test(source) && !/\bFunction\s*\(/.test(source) && !/new Function/.test(source));
  assert.equal(formatNumber(1234.5, "en-US"), "1,234.5");
  assert.equal(formatNumber(0.1 + 0.2, "en-US"), "0.3");
  assert.equal(formatNumber(2e20, "en-US"), "2e+20");
});

test("unit conversions cover length, mass, temperature, data and speed", () => {
  const close = (actual: number, expected: number): void => assert.ok(Math.abs(actual - expected) < 1e-9, `${actual} ≠ ${expected}`);
  const km = convertUnits("12", "km", "mi");
  assert.ok(km.ok);
  if (km.ok) {
    close(km.result, 12_000 / 1609.344);
    assert.equal(km.family, "length");
  }
  const pounds = convertUnits("2,5", "kg", "lb");
  assert.ok(pounds.ok && Math.abs(pounds.result - 5.511556554621939) < 1e-9);
  const fahrenheit = convertUnits("20", "°C", "F");
  assert.ok(fahrenheit.ok && Math.abs(fahrenheit.result - 68) < 1e-9);
  const kelvin = convertUnits("32", "f", "k");
  assert.ok(kelvin.ok && Math.abs(kelvin.result - 273.15) < 1e-9);
  const data = convertUnits("3", "Go", "Mio");
  assert.ok(data.ok && Math.abs(data.result - 3e9 / 1024 ** 2) < 1e-9);
  const bits = convertUnits("8", "bit", "o");
  assert.ok(bits.ok && bits.result === 1);
  const speed = convertUnits("100", "km/h", "m/s");
  assert.ok(speed.ok && Math.abs(speed.result - 27.77777777777778) < 1e-9);
  const knots = convertUnits("10", "nœuds", "km/h");
  assert.ok(knots.ok && Math.abs(knots.result - 18.52) < 1e-9);
  assert.deepEqual(convertUnits("1", "kg", "km"), { ok: false, error: "Impossible de convertir une masse en longueur." });
  assert.equal(convertUnits("1", "furlong", "m").ok, false);
  assert.equal(convertUnits("abc", "m", "km").ok, false);
  assert.equal(convertUnits("-500", "c", "k").ok, false);
});

test("time zone conversions produce shareable timestamp tokens across DST", () => {
  assert.equal(zoneName("utc", "Europe/Paris"), "UTC");
  assert.equal(zoneName("local", "Europe/Paris"), "Europe/Paris");
  assert.equal(zoneName("Mars/Olympus", "Europe/Paris"), null);
  assert.ok(looksLikeClock("18:30") && looksLikeClock("2026-12-01T18:30") && !looksLikeClock("12"));
  assert.equal(wallClockToUnix("2026-12-01T18:30", "Europe/Paris", NOW), Date.UTC(2026, 11, 1, 17, 30) / 1000);
  assert.equal(wallClockToUnix("2026-07-01T18:30", "Europe/Paris", NOW), Date.UTC(2026, 6, 1, 16, 30) / 1000);
  assert.equal(wallClockToUnix("2026-03-29T03:30", "Europe/Paris", NOW), Date.UTC(2026, 2, 29, 1, 30) / 1000);
  assert.equal(wallClockToUnix("25:00", "UTC", NOW), null);
  const winter = convertZone("2026-12-01T18:30", "Europe/Paris", "America/New_York", NOW, "fr-FR", "UTC");
  assert.ok(winter.ok);
  if (winter.ok) {
    assert.equal(winter.seconds, Date.UTC(2026, 11, 1, 17, 30) / 1000);
    assert.ok(winter.shown.includes("12:30"), winter.shown);
    assert.equal(winter.toZone, "America/New_York");
  }
  const today = convertZone("09:15", "UTC", "Asia/Tokyo", NOW, "fr-FR", "UTC");
  assert.ok(today.ok && today.seconds === Date.UTC(2026, 6, 1, 9, 15) / 1000 && today.shown.includes("18:15"));
  const paris = convertZone("18:30", "Paris", "UTC", NOW, "fr-FR", "UTC");
  assert.ok(paris.ok && paris.fromZone === "Europe/Paris");
  assert.equal(convertZone("18:30", "Atlantide", "UTC", NOW, "fr-FR", "UTC").ok, false);
});

test("timers parse friendly durations, stay within 5 s and 24 h and print a clock", () => {
  assert.deepEqual(parseTimer("5m Pause café"), { ok: true, secs: 300, label: "Pause café" });
  assert.deepEqual(parseTimer("1h30"), { ok: true, secs: 5_400, label: "Minuteur" });
  assert.equal(parseTimerDuration("90s"), 90);
  assert.equal(parseTimerDuration("2m30"), 150);
  assert.equal(parseTimerDuration("25:00"), 1_500);
  assert.equal(parseTimerDuration("1:00:00"), 3_600);
  assert.equal(parseTimerDuration("10"), 600);
  assert.equal(parseTimerDuration("1h30m"), 5_400);
  assert.equal(parseTimerDuration("bientôt"), null);
  assert.equal(parseTimer("4s").ok, false);
  assert.equal(parseTimer("5s").ok, true);
  assert.equal(parseTimer("24h").ok, true);
  assert.equal(parseTimer("25h").ok, false);
  assert.equal(parseTimer("").ok, false);
  const long = parseTimer(`1m ${"x".repeat(200)}`);
  assert.ok(long.ok && long.label.length === 80);
  assert.equal(TIMER_MAX_ACTIVE, 5);
  assert.equal(timerClock(65_000), "01:05");
  assert.equal(timerClock(3_661_000), "1:01:01");
  assert.equal(timerClock(-5), "00:00");
  assert.ok(SOUND_EVENTS.includes("timer") && SOUND_LABELS.timer.length > 0);
});

test("polls read quoted arguments and validate 2 to 10 distinct choices", () => {
  assert.deepEqual(quotedArguments(`"Pizza ou sushi ?"  "Pizza" «Sushi»  “Les deux”`), {
    ok: true,
    parts: ["Pizza ou sushi ?", "Pizza", "Sushi", "Les deux"],
  });
  assert.deepEqual(parsePoll(`"On sort quand ?" "Vendredi" "Samedi"`), {
    ok: true,
    question: "On sort quand ?",
    answers: ["Vendredi", "Samedi"],
  });
  assert.equal(parsePoll(`"Question" "Seul choix"`).ok, false);
  assert.equal(parsePoll(`"Question"`).ok, false);
  assert.equal(parsePoll(`"Question" "A" "B`).ok, false);
  assert.equal(parsePoll(`"Question" "A" "a"`).ok, false);
  assert.equal(parsePoll(`"Question" "A" ""`).ok, false);
  const eleven = Array.from({ length: 11 }, (_, index) => `"C${index}"`).join(" ");
  assert.equal(parsePoll(`"Question" ${eleven}`).ok, false);
  const ten = Array.from({ length: 10 }, (_, index) => `"C${index}"`).join(" ");
  assert.equal(parsePoll(`"Question" ${ten}`).ok, true);
  assert.equal(parsePoll(`"${"q".repeat(301)}" "A" "B"`).ok, false);
  assert.equal(parsePoll(`"Q" "${"a".repeat(56)}" "B"`).ok, false);
  assert.deepEqual(parseEchoCommand(`/poll "Q" "A" "B"`, false), { name: "poll", args: `"Q" "A" "B"` });
});

test("the onboarding tour chains three ephemeral cards with next, skip and shortcuts", () => {
  assert.equal(ONBOARDING_STEPS.length, 3);
  assert.deepEqual(ONBOARDING_STEPS.map((step) => step.action.kind), ["open-voice", "open-appearance", "open-keybinds"]);
  assert.ok(ONBOARDING_STEPS[0].body.includes("Voix & Vidéo"));
  assert.ok(ONBOARDING_STEPS[1].body.includes("Studio CSS") && ONBOARDING_STEPS[1].body.includes("Apparence"));
  assert.deepEqual(ONBOARDING_STEPS[2].fields.map((field) => field.label), ["Ctrl+K", "Ctrl+I", "/help"]);
  assert.equal(onboardingAfter(0, "next"), 1);
  assert.equal(onboardingAfter(1, "next"), 2);
  assert.equal(onboardingAfter(2, "next"), null);
  assert.equal(onboardingAfter(0, "skip"), null);
});

test("ai commands are hidden together and the new utilities are listed", () => {
  const off = nativeCommands(false).map((command) => command.name);
  for (const name of ["poll", "timer", "calc", "convert", "afk", "stats"]) {
    assert.ok(off.includes(name), name);
  }
  assert.ok(!off.includes("ask") && off.includes("recap"));
  assert.ok(nativeCommands(true).some((command) => command.name === "ask"));
  assert.ok(isAiCommand("ask") && !isAiCommand("recap") && !isAiCommand("stats"));
  assert.deepEqual(parseEchoCommand("/recap 20", false), { name: "recap", args: "20" });
  assert.deepEqual(parseEchoCommand("/recap 50", true), { name: "recap", args: "50" });
  assert.deepEqual(nativeSuggestions("/re", false).map((command) => command.name), ["remind", "recap"]);
  assert.deepEqual(nativeSuggestions("/re", true).map((command) => command.name), ["remind", "recap"]);
  assert.equal(parseRecapCount(""), 20);
  assert.equal(parseRecapCount("50"), 50);
  assert.equal(parseRecapCount("30"), null);
  assert.equal(parseRecapCount("100"), 100);
  assert.equal(new Set(NATIVE_COMMANDS.map((command) => command.name)).size, NATIVE_COMMANDS.length);
});

test("afk notices and weekly stats read clearly in Echo cards", () => {
  const notice = afkNoticeDraft("**Alice**", "Pause `café`", MOMENT - 12 * 60, NOW);
  assert.equal(notice.title, "Alice est absent");
  assert.equal(notice.body, "**Alice** est absent depuis 12 min : Pause café");
  assert.equal(afkNoticeDraft("Bob", "", MOMENT - 30, NOW).body, "**Bob** est absent depuis 30 s.");
  const stats = statsDraft({
    window_days: 7,
    messages_sent: 42,
    voice_secs: 5_400,
    top_channels: [
      { channel_name: "général", guild_name: "Salle", messages: 30 },
      { channel_name: "jeux", guild_name: "Salle", messages: 1 },
    ],
  });
  assert.deepEqual(stats.fields.map((field) => field.value), ["42", "1 h 30 min", "#général (Salle) : 30 messages", "#jeux (Salle) : 1 message"]);
  assert.equal(statsDraft({ window_days: 7, messages_sent: 0, voice_secs: 0, top_channels: [] }).fields[1].value, "aucun appel");
});
