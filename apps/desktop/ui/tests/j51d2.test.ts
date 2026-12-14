import assert from "node:assert/strict";
import { readFileSync, readdirSync, statSync } from "node:fs";
import { join } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { FAILURE_ACTION_LABELS, failureNotice } from "../src/lib/failureNotice.ts";
import type { FailureInput } from "../src/lib/failureNotice.ts";
import {
  CLIENT_VERSION,
  NATIVE_COMMANDS,
  NATIVE_NAMES,
  NATIVE_ORIGIN,
  PASSWORD_DIGITS,
  PASSWORD_LETTERS,
  PASSWORD_SYMBOLS,
  SHRUG,
  TABLEFLIP,
  UNFLIP,
  allowedInSecret,
  anonymizeReport,
  chatText,
  diagnosticsFields,
  diagnosticsReport,
  findNative,
  keptBinding,
  makePassword,
  nativeSuggestions,
  noteContent,
  parseNative,
  parseNote,
  parsePassword,
  parseStatus,
  purgeLegacyStorage,
  routeCommand,
} from "../src/lib/natives.ts";
import type { DiagnosticsInput, NativeBinding } from "../src/lib/natives.ts";
import { SOUND_MANIFEST } from "../src/lib/audio/soundManifest.ts";
import { NATIVES_CARD, RCORD_CARD, SETTINGS_CARD, tourAfter, tourCards } from "../src/lib/welcomeTour.ts";
import { PLAIN_CONTEXT, parseMessage } from "../src/lib/markdown.ts";

const SRC = fileURLToPath(new URL("../src", import.meta.url));

function sourcesUnder(folder: string): string[] {
  return readdirSync(folder).flatMap((entry) => {
    const path = join(folder, entry);
    if (statSync(path).isDirectory()) {
      return sourcesUnder(path);
    }
    return /\.(ts|svelte)$/.test(entry) ? [path] : [];
  });
}

function seeded(seed: number): () => number {
  let state = seed >>> 0;
  return () => {
    state = (Math.imul(state, 1_664_525) + 1_013_904_223) >>> 0;
    return state / 4_294_967_296;
  };
}

function failure(partial: Partial<FailureInput>): FailureInput {
  return {
    status: 403,
    code: null,
    message: "missing permission",
    retryAfter: null,
    place: "channel",
    blockedByMe: false,
    peerName: null,
    maxFileLabel: null,
    now: 1_000_000,
    ...partial,
  };
}

const DIAGNOSTICS: DiagnosticsInput = {
  clientVersion: CLIENT_VERSION,
  serverVersion: "0.1.0",
  serverUptimeSecs: 3_700,
  userAgent: "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/131.0.0.0 Edg/131.0.0.0",
  desktop: true,
  voiceTransport: "SFU",
  voiceMode: "micro actif",
  microphone: "autorisé",
  speakers: "active",
  csp: "active (en-têtes de l'application), aucune violation relevée",
  online: true,
  gatewayStatus: "online",
  language: "fr-FR",
  screen: "1920×1080 à 1x",
  restMs: 12.4,
  gatewayMs: 31.6,
  voiceMs: null,
};

test("the native commands are the nine local ones, under the rcord origin, with their aliases", () => {
  assert.deepEqual(
    NATIVE_COMMANDS.map((command) => command.name).sort(),
    ["diagnostics", "me", "note", "password", "shrug", "spoiler", "status", "tableflip", "unflip"],
  );
  assert.equal(NATIVE_ORIGIN, "Intégrée à rcord");
  assert.equal(findNative("mdp")?.name, "password");
  assert.equal(findNative("/statut")?.name, "status");
  assert.equal(findNative("memo")?.name, "note");
  for (const gone of ["echo", "clear", "help", "poll", "ping", "roll", "timer", "calc", "afk", "recap", "ask", "team"]) {
    assert.equal(findNative(gone), null, gone);
  }
  assert.ok(NATIVE_NAMES.includes("mdp") && NATIVE_NAMES.includes("diagnostics"));
  assert.deepEqual(nativeSuggestions("/").length, NATIVE_COMMANDS.length);
  assert.deepEqual(nativeSuggestions("/s").map((command) => command.name).sort(), ["shrug", "spoiler", "status"]);
  assert.deepEqual(nativeSuggestions("/md").map((command) => command.name), ["password"]);
  assert.deepEqual(nativeSuggestions("/status occupé"), []);
  assert.deepEqual(parseNative("/MDP 32 simple"), { name: "password", args: "32 simple" });
  assert.equal(parseNative("/help"), null);
});

test("a typed native wins over a namesake bot command, a menu pick survives the arguments", () => {
  assert.equal(routeCommand("/note acheter du pain", null), "native");
  assert.equal(routeCommand("/help", null), "app");
  assert.equal(routeCommand("bonjour /note", null), "none");
  const app: NativeBinding = { kind: "app", name: "note", commandId: "42" };
  assert.equal(routeCommand("/note texte du robot", app), "app");
  assert.deepEqual(keptBinding(app, "/note texte du robot"), app);
  assert.equal(keptBinding(app, "/notes autre chose"), null);
  assert.equal(routeCommand("/notes autre chose", app), "app");
  assert.equal(routeCommand("/status occupé", app), "native");
  const native: NativeBinding = { kind: "native", name: "password" };
  assert.deepEqual(keptBinding(native, "/mdp 24"), native);
  assert.equal(keptBinding(native, "/note 24"), null);
  assert.equal(routeCommand("/mdp 24", native), "native");
});

const READ = (content: string) => parseMessage(content, PLAIN_CONTEXT);

test("chat shortcuts format the outgoing text and escape markdown inside actions and spoilers", () => {
  assert.equal(SHRUG, "¯\\\\\\_(ツ)\\_/¯");
  assert.deepEqual(chatText("shrug", "", READ), { ok: true, content: SHRUG });
  assert.deepEqual(chatText("shrug", "tant pis", READ), { ok: true, content: `tant pis ${SHRUG}` });
  assert.deepEqual(chatText("tableflip", "", READ), { ok: true, content: TABLEFLIP });
  assert.deepEqual(chatText("unflip", "pardon", READ), { ok: true, content: `pardon ${UNFLIP}` });
  assert.deepEqual(chatText("me", "danse   la *java*", READ), { ok: true, content: "_danse la \\*java\\*_" });
  assert.equal(chatText("me", "  ", READ).ok, false);
  assert.deepEqual(chatText("spoiler", "Bruce || meurt", READ), { ok: true, content: "||Bruce \\|\\| meurt||" });
  assert.equal(chatText("spoiler", "", READ).ok, false);
  assert.equal(chatText("status", "", READ).ok, false);
});

test("/status reads a presence, a custom text with an optional duration, or clears it", () => {
  assert.deepEqual(parseStatus(""), { ok: true, status: { kind: "show" } });
  assert.deepEqual(parseStatus("off"), { ok: true, status: { kind: "clear" } });
  assert.deepEqual(parseStatus("Occupé"), { ok: true, status: { kind: "presence", status: "dnd", label: "Ne pas déranger" } });
  assert.deepEqual(parseStatus("invisible"), { ok: true, status: { kind: "presence", status: "offline", label: "Invisible" } });
  assert.deepEqual(parseStatus("En réunion 1h"), { ok: true, status: { kind: "custom", text: "En réunion", durationSecs: 3_600 } });
  assert.deepEqual(parseStatus("Au sport pendant 45 min"), { ok: true, status: { kind: "custom", text: "Au sport", durationSecs: 2_700 } });
  assert.deepEqual(parseStatus("Lecture du tome 2"), { ok: true, status: { kind: "custom", text: "Lecture du tome 2", durationSecs: null } });
  assert.deepEqual(parseStatus("1h"), { ok: true, status: { kind: "custom", text: "1h", durationSecs: null } });
  assert.equal(parseStatus("Pause 30s").ok, false);
  assert.equal(parseStatus("Vacances 8 jours").ok, false);
  assert.equal(parseStatus("x".repeat(129)).ok, false);
});

test("/note keeps the text, notes where it came from, and is refused in a secret conversation", () => {
  assert.deepEqual(parseNote("  acheter du pain "), { ok: true, text: "acheter du pain" });
  assert.equal(parseNote("").ok, false);
  assert.equal(parseNote("é".repeat(1801)).ok, false);
  assert.equal(noteContent("relire", null), "relire");
  assert.equal(noteContent("relire", "123"), "relire\n-# Noté depuis <#123>");
  assert.equal(allowedInSecret("note"), false);
  for (const name of ["shrug", "tableflip", "unflip", "me", "spoiler", "status", "password", "diagnostics"] as const) {
    assert.equal(allowedInSecret(name), true, name);
  }
});

test("/password draws from every group, honours the length and never repeats a seed's output", () => {
  assert.deepEqual(parsePassword(""), { ok: true, length: 20, symbols: true });
  assert.deepEqual(parsePassword("32 simple"), { ok: true, length: 32, symbols: false });
  assert.equal(parsePassword("7").ok, false);
  assert.equal(parsePassword("129").ok, false);
  assert.equal(parsePassword("longueur").ok, false);
  for (let seed = 1; seed <= 40; seed += 1) {
    const strong = makePassword(24, true, seeded(seed));
    assert.equal([...strong].length, 24);
    assert.ok([...strong].some((character) => PASSWORD_LETTERS.includes(character)));
    assert.ok([...strong].some((character) => PASSWORD_DIGITS.includes(character)));
    assert.ok([...strong].some((character) => PASSWORD_SYMBOLS.includes(character)));
    const plain = makePassword(8, false, seeded(seed));
    assert.equal(plain.length, 8);
    assert.ok([...plain].every((character) => (PASSWORD_LETTERS + PASSWORD_DIGITS).includes(character)));
  }
  assert.notEqual(makePassword(20, true, seeded(1)), makePassword(20, true, seeded(2)));
  assert.equal(makePassword(16, true, () => 0.999_999_999).length, 16);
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
  const report = diagnosticsReport(DIAGNOSTICS);
  assert.ok(report.startsWith("Rapport de diagnostic rcord"));
  assert.ok(report.includes("Application de bureau Windows (WebView2)"));
  assert.ok(report.includes("Transport vocal : SFU (micro actif)"));
  assert.ok(report.includes("en ligne depuis 1 h 1 min"));
  assert.ok(report.includes("Latence de l'API : 12 ms"));
  assert.ok(report.includes("Latence du gateway : 32 ms"));
  assert.ok(report.includes("Latence de la voix : indisponible"));
  assert.ok(report.includes("Connexion : réseau disponible, temps réel connecté"));
  assert.equal(
    diagnosticsFields({ ...DIAGNOSTICS, online: false, gatewayStatus: "connecting" }).find((field) => field.label === "Connexion")?.value,
    "réseau coupé, temps réel en cours de connexion",
  );
  const quiet = diagnosticsFields({ ...DIAGNOSTICS, voiceTransport: null, voiceMode: null, serverVersion: null, restMs: null });
  assert.equal(quiet.find((field) => field.label === "Serveur")?.value, "injoignable");
  assert.equal(quiet.find((field) => field.label === "Latence de l'API")?.value, "indisponible");
  assert.equal(quiet.find((field) => field.label === "Latence de la voix")?.value, "pas d'appel en cours");
  assert.ok(quiet.every((field) => !/undefined|NaN|null/.test(field.value)));
});

test("the client version shown by /diagnostics follows package.json", () => {
  const manifest = JSON.parse(readFileSync(new URL("../package.json", import.meta.url), "utf8")) as { version: string };
  assert.equal(CLIENT_VERSION, manifest.version);
});

test("the first launch forgets what the old companion kept in the browser, and nothing else", () => {
  const kept = new Map<string, string>([
    ["rcord.echo.timers:42", "[]"],
    ["rcord.echo.rates", "{}"],
    ["rcord.theme", "dark"],
    ["rcord.place", "/channels/1/2"],
  ]);
  const storage = {
    get length() {
      return kept.size;
    },
    key: (index: number) => [...kept.keys()][index] ?? null,
    removeItem: (key: string) => {
      kept.delete(key);
    },
  };
  assert.equal(purgeLegacyStorage(storage), 2);
  assert.deepEqual([...kept.keys()], ["rcord.theme", "rcord.place"]);
  assert.equal(purgeLegacyStorage(storage), 0);
});

test("failures become French notices that keep their shortcut, never raw server text", () => {
  const slow = failureNotice(failure({ status: 429, code: 40031, retryAfter: 7 }));
  assert.equal(slow.title, "Mode lent actif");
  assert.ok(slow.body.includes("7 secondes"));
  assert.equal(failureNotice(failure({ status: 429, code: 40029, retryAfter: null })).title, "Doucement !");
  const timeout = failureNotice(failure({ status: 403, code: 40035, message: "timed out until 1795600000", locale: "fr-FR" }));
  assert.equal(timeout.title, "Exclusion temporaire active");
  assert.ok(timeout.body.includes("Fin de l'exclusion"));
  const privacy = failureNotice(failure({ place: "dm", peerName: "Bob" }));
  assert.equal(privacy.action, "privacy");
  assert.equal(FAILURE_ACTION_LABELS.privacy, "Ouvrir Confidentialité");
  assert.ok(privacy.body.includes("Bob"));
  assert.equal(failureNotice(failure({ place: "dm", blockedByMe: true, peerName: "Bob" })).action, "blocked");
  assert.equal(FAILURE_ACTION_LABELS.blocked, "Voir les personnes bloquées");
  assert.equal(failureNotice(failure({})).title, "Permission manquante");
  assert.ok(failureNotice(failure({ status: 413, maxFileLabel: "25 Mio" })).body.includes("25 Mio"));
  assert.equal(failureNotice(failure({ code: 40055 })).title, "Fil officiel en lecture seule");
  assert.equal(failureNotice(failure({ code: 40054 })).title, "Compte officiel protégé");
  const automod = failureNotice(failure({ status: 400, code: 40034, message: 'blocked by the AutoMod rule "<b>Insultes</b>"' }));
  assert.equal(automod.title, "Message bloqué par AutoMod");
  assert.ok(automod.body.includes("« <b>Insultes</b> »"));
  const odd = failureNotice(failure({ status: 409, message: "conflict with an internal state" }));
  assert.equal(odd.body, "Le serveur a refusé cette action (erreur 409).");
  assert.ok(!odd.body.includes("conflict"));
  assert.equal(failureNotice(failure({ status: 0, place: "dm" })).title, "Serveur injoignable");
});

test("the tour presents rcord, then the official bot or the built-in commands, then the settings", () => {
  const withBot = tourCards("Nex");
  assert.deepEqual(withBot.map((card) => card.id), ["rcord", "official", "settings"]);
  assert.equal(withBot[0], RCORD_CARD);
  assert.equal(withBot[2], SETTINGS_CARD);
  assert.equal(withBot[1].title, "Nex, le bot officiel de l'instance");
  assert.deepEqual(withBot[1].actions, [{ kind: "open-official", label: "Écrire à Nex" }]);
  assert.ok(withBot[1].fields.some((field) => field.label === "/help" && field.command));
  assert.ok(withBot[1].fields.some((field) => field.label === "/config voir" && field.command));
  const without = tourCards(null);
  assert.deepEqual(without.map((card) => card.id), ["rcord", "natives", "settings"]);
  assert.equal(without[1], NATIVES_CARD);
  assert.ok(NATIVES_CARD.fields.every((field) => findNative(field.label) !== null));
  assert.deepEqual(SETTINGS_CARD.actions.map((action) => action.kind), ["voice", "appearance", "keybinds"]);
  assert.equal(tourAfter(0, "next", 3), 1);
  assert.equal(tourAfter(2, "next", 3), null);
  assert.equal(tourAfter(1, "skip", 3), null);
  for (const card of [...withBot, ...without]) {
    assert.ok(!/echo|compagnon/i.test(`${card.title} ${card.body} ${card.fields.map((field) => `${field.label} ${field.value}`).join(" ")}`), card.id);
  }
});

test("the client keeps no companion code, no timer sound and no html sink in its new surfaces", () => {
  assert.ok(!Object.keys(SOUND_MANIFEST).some((id) => id.endsWith(".timer")));
  const leftovers: string[] = [];
  for (const path of sourcesUnder(SRC)) {
    const text = readFileSync(path, "utf8");
    const lines = text
      .split("\n")
      .filter((line) => /\b[Ee]cho(?![a-z])|\bECHO|[Cc]ompanion|[Cc]ompagnon|COMPAGNON/.test(line))
      .filter((line) => !/echoCancellation|echo-cancellation|words\("echo |"rcord\.echo"/.test(line));
    for (const line of lines) {
      leftovers.push(`${path}: ${line.trim()}`);
    }
  }
  assert.deepEqual(leftovers, []);
  const systemApi = readFileSync(join(SRC, "lib", "systemApi.ts"), "utf8");
  const serverRoutes = readFileSync(fileURLToPath(new URL("../../../../crates/rcord-server/src/api/instance_ai.rs", import.meta.url)), "utf8");
  for (const route of ["/instance/status", "/admin/instance-ai"]) {
    assert.ok(systemApi.includes(`"${route}"`), route);
    assert.ok(serverRoutes.includes(`"${route}"`), route);
  }
  for (const name of ["NativeDialog.svelte", "OnboardingTour.svelte", "SlashMenu.svelte", "DmConversation.svelte", "DmView.svelte"]) {
    const text = readFileSync(join(SRC, "components", name), "utf8");
    assert.ok(!text.includes("{@html"), name);
    assert.ok(!text.includes("innerHTML"), name);
  }
  const nativeRun = readFileSync(join(SRC, "lib", "nativeRun.ts"), "utf8");
  assert.ok(nativeRun.includes("crypto.getRandomValues"));
  assert.ok(!nativeRun.includes("Math.random"));
});

test("the official badge is reserved to the designated bot and the system account", () => {
  const badge = readFileSync(join(SRC, "components", "OfficialBadge.svelte"), "utf8");
  assert.ok(badge.includes("var(--rcord-accent)") && badge.includes("var(--rcord-text-on-accent)"));
  assert.ok(!/#[0-9a-f]{3,8}\b/i.test(badge.slice(badge.indexOf("<style>"))));
  const list = readFileSync(join(SRC, "components", "DmView.svelte"), "utf8");
  assert.ok(list.includes("first?.bot === true && first.official === true"));
  const conversation = readFileSync(join(SRC, "components", "DmConversation.svelte"), "utf8");
  assert.ok(conversation.includes("const officialBot = $derived(botPeer?.official === true);"));
  assert.ok(conversation.includes("{#if botPeer !== null && !officialBot}"));
});
