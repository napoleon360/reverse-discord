import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import {
  NATIVE_COMMANDS,
  PASSWORD_DIGITS,
  PASSWORD_LETTERS,
  PASSWORD_SYMBOLS,
  afkNoticeDraft,
  allowedInSecret,
  busiestHour,
  channelStatsDraft,
  clipChars,
  coinFlips,
  durationAt,
  failureCard,
  findNative,
  formulaLabel,
  guildStatsDraft,
  helpDraft,
  helpGroup,
  isNamespaced,
  makePassword,
  nativeInsert,
  nativeSuggestions,
  normalizeCommand,
  parseAfk,
  parseChoices,
  parseEchoCommand,
  parsePassword,
  parsePoll,
  parsePomodoro,
  parseRecapScope,
  parseStatus,
  parseTeam,
  rollFormula,
  shuffled,
  splitTeams,
  timerVerb,
} from "../src/lib/companion.ts";
import {
  calculate,
  convertMoney,
  convertUnits,
  offsetLabel,
  parseRate,
  parseWhen,
  precisionNote,
  wallClockToUnix,
  whenLabel,
  worldClock,
  zoneLookup,
} from "../src/lib/echoMath.ts";
import { asksQuestion, recapExcerpt, recapLines, summarize } from "../src/lib/echoRecap.ts";
import type { RecapMessage } from "../src/lib/echoRecap.ts";
import {
  advancePomodoro,
  dueTimers,
  extendTimer,
  findTimer,
  nextDueIn,
  pauseTimer,
  remainingMs,
  restoreTimers,
  resumeTimer,
  serializeTimers,
  startPomodoro,
} from "../src/lib/echoTimerModel.ts";
import type { EchoTimer } from "../src/lib/echoFeed.ts";

const MONDAY = Date.UTC(2026, 10, 30, 9, 0);
const PARIS = "Europe/Paris";

function sequence(values: number[]): () => number {
  let index = 0;
  return () => values[index++ % values.length];
}

function close(actual: number, expected: number, epsilon = 1e-9): void {
  assert.ok(Math.abs(actual - expected) < epsilon, `${actual} ≠ ${expected}`);
}

function secs(utc: number): number {
  return Math.floor(utc / 1000);
}

function timer(overrides: Partial<EchoTimer>): EchoTimer {
  return {
    id: "t1",
    label: "Pâtes",
    key: "channel:1",
    endsAt: 10_000,
    pausedLeft: null,
    totalMs: 10_000,
    kind: "timer",
    phase: null,
    round: 1,
    rounds: 1,
    focusMs: 0,
    breakMs: 0,
    longMs: 0,
    previousStatus: null,
    ...overrides,
  };
}

function message(overrides: Partial<RecapMessage>): RecapMessage {
  return {
    id: "1",
    authorId: "a",
    authorName: "Alice",
    content: "",
    at: 0,
    pinned: false,
    reactions: 0,
    attachments: 0,
    poll: false,
    mentionsMe: false,
    bot: false,
    ...overrides,
  };
}

test("every command name and alias is unique and reachable under /echo", () => {
  const names = NATIVE_COMMANDS.flatMap((command) => [command.name, ...(command.aliases ?? [])]);
  assert.equal(new Set(names).size, names.length);
  for (const command of NATIVE_COMMANDS) {
    assert.ok(/^[a-z]{1,32}$/.test(command.name), command.name);
    assert.ok(command.usage.startsWith(`/${command.name}`), command.usage);
    if (command.name !== "echo") {
      assert.equal(parseEchoCommand(`/echo ${command.name}`, true)?.name, command.name);
    }
    for (const alias of command.aliases ?? []) {
      assert.equal(parseEchoCommand(`/${alias} x`, true)?.name, command.name, alias);
    }
  }
  assert.deepEqual(parseEchoCommand("/echo roll 2d20+5", false), { name: "roll", args: "2d20+5" });
  assert.deepEqual(parseEchoCommand("/echo ROLL d6", false), { name: "roll", args: "d6" });
  assert.deepEqual(parseEchoCommand("/echo", false), { name: "help", args: "" });
  assert.deepEqual(parseEchoCommand("/coin 3", false), { name: "coinflip", args: "3" });
  assert.equal(parseEchoCommand("/echo inconnu", false), null);
  assert.equal(parseEchoCommand("/echo echo", false), null);
  assert.equal(parseEchoCommand("/echo ask bonjour", false), null);
  assert.deepEqual(parseEchoCommand("/echo ask bonjour", true), { name: "ask", args: "bonjour" });
  assert.ok(isNamespaced("/echo roll") && isNamespaced("  /echo") && !isNamespaced("/echoes"));
  assert.equal(normalizeCommand("/Afk Réunion longue"), "/afk Réunion longue");
  assert.equal(normalizeCommand("/ROLL"), "/roll");
  assert.equal(normalizeCommand("/Users/paul/fichier"), "/Users/paul/fichier");
  assert.equal(findNative("/choix", false)?.name, "pick");
});

test("the slash menu lists echo subcommands without server shadowing", () => {
  const spaced = nativeSuggestions("/echo r", false, new Set(["roll", "remind"])).map((command) => command.name);
  assert.deepEqual(spaced, ["roll", "remind", "recap", "rate"]);
  assert.ok(!nativeSuggestions("/echo ", false).some((command) => command.name === "echo"));
  assert.ok(!nativeSuggestions("/r", false, new Set(["roll"])).some((command) => command.name === "roll"));
  assert.equal(nativeInsert("/echo ro", "roll"), "/echo roll ");
  assert.equal(nativeInsert("/ro", "roll"), "/roll ");
  assert.deepEqual(nativeSuggestions("/echo roll ", false), []);
});

test("secret conversations refuse every command that would send typed text in clear", () => {
  for (const name of ["note", "remind", "recap", "poll", "ask"]) {
    assert.equal(allowedInSecret(name), false, name);
  }
  for (const name of ["shrug", "roll", "calc", "convert", "timer", "afk", "status", "password", "time"]) {
    assert.equal(allowedInSecret(name), true, name);
  }
});

test("help filters by category and details a command with aliases and examples", () => {
  assert.equal(helpGroup("Outils"), "tools");
  assert.equal(helpGroup("rappels"), "time");
  assert.equal(helpGroup("roll"), null);
  const tools = helpDraft("outils", false, []);
  assert.equal(tools.title, "Commandes d'Echo : Outils");
  assert.ok(tools.fields.every((field) => field.group === "Outils"));
  assert.ok(tools.fields.some((field) => field.label.startsWith("/calc")));
  assert.ok(tools.buttons.some((button) => button.kind === "help" && button.payload === "tools" && button.primary === true));
  assert.ok(!tools.buttons.some((button) => button.payload === "ai"));
  assert.ok(helpDraft("", true, []).buttons.some((button) => button.payload === "ai"));
  const detail = helpDraft("dice", false, []);
  assert.equal(detail.title, "Aide : /roll");
  assert.ok(detail.fields.some((field) => field.label === "Alias" && field.value.includes("/dice")));
  assert.ok(detail.fields.some((field) => field.label.startsWith("Exemple") && field.value.includes("avantage")));
  const all = helpDraft("", false, [{ name: "quiz", description: "Lance un quiz", origin: "Quiz" }]);
  assert.ok(all.fields.some((field) => field.group === "Robots du serveur" && field.label === "/quiz"));
  assert.ok(all.fields.some((field) => field.group === "Raccourcis"));
});

test("dice formulas keep, drop, add and roll with advantage fairly", () => {
  const simple = rollFormula("2d20+5", sequence([0, 0.999]));
  assert.ok(simple.ok);
  if (simple.ok) {
    assert.equal(formulaLabel(simple.roll), "2d20+5 : 1 + 20 + 5 = 26");
  }
  const advantage = rollFormula("1d20 avantage", sequence([0.2, 0.8]));
  assert.ok(advantage.ok && advantage.roll.total === 17 && advantage.roll.mode === "advantage");
  if (advantage.ok) {
    assert.deepEqual(advantage.roll.terms[0].rolls, [5, 17]);
    assert.equal(formulaLabel(advantage.roll), "1d20 avantage : [(5), 17] = 17");
  }
  const disadvantage = rollFormula("désavantage", sequence([0.2, 0.8]));
  assert.ok(disadvantage.ok && disadvantage.roll.total === 5);
  const keep = rollFormula("4d6kh3", sequence([0, 0.5, 0.99, 0.2]));
  assert.ok(keep.ok);
  if (keep.ok) {
    assert.deepEqual(keep.roll.terms[0].rolls, [1, 4, 6, 2]);
    assert.deepEqual(keep.roll.terms[0].kept, [false, true, true, true]);
    assert.equal(keep.roll.total, 12);
  }
  const mixed = rollFormula("2d6 + 1d4 - 1", sequence([0.99, 0, 0.5]));
  assert.ok(mixed.ok && mixed.roll.total === 6 + 1 + 3 - 1);
  const minus = rollFormula("1d6-1d4", sequence([0.99, 0.99]));
  assert.ok(minus.ok && minus.roll.total === 2);
  const percent = rollFormula("d%", sequence([0.999]));
  assert.ok(percent.ok && percent.roll.total === 100);
  for (const invalid of ["2d6 3", "1d20kh1 avantage", "2d20 avantage", "1d6+1d6+1d6+1d6+1d6+1d6+1d6+1d6+1d6", "20d6+20d6+20d6+1d6", "4d6kh5", "0d6", "-1d6", "1d6**2", "abc", "21d6", "1d6+1001"]) {
    assert.equal(rollFormula(invalid, Math.random).ok, false, invalid);
  }
  assert.ok(rollFormula("", sequence([0.5])).ok);
});

test("random helpers pick, shuffle, split teams and flip coins without losing anyone", () => {
  assert.deepEqual(parseChoices("pizza, sushi ,burger"), ["pizza", "sushi", "burger"]);
  assert.deepEqual(parseChoices('"Le film" "La série"'), ["Le film", "La série"]);
  assert.deepEqual(parseChoices("thé ou café"), ["thé", "café"]);
  assert.deepEqual(parseChoices("a | b | c"), ["a", "b", "c"]);
  assert.deepEqual(parseChoices("rouge vert"), ["rouge", "vert"]);
  assert.deepEqual(parseChoices("   "), []);
  const names = ["A", "B", "C", "D", "E"];
  const mixed = shuffled(names, Math.random);
  assert.deepEqual([...mixed].sort(), names);
  const teams = splitTeams(names, 2, Math.random);
  assert.equal(teams.length, 2);
  assert.deepEqual(teams.flat().sort(), names);
  assert.ok(Math.abs(teams[0].length - teams[1].length) <= 1);
  assert.equal(splitTeams(names, 3, Math.random).length, 3);
  assert.deepEqual(parseTeam("3 Alice, Bob, Carol"), { teams: 3, names: ["Alice", "Bob", "Carol"] });
  assert.deepEqual(parseTeam(""), { teams: 2, names: [] });
  const flips = coinFlips(10, sequence([0.1, 0.9]));
  assert.equal(flips.flips.length, 10);
  assert.equal(flips.pile + flips.face, 10);
  assert.equal(flips.pile, 5);
  assert.equal(coinFlips(500, Math.random).flips.length, 100);
});

test("passwords mix every requested character class at the requested length", () => {
  for (const length of [8, 20, 128]) {
    const secret = makePassword(length, true, Math.random);
    assert.equal(secret.length, length);
    assert.ok([...secret].some((character) => PASSWORD_LETTERS.includes(character)));
    assert.ok([...secret].some((character) => PASSWORD_DIGITS.includes(character)));
    assert.ok([...secret].some((character) => PASSWORD_SYMBOLS.includes(character)));
  }
  const plain = makePassword(30, false, Math.random);
  assert.ok(![...plain].some((character) => PASSWORD_SYMBOLS.includes(character)));
  assert.deepEqual(parsePassword(""), { ok: true, length: 20, symbols: true });
  assert.deepEqual(parsePassword("32 simple"), { ok: true, length: 32, symbols: false });
  assert.equal(parsePassword("7").ok, false);
  assert.equal(parsePassword("129").ok, false);
  assert.equal(parsePassword("mot").ok, false);
});

test("absence and status arguments read their optional duration", () => {
  assert.deepEqual(durationAt(["2", "heures", "x"], 0), { secs: 7_200, used: 2 });
  assert.deepEqual(durationAt(["30m"], 0), { secs: 1_800, used: 1 });
  assert.equal(durationAt(["2", "personnes"], 0), null);
  assert.equal(durationAt(["30"], 0), null);
  assert.deepEqual(parseAfk("30m déjeuner"), { ok: true, afk: { kind: "set", reason: "déjeuner", durationSecs: 1_800 } });
  assert.deepEqual(parseAfk("pour 2 heures  réunion   client"), { ok: true, afk: { kind: "set", reason: "réunion client", durationSecs: 7_200 } });
  assert.deepEqual(parseAfk("Partie avec 2 amis"), { ok: true, afk: { kind: "set", reason: "Partie avec 2 amis", durationSecs: null } });
  assert.deepEqual(parseAfk("off"), { ok: true, afk: { kind: "off" } });
  assert.equal(parseAfk("30s").ok, false);
  assert.equal(parseAfk("8j").ok, false);
  assert.equal(parseAfk("x".repeat(121)).ok, false);
  assert.deepEqual(parseStatus(""), { ok: true, status: { kind: "show" } });
  assert.deepEqual(parseStatus("off"), { ok: true, status: { kind: "clear" } });
  assert.deepEqual(parseStatus("Occupé"), { ok: true, status: { kind: "presence", status: "dnd", label: "Ne pas déranger" } });
  assert.deepEqual(parseStatus("invisible"), { ok: true, status: { kind: "presence", status: "offline", label: "Invisible" } });
  assert.deepEqual(parseStatus("En réunion 1h"), { ok: true, status: { kind: "custom", text: "En réunion", durationSecs: 3_600 } });
  assert.deepEqual(parseStatus("En réunion pendant 1 heure"), { ok: true, status: { kind: "custom", text: "En réunion", durationSecs: 3_600 } });
  assert.deepEqual(parseStatus("Partie 2"), { ok: true, status: { kind: "custom", text: "Partie 2", durationSecs: null } });
  assert.equal(parseStatus("1h").ok, true);
  assert.equal(parseStatus("x".repeat(129)).ok, false);
});

test("timer, pomodoro and recap subcommands are recognised", () => {
  assert.deepEqual(timerVerb("5m Pâtes"), { verb: "start", target: "5m Pâtes", secs: 0 });
  assert.deepEqual(timerVerb("list"), { verb: "list", target: "", secs: 0 });
  assert.deepEqual(timerVerb("pause Pâtes"), { verb: "pause", target: "Pâtes", secs: 0 });
  assert.deepEqual(timerVerb("reprendre 2"), { verb: "resume", target: "2", secs: 0 });
  assert.deepEqual(timerVerb("stop"), { verb: "stop", target: "", secs: 0 });
  assert.deepEqual(timerVerb("+10m Pâtes"), { verb: "extend", target: "Pâtes", secs: 600 });
  assert.deepEqual(timerVerb("add 90s"), { verb: "extend", target: "", secs: 90 });
  assert.deepEqual(parsePomodoro(""), { ok: true, plan: { focusSecs: 1_500, breakSecs: 300, longSecs: 900, rounds: 4 } });
  assert.deepEqual(parsePomodoro("50 10 2"), { ok: true, plan: { focusSecs: 3_000, breakSecs: 600, longSecs: 1_800, rounds: 2 } });
  assert.deepEqual(parsePomodoro("stop"), { ok: true, stop: true });
  assert.equal(parsePomodoro("0").ok, false);
  assert.equal(parsePomodoro("25 cinq").ok, false);
  assert.deepEqual(parseRecapScope(""), { kind: "latest", count: 20 });
  assert.deepEqual(parseRecapScope("100"), { kind: "latest", count: 100 });
  assert.deepEqual(parseRecapScope("non-lus"), { kind: "unread" });
  assert.deepEqual(parseRecapScope("ia 50"), { kind: "ai", count: 50 });
  assert.equal(parseRecapScope("ia 100"), null);
  assert.equal(parseRecapScope("30"), null);
});

test("polls fit in one line with a question mark and commas", () => {
  assert.deepEqual(parsePoll("Pizza ou sushi ? Pizza, Sushi, Les deux"), { ok: true, question: "Pizza ou sushi ?", answers: ["Pizza", "Sushi", "Les deux"] });
  assert.deepEqual(parsePoll("On joue ? oui | non"), { ok: true, question: "On joue ?", answers: ["oui", "non"] });
  assert.equal(parsePoll("Question ? Seul").ok, false);
  assert.equal(parsePoll("Question ? , ,").ok, false);
});

test("the calculator adds functions, factorials and percentages without prototype lookups", () => {
  assert.deepEqual(calculate("5!"), { ok: true, value: 120 });
  assert.deepEqual(calculate("3!!"), { ok: true, value: 720 });
  assert.deepEqual(calculate("15% * 80"), { ok: true, value: 12 });
  assert.deepEqual(calculate("50%"), { ok: true, value: 0.5 });
  assert.deepEqual(calculate("17 % 5"), { ok: true, value: 2 });
  assert.deepEqual(calculate("round(-2.5) + round(2.5)"), { ok: true, value: 0 });
  assert.deepEqual(calculate("round(-2.5)"), { ok: true, value: -3 });
  assert.deepEqual(calculate("max(3, 7, 2) + min(4; 1)"), { ok: true, value: 8 });
  assert.deepEqual(calculate("max(3,7)"), { ok: true, value: 3.7 });
  assert.deepEqual(calculate("floor(2.7) + ceil(2.1) + log(1000) + log2(8)"), { ok: true, value: 2 + 3 + 3 + 3 });
  close((calculate("sin(pi / 2) + cos(0)") as { value: number }).value, 2);
  assert.deepEqual(calculate("cbrt(27)"), { ok: true, value: 3 });
  for (const broken of ["171!", "2.5!", "(-3)!", "log(0)", "ln(-1)", "asin(2)", "constructor(2)", "toString(1)", "__proto__", "valueOf(1)", "hasOwnProperty(1)", "abs(1, 2)", "max()", "sqrt", "2 % % 3"]) {
    assert.equal(calculate(broken).ok, false, broken);
  }
  const started = performance.now();
  for (const hostile of ["(".repeat(100) + "1", "1+".repeat(66) + "1", "9".repeat(199), "-".repeat(150) + "1", "1e".repeat(60)]) {
    calculate(hostile);
  }
  assert.ok(performance.now() - started < 200, "parsing stays linear");
  assert.equal(precisionNote(2 ** 60) !== null, true);
  assert.equal(precisionNote(12), null);
  const source = readFileSync(new URL("../src/lib/echoMath.ts", import.meta.url), "utf8");
  assert.ok(!/\beval\s*\(/.test(source) && !/new Function/.test(source));
});

test("units cover durations, volumes, surfaces, energy, pressure, angles and data rates", () => {
  const minutes = convertUnits("90", "min", "h");
  assert.ok(minutes.ok && minutes.result === 1.5 && minutes.family === "duration");
  const ambiguous = convertUnits("90", "m", "h");
  assert.ok(ambiguous.ok && ambiguous.result === 1.5);
  const length = convertUnits("5", "m", "ft");
  assert.ok(length.ok && length.family === "length");
  if (length.ok) {
    close(length.result, 5 / 0.3048);
  }
  const identity = convertUnits("3", "m", "m");
  assert.ok(identity.ok && identity.result === 3);
  const volume = convertUnits("2", "gal", "l");
  assert.ok(volume.ok && Math.abs(volume.result - 7.570823568) < 1e-9);
  const area = convertUnits("1", "ha", "m²");
  assert.ok(area.ok && area.result === 10_000);
  const energy = convertUnits("1", "kWh", "kJ");
  assert.ok(energy.ok && energy.result === 3_600);
  const joules = convertUnits("2", "j", "h");
  assert.ok(joules.ok && joules.result === 48);
  const pressure = convertUnits("1", "atm", "hPa");
  assert.ok(pressure.ok && Math.abs(pressure.result - 1013.25) < 1e-9);
  const angle = convertUnits("180", "deg", "rad");
  assert.ok(angle.ok && Math.abs(angle.result - Math.PI) < 1e-12);
  const rate = convertUnits("100", "Mbps", "Mo/s");
  assert.ok(rate.ok && rate.result === 12.5);
  const megabit = convertUnits("1", "Mb", "Ko");
  assert.ok(megabit.ok && megabit.result === 125);
  const megabyte = convertUnits("1", "MB", "Ko");
  assert.ok(megabyte.ok && megabyte.result === 1000);
  assert.equal(convertUnits("1", "h", "kg").ok, false);
  assert.deepEqual(convertUnits("1", "kg", "km"), { ok: false, error: "Impossible de convertir une masse en longueur." });
  assert.equal(convertUnits("0x10", "m", "km").ok, false);
  assert.equal(convertUnits("1e400", "m", "km").ok, false);
  assert.equal(convertUnits("-300", "c", "f").ok, false);
});

test("currencies convert exactly at fixed parities and otherwise only at the reader's own rate", () => {
  const cfa = convertMoney("100", "EUR", "XOF", {});
  assert.ok(cfa.ok && cfa.fixed && cfa.peg && Math.abs(cfa.result - 65_595.7) < 1e-6);
  const franc = convertMoney("6,55957", "frf", "€", {});
  assert.ok(franc.ok && !franc.peg && Math.abs(franc.result - 1) < 1e-12);
  const lev = convertMoney("1.95583", "BGN", "DEM", {});
  assert.ok(lev.ok && lev.fixed && Math.abs(lev.result - 1.95583) < 1e-12);
  const escudo = convertMoney("10", "EUR", "CVE", {});
  assert.ok(!escudo.ok, "an unverified peg is not built in");
  const twins = convertMoney("1000", "XOF", "XAF", {});
  assert.ok(twins.ok && Math.abs(twins.result - 1000) < 1e-9);
  const missing = convertMoney("10", "EUR", "USD", {});
  assert.ok(!missing.ok && missing.error.includes("/rate EUR USD"));
  const rates = { "EUR>USD": { rate: 1.08, at: 1_700_000_000_000 } };
  const dollars = convertMoney("10", "EUR", "USD", rates);
  assert.ok(dollars.ok && !dollars.fixed && Math.abs(dollars.result - 10.8) < 1e-9 && dollars.ratedAt === 1_700_000_000_000);
  const back = convertMoney("10.8", "USD", "EUR", rates);
  assert.ok(back.ok && Math.abs(back.result - 10) < 1e-9);
  const viaEuro = convertMoney("655.957", "XOF", "USD", rates);
  assert.ok(viaEuro.ok && Math.abs(viaEuro.result - 1.08) < 1e-9);
  const reverse = convertMoney("1.08", "USD", "XOF", rates);
  assert.ok(reverse.ok && Math.abs(reverse.result - 655.957) < 1e-6);
  assert.equal(convertMoney("10", "EUR", "ABC", rates).ok, false);
  assert.deepEqual(parseRate("eur usd 1,08"), { ok: true, from: "EUR", to: "USD", rate: 1.08 });
  assert.deepEqual(parseRate("EUR USD"), { ok: true, from: "EUR", to: "USD", rate: null });
  assert.equal(parseRate("EUR XOF 600").ok, false);
  assert.equal(parseRate("EUR USD -1").ok, false);
  assert.equal(parseRate("EUR EUR 1").ok, false);
});

test("time zones accept cities and abbreviations and print their offsets", () => {
  assert.deepEqual(zoneLookup("New York", PARIS), { zone: "America/New_York", note: null });
  assert.deepEqual(zoneLookup("Montréal", PARIS), { zone: "America/Toronto", note: null });
  assert.equal(zoneLookup("tokyo", PARIS)?.zone, "Asia/Tokyo");
  const kolkata = zoneLookup("Asia/Kolkata", PARIS)?.zone ?? "";
  assert.equal(offsetLabel(MONDAY, kolkata), "UTC+5:30");
  assert.ok(zoneLookup("EST", PARIS)?.note?.includes("America/New_York"));
  assert.equal(zoneLookup("local", PARIS)?.zone, PARIS);
  assert.equal(zoneLookup("Atlantide", PARIS), null);
  assert.equal(offsetLabel(MONDAY, "Asia/Kolkata"), "UTC+5:30");
  assert.equal(offsetLabel(MONDAY, PARIS), "UTC+1");
  assert.equal(offsetLabel(Date.UTC(2026, 6, 1), PARIS), "UTC+2");
  assert.equal(offsetLabel(MONDAY, "UTC"), "UTC");
  assert.equal(offsetLabel(MONDAY, "America/New_York"), "UTC−5");
  const clock = worldClock(["Tokyo", "Asia/Tokyo", "Atlantide", "UTC"], MONDAY, "fr-FR", PARIS);
  assert.deepEqual(clock.lines.map((line) => line.zone), ["Asia/Tokyo", "UTC"]);
  assert.deepEqual(clock.unknown, ["Atlantide"]);
  assert.equal(clock.lines[0].time, new Intl.DateTimeFormat("fr-FR", { hour: "2-digit", minute: "2-digit", timeZone: "Asia/Tokyo" }).format(new Date(MONDAY)));
  assert.equal(wallClockToUnix("2026-02-31T10:00", PARIS, MONDAY), null);
  assert.equal(wallClockToUnix("2028-02-29T10:00", "UTC", MONDAY), Date.UTC(2028, 1, 29, 10) / 1000);
});

test("natural reminder times resolve in the reader's zone, across days and DST", () => {
  const now = secs(MONDAY);
  assert.deepEqual(parseWhen("dans 20m sortir le linge", MONDAY, PARIS), { ok: true, at: now + 1_200, used: 2 });
  assert.deepEqual(parseWhen("dans 20 min sortir", MONDAY, PARIS), { ok: true, at: now + 1_200, used: 3 });
  assert.deepEqual(parseWhen("15m appeler", MONDAY, PARIS), { ok: true, at: now + 900, used: 1 });
  assert.deepEqual(parseWhen("9h appeler", MONDAY, PARIS), { ok: true, at: now + 9 * 3_600, used: 1 });
  assert.deepEqual(parseWhen("dans une heure", MONDAY, PARIS), { ok: true, at: now + 3_600, used: 3 });
  assert.deepEqual(parseWhen("18h30 appeler", MONDAY, PARIS), { ok: true, at: secs(Date.UTC(2026, 10, 30, 17, 30)), used: 1 });
  assert.deepEqual(parseWhen("à 9h café", MONDAY, PARIS), { ok: true, at: secs(Date.UTC(2026, 11, 1, 8, 0)), used: 2 });
  assert.deepEqual(parseWhen("demain 9h appeler Paul", MONDAY, PARIS), { ok: true, at: secs(Date.UTC(2026, 11, 1, 8, 0)), used: 2 });
  assert.deepEqual(parseWhen("demain", MONDAY, PARIS), { ok: true, at: secs(Date.UTC(2026, 11, 1, 8, 0)), used: 1 });
  assert.deepEqual(parseWhen("lundi 14h30 réunion", MONDAY, PARIS), { ok: true, at: secs(Date.UTC(2026, 10, 30, 13, 30)), used: 2 });
  assert.deepEqual(parseWhen("lundi 9h", MONDAY, PARIS), { ok: true, at: secs(Date.UTC(2026, 11, 7, 8, 0)), used: 2 });
  assert.deepEqual(parseWhen("lundi prochain à 14h30", MONDAY, PARIS), { ok: true, at: secs(Date.UTC(2026, 11, 7, 13, 30)), used: 4 });
  assert.deepEqual(parseWhen("vendredi soir", MONDAY, PARIS), { ok: true, at: secs(Date.UTC(2026, 11, 4, 18, 0)), used: 2 });
  assert.deepEqual(parseWhen("le 12/12 18h fête", MONDAY, PARIS), { ok: true, at: secs(Date.UTC(2026, 11, 12, 17, 0)), used: 3 });
  assert.deepEqual(parseWhen("2026-12-01 09:00", MONDAY, PARIS), { ok: true, at: secs(Date.UTC(2026, 11, 1, 8, 0)), used: 2 });
  assert.deepEqual(parseWhen("le 15/01 10h", MONDAY, PARIS), { ok: true, at: secs(Date.UTC(2027, 0, 15, 9, 0)), used: 3 });
  assert.deepEqual(parseWhen("ce soir", MONDAY, PARIS), { ok: true, at: secs(Date.UTC(2026, 10, 30, 18, 0)), used: 2 });
  assert.deepEqual(parseWhen("midi", MONDAY, PARIS), { ok: true, at: secs(Date.UTC(2026, 10, 30, 11, 0)), used: 1 });
  for (const refused of ["ce matin", "2026-11-29 09:00", "dans 30s", "dans 400 jours", "bientôt", "le 31/02 10h", "dans", ""]) {
    assert.equal(parseWhen(refused, MONDAY, PARIS).ok, false, refused);
  }
  const saturday = Date.UTC(2026, 2, 28, 9, 0);
  assert.deepEqual(parseWhen("demain 9h", saturday, PARIS), { ok: true, at: secs(Date.UTC(2026, 2, 29, 7, 0)), used: 2 });
  assert.deepEqual(parseWhen("demain 9h", saturday, "UTC"), { ok: true, at: secs(Date.UTC(2026, 2, 29, 9, 0)), used: 2 });
  assert.deepEqual(parseWhen("demain 9h", MONDAY, "Asia/Tokyo"), { ok: true, at: secs(Date.UTC(2026, 11, 1, 0, 0)), used: 2 });
  const label = whenLabel(secs(Date.UTC(2026, 11, 12, 17, 0)), MONDAY, "fr-FR", PARIS);
  assert.ok(label.includes("décembre") && label.includes("18"), label);
  assert.ok(whenLabel(secs(Date.UTC(2027, 0, 15, 9, 0)), MONDAY, "fr-FR", PARIS).includes("2027"));
});

test("the local recap ranks people and gathers links, questions, pins, reactions and mentions", () => {
  const listed: RecapMessage[] = [
    message({ id: "1", at: 1_000, authorId: "a", authorName: "Alice", content: "Salut ! Regardez https://exemple.org/page?x=1, c'est super." }),
    message({ id: "2", at: 2_000, authorId: "b", authorName: "Bob", content: "On se voit à quelle heure demain ?", reactions: 3 }),
    message({ id: "3", at: 3_000, authorId: "a", authorName: "Alice", content: "Vers 18h <@42> tu viens ?", mentionsMe: true, pinned: true }),
    message({ id: "4", at: 4_000, authorId: "c", authorName: "Carol", content: "Même lien https://exemple.org/page?x=1 et https://autre.fr/doc).", attachments: 2 }),
    message({ id: "5", at: 5_000, authorId: "r", authorName: "Robot", content: "Sondage ouvert ?", bot: true, poll: true, reactions: 5 }),
    message({ id: "6", at: 500, authorId: "a", authorName: "Alice", content: "ok" }),
  ];
  const summary = summarize(listed);
  assert.equal(summary.count, 6);
  assert.equal(summary.from, 500);
  assert.equal(summary.to, 5_000);
  assert.deepEqual(summary.participants.map((person) => [person.name, person.count]), [["Alice", 3], ["Bob", 1], ["Carol", 1], ["Robot", 1]]);
  assert.deepEqual(summary.links.map((link) => link.url), ["https://exemple.org/page?x=1", "https://autre.fr/doc"]);
  assert.equal(summary.links[0].host, "exemple.org");
  assert.deepEqual(summary.questions.map((quote) => quote.messageId), ["2", "3"]);
  assert.deepEqual(summary.pinned.map((quote) => quote.messageId), ["3"]);
  assert.deepEqual(summary.reacted.map((quote) => quote.messageId), ["5", "2"]);
  assert.deepEqual(summary.mentions.map((quote) => quote.messageId), ["3"]);
  assert.equal(summary.attachments, 2);
  assert.equal(summary.polls, 1);
  assert.equal(recapExcerpt("Vers 18h <@42> et <t:1800000000:R>"), "Vers 18h @… et (date)");
  assert.equal([...recapExcerpt("é".repeat(300))].length, 90);
  assert.ok(!asksQuestion("https://exemple.org/?q=1"));
  assert.ok(asksQuestion("Tu viens ?"));
  const lines = recapLines(summary);
  assert.ok(lines.some((line) => line.group === "Pour vous"));
  assert.ok(lines.some((line) => line.group === "Liens partagés" && line.value === "https://autre.fr/doc"));
  assert.equal(lines[0].value, "Alice (3), Bob (1), Carol (1), Robot (1)");
  const crowd = summarize(Array.from({ length: 8 }, (_, index) => message({ id: String(index), at: index, authorId: `u${index}`, authorName: `U${index}`, content: "x" })));
  assert.equal(crowd.participants.length, 5);
  assert.equal(crowd.others, 3);
  assert.deepEqual(summarize([]).participants, []);
});

test("timers pause, resume, extend within 24 h and are found by number or name", () => {
  const running = timer({ endsAt: 100_000 });
  const paused = pauseTimer(running, 40_000);
  assert.equal(paused.pausedLeft, 60_000);
  assert.equal(remainingMs(paused, 999_999), 60_000);
  assert.equal(pauseTimer(paused, 50_000), paused);
  const resumed = resumeTimer(paused, 70_000);
  assert.deepEqual([resumed.endsAt, resumed.pausedLeft], [130_000, null]);
  assert.equal(extendTimer(resumed, 300_000, 70_000).endsAt, 430_000);
  assert.equal(extendTimer(paused, 300_000, 0).pausedLeft, 360_000);
  const nearlyFull = timer({ endsAt: 24 * 3_600_000 - 1_000 });
  assert.equal(extendTimer(nearlyFull, 3_600_000, 0).endsAt, 24 * 3_600_000);
  const list = [timer({ id: "a", label: "Pâtes", endsAt: 5_000 }), timer({ id: "b", label: "Pain", endsAt: 9_000 }), timer({ id: "c", label: "Thé vert", endsAt: 1_000, pausedLeft: 500 })];
  assert.deepEqual(dueTimers(list, 6_000).map((entry) => entry.id), ["a"]);
  assert.equal(nextDueIn(list, 2_000), 3_000);
  assert.equal(nextDueIn([list[2]], 0), null);
  assert.equal(findTimer(list, "2").kind === "found" && (findTimer(list, "2") as { timer: EchoTimer }).timer.id, "b");
  assert.equal((findTimer(list, "thé") as { timer: EchoTimer }).timer.id, "c");
  assert.equal((findTimer(list, "pâtes") as { timer: EchoTimer }).timer.id, "a");
  assert.equal(findTimer(list, "pa").kind, "ambiguous");
  assert.equal(findTimer(list, "").kind, "ambiguous");
  assert.equal(findTimer([list[0]], "").kind, "found");
  assert.equal(findTimer(list, "9").kind, "none");
  assert.equal(findTimer([], "").kind, "none");
});

test("a pomodoro alternates focus and breaks then ends after its long break", () => {
  let current: EchoTimer | null = startPomodoro({ id: "p", key: "dm:1", now: 0, focusMs: 1_500_000, breakMs: 300_000, longMs: 900_000, rounds: 2, previousStatus: { text: "Ici", emoji: null, expires_at: null } });
  const phases: string[] = [];
  let clock = 0;
  while (current !== null) {
    phases.push(`${current.phase}:${current.round}`);
    clock = current.endsAt;
    current = advancePomodoro(current, clock);
  }
  assert.deepEqual(phases, ["focus:1", "break:1", "focus:2", "long:2"]);
  assert.equal(clock, 1_500_000 + 300_000 + 1_500_000 + 900_000);
  assert.equal(advancePomodoro(timer({}), 0), null);
});

test("stored timers survive a reload, report overdue ones and reject tampering", () => {
  const list = [timer({ id: "a", endsAt: 50_000 }), timer({ id: "b", endsAt: 10_000 }), timer({ id: "c", endsAt: 1, pausedLeft: 20_000 })];
  const raw = serializeTimers(list);
  const restored = restoreTimers(raw, 20_000, 5);
  assert.deepEqual(restored.running.map((entry) => entry.id), ["a", "c"]);
  assert.deepEqual(restored.overdue.map((entry) => entry.id), ["b"]);
  assert.deepEqual(restored.running[0], list[0]);
  assert.deepEqual(restoreTimers("pas du json", 0, 5), { running: [], overdue: [] });
  assert.deepEqual(restoreTimers(null, 0, 5), { running: [], overdue: [] });
  const tampered = JSON.stringify({ format: 1, timers: [{ id: 1 }, { id: "x", key: "k", label: "L".repeat(500), endsAt: 99, pausedLeft: 1e12 }, timer({ id: "x" }), timer({ id: "y", endsAt: 99_999 })] });
  const cleaned = restoreTimers(tampered, 0, 5);
  assert.deepEqual(cleaned.running.map((entry) => entry.id), ["x", "y"]);
  assert.equal(cleaned.running[0].label.length, 80);
  assert.equal(cleaned.running[0].pausedLeft, 24 * 3_600_000);
  assert.equal(restoreTimers(serializeTimers(Array.from({ length: 9 }, (_, index) => timer({ id: `t${index}`, endsAt: 1e9 }))), 0, 5).running.length, 5);
});

test("statistics cards show the reader's busiest hour and their own share", () => {
  const hours = Array.from({ length: 24 }, (_, hour) => (hour === 17 ? 9 : 1));
  assert.equal(busiestHour(hours, 60), 18);
  assert.equal(busiestHour(hours, 330), 22);
  assert.equal(busiestHour(hours, -300), 12);
  assert.equal(busiestHour(new Array(24).fill(0), 60), null);
  assert.equal(busiestHour([1, 2], 0), null);
  const channel = channelStatsDraft("général", { window_days: 30, messages: 40, messages_week: 12, authors: 3, mine: 10, pinned: 2, first_message_at: 1_767_225_600, top_authors: [{ user_id: "1", name: "Alice", messages: 30 }], hours_utc: hours }, 60, "fr-FR");
  assert.equal(channel.title, "Activité de #général");
  const values = Object.fromEntries(channel.fields.map((field) => [field.label, field.value]));
  assert.equal(values["Vos messages"], "10 (25 %)");
  assert.equal(values["Les plus actifs"], "Alice (30, 75 %)");
  assert.equal(values["Heure la plus active"], "18 h – 19 h");
  const guild = guildStatsDraft("Arène", { window_days: 30, members: 12, new_members_week: 2, joined_at: 1_767_225_600, visible_channels: 4, messages: 0, messages_week: 0, authors: 0, mine: 0, top_channels: [], top_authors: [], hours_utc: new Array(24).fill(0) }, 0, "fr-FR");
  const guildValues = Object.fromEntries(guild.fields.map((field) => [field.label, field.value]));
  assert.equal(guildValues.Membres, "12 (2 cette semaine)");
  assert.equal(guildValues["Vos messages"], "0 (0 %)");
  assert.equal(guildValues["Heure la plus active"], "pas assez de messages");
  assert.ok(guild.body.includes("4 salons"));
});

test("absence notices give the planned return and failures name an unreachable server", () => {
  const until = 1_800_000_000 + 3_600;
  const notice = afkNoticeDraft("Alice", "Déjeuner", 1_800_000_000 - 600, 1_800_000_000_000, until, "fr-FR");
  const expected = new Date(until * 1000).toLocaleTimeString("fr-FR", { hour: "2-digit", minute: "2-digit" });
  assert.ok(notice.body.includes(`De retour prévu vers ${expected}`), notice.body);
  assert.ok(notice.body.startsWith("**Alice** est absent depuis 10 min : Déjeuner."));
  const offline = failureCard({ status: 0, code: null, message: "", retryAfter: null, place: "channel", blockedByMe: false, peerName: null, maxFileBytes: null, now: 0 });
  assert.equal(offline.title, "Serveur injoignable");
  assert.equal(clipChars("😀😀😀", 2), "😀😀");
  assert.equal(clipChars("abc", 5), "abc");
});
