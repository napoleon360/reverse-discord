import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import {
  CLIENT_VERSION,
  DICE_MAX_COUNT,
  ECHO_LIMIT,
  SHRUG,
  TABLEFLIP,
  UNFLIP,
  anonymizeReport,
  appendCapped,
  chatText,
  coinFlip,
  diagnosticsReport,
  durationLabel,
  echoSegments,
  failureCard,
  findNative,
  helpDraft,
  nativeSuggestions,
  parseDuration,
  parseEchoCommand,
  rollDice,
  rollLabel,
  securityLevel,
  splitRemind,
} from "../src/lib/companion.ts";
import type { DiagnosticsInput, FailureInput } from "../src/lib/companion.ts";

function sequence(values: number[]): () => number {
  let index = 0;
  return () => values[index++ % values.length];
}

function failure(overrides: Partial<FailureInput>): FailureInput {
  return {
    status: 403,
    code: null,
    message: "forbidden",
    retryAfter: null,
    place: "channel",
    blockedByMe: false,
    peerName: null,
    maxFileBytes: null,
    now: 1_000_000,
    ...overrides,
  };
}

test("echo parses its native commands and leaves the rest to the message pipeline", () => {
  assert.deepEqual(parseEchoCommand("/help", false), { name: "help", args: "" });
  assert.deepEqual(parseEchoCommand("  /help roll ", false), { name: "help", args: "roll" });
  assert.deepEqual(parseEchoCommand("/ping", false), { name: "ping", args: "" });
  assert.deepEqual(parseEchoCommand("/clear", false), { name: "clear", args: "" });
  assert.deepEqual(parseEchoCommand("/roll 2d20+5", false), { name: "roll", args: "2d20+5" });
  assert.deepEqual(parseEchoCommand("/shrug   bof\nvraiment", false), { name: "shrug", args: "bof\nvraiment" });
  assert.equal(parseEchoCommand("/unknown x", false), null);
  assert.equal(parseEchoCommand("help", false), null);
  assert.equal(parseEchoCommand("/ask Bonjour ?", false), null);
  assert.deepEqual(parseEchoCommand("/ask Bonjour ?", true), { name: "ask", args: "Bonjour ?" });
  assert.equal(parseEchoCommand("/PING", false)?.name, undefined);
  assert.equal(findNative("/userinfo", false)?.usage, "/userinfo [@membre]");
});

test("autocomplete lists natives by prefix, hides /ask while disabled and yields to server commands", () => {
  const all = nativeSuggestions("/", false).map((command) => command.name);
  assert.ok(all.includes("help") && all.includes("diagnostics") && all.includes("coinflip"));
  assert.ok(!all.includes("ask"));
  assert.ok(nativeSuggestions("/", true).some((command) => command.name === "ask"));
  assert.deepEqual(
    nativeSuggestions("/s", false).map((command) => command.name),
    ["serverinfo", "shrug", "spoiler", "status", "stats"],
  );
  assert.deepEqual(
    nativeSuggestions("/p", false, new Set(["ping"])).map((command) => command.name),
    ["pick", "poll", "pomodoro", "password"],
  );
  assert.deepEqual(nativeSuggestions("/ping ", false), []);
  assert.deepEqual(nativeSuggestions("bonjour", false), []);
});

test("chat shortcuts format the outgoing text and escape markdown inside actions and spoilers", () => {
  assert.equal(SHRUG, "¯\\\\\\_(ツ)\\_/¯");
  assert.deepEqual(chatText("shrug", ""), { ok: true, content: SHRUG });
  assert.deepEqual(chatText("shrug", "tant pis"), { ok: true, content: `tant pis ${SHRUG}` });
  assert.deepEqual(chatText("tableflip", ""), { ok: true, content: TABLEFLIP });
  assert.deepEqual(chatText("unflip", "pardon"), { ok: true, content: `pardon ${UNFLIP}` });
  assert.deepEqual(chatText("me", "danse   la *java*"), { ok: true, content: "_danse la \\*java\\*_" });
  assert.equal(chatText("me", "  ").ok, false);
  assert.deepEqual(chatText("spoiler", "Bruce || meurt"), { ok: true, content: "||Bruce \\|\\| meurt||" });
  assert.equal(chatText("spoiler", "").ok, false);
  assert.equal(chatText("ping", "").ok, false);
});

test("dice stay within 1 to 20 dice and 2 to 1000 faces", () => {
  const rolled = rollDice("2d20+5", sequence([0, 0.999]));
  assert.ok(rolled.ok);
  if (rolled.ok) {
    assert.deepEqual(rolled.roll.rolls, [1, 20]);
    assert.equal(rolled.roll.total, 26);
    assert.equal(rollLabel(rolled.roll), "2d20+5 : 1 + 20 + 5 = 26");
  }
  const fallback = rollDice("", sequence([0.5]));
  assert.ok(fallback.ok && fallback.roll.count === 1 && fallback.roll.faces === 6);
  const minus = rollDice("d4 - 2", sequence([0.99]));
  assert.ok(minus.ok && minus.roll.total === 2 && rollLabel(minus.roll) === "1d4-2 : 4 − 2 = 2");
  assert.ok(rollDice(`${DICE_MAX_COUNT}d1000`, Math.random).ok);
  for (const invalid of ["0d6", "21d6", "1d1", "1d1001", "3d6+1001", "abc", "2d", "d", "1d6*2", "-1d6"]) {
    assert.equal(rollDice(invalid, Math.random).ok, false, invalid);
  }
  assert.equal(coinFlip(() => 0.2), "Pile");
  assert.equal(coinFlip(() => 0.7), "Face");
});

test("reminder durations are parsed in english and french units and bounded", () => {
  assert.equal(parseDuration("15m"), 900);
  assert.equal(parseDuration("2h"), 7_200);
  assert.equal(parseDuration("1d"), 86_400);
  assert.equal(parseDuration("1j"), 86_400);
  assert.equal(parseDuration("1h30m"), 5_400);
  assert.equal(parseDuration("15min"), 900);
  assert.equal(parseDuration("2 heures"), 7_200);
  assert.equal(parseDuration("1w"), 604_800);
  assert.equal(parseDuration("15"), null);
  assert.equal(parseDuration("demain"), null);
  assert.deepEqual(splitRemind("15m appeler Paul"), { ok: true, secs: 900, note: "appeler Paul" });
  assert.equal(splitRemind("30s court").ok, false);
  assert.equal(splitRemind("400d trop loin").ok, false);
  assert.equal(splitRemind("15m").ok, false);
  assert.equal(splitRemind("").ok, false);
  assert.equal(durationLabel(5_400), "1 h 30 min");
  assert.equal(durationLabel(42), "42 s");
  assert.equal(durationLabel(90_000), "1 j 1 h");
});

test("the ephemeral feed keeps the 20 most recent messages in fifo order", () => {
  let feed: number[] = [];
  for (let index = 1; index <= 27; index += 1) {
    feed = appendCapped(feed, index);
  }
  assert.equal(ECHO_LIMIT, 20);
  assert.equal(feed.length, 20);
  assert.equal(feed[0], 8);
  assert.equal(feed[19], 27);
  const original = [1, 2];
  const next = appendCapped(original, 3, 2);
  assert.deepEqual(next, [2, 3]);
  assert.deepEqual(original, [1, 2]);
});

test("the diagnostics report is anonymised: no token, email, cookie, identifier or ip", () => {
  const raw = [
    "Authorization: Bearer abcdef0123456789abcdef0123456789",
    "token=5f2b9c1d8e7a6b5c4d3e2f1a0b9c8d7e6f5a4b3c",
    "jwt eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0In0.c2lnbmF0dXJlLWZha2U",
    "Cookie: rcord_session=ZXhhbXBsZQ; theme=dark",
    "Contact : paul.example+test@mail.example.org",
    "Serveur https://chat.example.net:8443/api",
    "IP publique 203.0.113.42, IP privée 192.168.1.20, boucle 127.0.0.1",
    "IPv6 2001:db8::7334 et fe80::1ff:fe23:4567:890a et ::1",
    "Utilisateur 1795541625096123904",
    "Horloge 12:30:45 conservée",
  ].join("\n");
  const masked = anonymizeReport(raw);
  for (const secret of [
    "abcdef0123456789abcdef0123456789",
    "5f2b9c1d8e7a6b5c4d3e2f1a0b9c8d7e6f5a4b3c",
    "eyJhbGciOiJIUzI1NiJ9",
    "ZXhhbXBsZQ",
    "paul.example",
    "chat.example.net",
    "203.0.113.42",
    "192.168.1.20",
    "127.0.0.1",
    "2001:db8::7334",
    "fe80::1ff",
    "1795541625096123904",
  ]) {
    assert.ok(!masked.includes(secret), `${secret} leaked in:\n${masked}`);
  }
  assert.ok(masked.includes("[email masqué]"));
  assert.ok(masked.includes("[IP masquée]"));
  assert.ok(masked.includes("Horloge 12:30:45 conservée"));
  const input: DiagnosticsInput = {
    clientVersion: CLIENT_VERSION,
    serverVersion: "0.1.0",
    serverUptimeSecs: 3_700,
    userAgent: "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/131.0.0.0 Edg/131.0.0.0",
    desktop: true,
    voiceTransport: "SFU",
    voiceMode: "micro actif",
    microphone: "autorisé",
    speakers: "active",
    csp: "active (en-têtes de l'application), aucune violation",
    online: true,
    gatewayStatus: "online",
    language: "fr-FR",
    screen: "1920×1080 à 1x",
  };
  const report = diagnosticsReport(input);
  assert.ok(report.startsWith("Rapport de diagnostic rcord"));
  assert.ok(report.includes("Application de bureau Windows (WebView2)"));
  assert.ok(report.includes("Transport vocal : SFU (micro actif)"));
  assert.ok(report.includes("en ligne depuis 1 h 1 min"));
  assert.ok(!/\b\d{1,3}(\.\d{1,3}){3}\b/.test(report.replace("[IP masquée]", "")));
});

test("echo cards render as typed text segments, never as html", () => {
  const hostile = '<img src=x onerror="alert(1)"> **gras** `code` <script>alert(2)</script> [lien](javascript:alert(3))';
  const segments = echoSegments(hostile);
  assert.ok(segments.every((segment) => ["text", "bold", "code"].includes(segment.kind)));
  assert.equal(segments.map((segment) => segment.text).join(""), hostile.replace("**gras**", "gras").replace("`code`", "code"));
  assert.ok(segments.some((segment) => segment.kind === "text" && segment.text.includes("<script>")));
  assert.deepEqual(segments.find((segment) => segment.kind === "bold"), { kind: "bold", text: "gras" });
  assert.deepEqual(echoSegments(""), []);
  const card = failureCard(failure({ status: 400, code: 40034, message: 'blocked by the AutoMod rule "<b>Insultes</b>"' }));
  assert.equal(card.title, "Message bloqué par AutoMod");
  assert.ok(card.body.includes("<b>Insultes</b>"));
  assert.ok(echoSegments(card.body).every((segment) => segment.kind !== "code"));
});

test("failures become contextual echo explanations with the right shortcut", () => {
  const slow = failureCard(failure({ status: 429, code: 40031, retryAfter: 7 }));
  assert.equal(slow.title, "Mode lent actif");
  assert.equal(slow.until, 1_000_000 + 7_000);
  assert.equal(failureCard(failure({ status: 429, code: 40029, retryAfter: null })).title, "Doucement !");
  const timeout = failureCard(failure({ status: 403, code: 40035, message: "timed out until 1795600000" }));
  assert.equal(timeout.title, "Exclusion temporaire active");
  assert.equal(timeout.until, 1_795_600_000_000);
  const privacy = failureCard(failure({ place: "dm", peerName: "Bob" }));
  assert.equal(privacy.action?.kind, "open-privacy");
  assert.equal(privacy.action?.label, "Ouvrir Confidentialité");
  assert.ok(privacy.body.includes("Bob"));
  assert.equal(failureCard(failure({ place: "dm", blockedByMe: true, peerName: "Bob" })).action?.kind, "open-blocked");
  assert.equal(failureCard(failure({})).title, "Permission manquante");
  const heavy = failureCard(failure({ status: 413, maxFileBytes: 25 * 1024 * 1024 }));
  assert.ok(heavy.body.includes("25 Mio"));
  assert.equal(failureCard(failure({ code: 40055 })).title, "Fil officiel en lecture seule");
  assert.equal(failureCard(failure({ code: 40054 })).tone, "security");
});

test("help lists natives, server commands and shortcuts, or details one command", () => {
  const help = helpDraft("", false, [{ name: "regles", description: "Affiche les règles", origin: "Automatisations" }]);
  assert.ok(help.fields.some((field) => field.label === "/ping"));
  assert.ok(help.fields.some((field) => field.label === "/regles" && field.value.includes("Automatisations")));
  assert.ok(help.fields.some((field) => field.label === "Ctrl+K"));
  assert.ok(!help.fields.some((field) => field.label.startsWith("/ask")));
  assert.equal(helpDraft("roll", false, []).fields[0].value, "/roll [NdM+K]");
  assert.equal(helpDraft("/regles", false, [{ name: "regles", description: "Règles", origin: "Bot" }]).title, "Aide : /regles");
  assert.equal(helpDraft("inconnue", false, []).title, "Commande inconnue");
  assert.equal(securityLevel({ administrator: false, manages: false, mentionsEveryone: false }).startsWith("Élevé"), true);
  assert.equal(securityLevel({ administrator: false, manages: false, mentionsEveryone: true }).startsWith("Modéré"), true);
  assert.equal(securityLevel({ administrator: true, manages: false, mentionsEveryone: false }).startsWith("Faible"), true);
});

test("the client version shown by /diagnostics follows package.json", () => {
  const manifest = JSON.parse(readFileSync(new URL("../package.json", import.meta.url), "utf8")) as { version: string };
  assert.equal(CLIENT_VERSION, manifest.version);
});
