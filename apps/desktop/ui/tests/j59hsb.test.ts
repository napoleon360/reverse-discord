import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { registerHooks } from "node:module";
import { join } from "node:path";
import { test } from "node:test";
import { sanitizeUserCss } from "../src/lib/customTheme.ts";
import { configureSoundEngine, playSound, preloadSounds, setPluginSoundOverrides, setSoundOverrides, soundSource, unlockAudio } from "../src/lib/audio/soundEngine.ts";
import type { EngineBuffer, EngineEnv, EngineParam, EngineSource, SoundOverride } from "../src/lib/audio/soundEngine.ts";
import { SOUND_MANIFEST } from "../src/lib/audio/soundManifest.ts";
import { KNOWN_PERMISSIONS, buildArchive, verifyArchive } from "../src/lib/mods/modFormat.ts";

registerHooks({
  resolve(specifier, context, nextResolve) {
    if (specifier.startsWith(".") && !/\.[a-z]+$/.test(specifier) && context.parentURL?.includes("/src/lib/")) {
      return nextResolve(`${specifier}.ts`, context);
    }
    return nextResolve(specifier, context);
  },
});

const bridge = await import("../src/lib/plugins/bridge.ts");
const { PERMISSION_INFO, acceptPending, addedPermissions, freshGrant, homonymOf, planUpdate, unusualName } = await import("../src/lib/plugins/permissions.ts");
const { LOOKALIKES } = await import("../src/lib/plugins/lookalikes.ts");
const tree = await import("../src/lib/plugins/uiTree.ts");
const install = await import("../src/lib/plugins/install.ts");

const UI = join(import.meta.dirname, "..");
const ROOT = join(UI, "..", "..", "..");
const PLUGIN_COMPONENTS = join(UI, "src", "components", "plugins");
const DEPS = { css: (css: string) => sanitizeUserCss(css).issues.map((issue) => issue.kind), soundIds: new Set<string>(Object.keys(SOUND_MANIFEST)) };
const TOKEN = "a".repeat(64);
const ALL = [...KNOWN_PERMISSIONS];

function frame(kind: string, payload: string, token = TOKEN): string {
  return `${token}${kind}${payload}`;
}

function call(method: string, params: unknown, id = 1): string {
  return JSON.stringify({ id, method, params });
}

test("a bridge token is 256 random bits written as 64 hex digits and compared in constant shape", () => {
  const token = bridge.newToken((bytes) => bytes.fill(0xab));
  assert.equal(token, "ab".repeat(32));
  assert.equal(bridge.TOKEN_BYTES * 8, 256);
  assert.equal(bridge.tokensMatch(token, token), true);
  assert.equal(bridge.tokensMatch(token, `${token.slice(0, -1)}c`), false);
  assert.equal(bridge.tokensMatch(token, token.slice(0, 10)), false);
});

test("a frame is read only from the plugin iframe, with the opaque origin, the token and a string payload", () => {
  const good = frame("m", '{"ready":1}');
  assert.deepEqual(bridge.readFrame(good, TOKEN, "null", true), { ok: true, frame: { kind: "m", payload: '{"ready":1}' } });
  assert.deepEqual(bridge.readFrame(good, TOKEN, "null", false), { ok: false, violation: null }, "a message from another window is ignored");
  assert.deepEqual(bridge.readFrame(good, TOKEN, "http://127.0.0.1", true), { ok: false, violation: null }, "a non opaque origin is ignored");
  assert.deepEqual(bridge.readFrame(frame("m", "{}", "b".repeat(64)), TOKEN, "null", true), { ok: false, violation: null }, "a forged token is ignored");
  assert.deepEqual(bridge.readFrame({ token: TOKEN }, TOKEN, "null", true), { ok: false, violation: null }, "a structured object never reaches the parser");
  assert.deepEqual(bridge.readFrame(frame("x", "{}"), TOKEN, "null", true), { ok: false, violation: null });
});

test("an oversized or non textual message reported by the sandbox is a watchdog violation", () => {
  assert.deepEqual(bridge.readFrame(frame("s", ""), TOKEN, "null", true), { ok: false, violation: "size" });
  assert.deepEqual(bridge.readFrame(frame("t", ""), TOKEN, "null", true), { ok: false, violation: "type" });
  const ascii = "x".repeat(bridge.MESSAGE_MAX_BYTES + 1);
  assert.deepEqual(bridge.readFrame(frame("m", ascii), TOKEN, "null", true), { ok: false, violation: "size" });
  const wide = "é".repeat(bridge.MESSAGE_MAX_BYTES / 2 + 1);
  assert.ok(wide.length < bridge.MESSAGE_MAX_BYTES);
  assert.deepEqual(bridge.readFrame(frame("m", wide), TOKEN, "null", true), { ok: false, violation: "size" }, "the limit counts UTF-8 bytes, not characters");
  const exact = "x".repeat(bridge.MESSAGE_MAX_BYTES);
  assert.equal(bridge.readFrame(frame("m", exact), TOKEN, "null", true).ok, true);
  const crash = bridge.readFrame(frame("c", "e".repeat(500)), TOKEN, "null", true);
  assert.ok(crash.ok && crash.frame.kind === "c" && crash.frame.payload.length === 200);
});

test("inbound calls follow a strict schema and every method needs its own permission", () => {
  assert.deepEqual(bridge.readInbound('{"ready":1}', []), { kind: "ready" });
  assert.deepEqual(bridge.readInbound('{"pong":7}', []), { kind: "pong", n: 7 });
  for (const payload of ["nope", "[]", '{"id":0,"method":"storage.keys","params":null}', '{"id":1.5,"method":"storage.keys","params":null}', '{"id":1,"method":"storage.keys","params":null,"extra":1}']) {
    const result = bridge.readInbound(payload, ALL);
    assert.equal(result.kind, "refused", payload);
    assert.equal(result.kind === "refused" && result.code, "schema", payload);
  }
  const unknown = bridge.readInbound(call("messages.send", { content: "hi" }), ALL);
  assert.ok(unknown.kind === "refused" && unknown.code === "unknown-method");
  for (const [method, permission] of Object.entries(bridge.METHOD_PERMISSIONS)) {
    const denied = bridge.readInbound(call(method, null), ALL.filter((entry) => entry !== permission));
    assert.ok(denied.kind === "refused" && denied.code === "permission", `${method} without ${permission}`);
    assert.ok(KNOWN_PERMISSIONS.includes(permission), permission);
  }
  for (const permission of Object.values(bridge.EVENT_PERMISSIONS)) {
    assert.ok(KNOWN_PERMISSIONS.includes(permission), permission);
  }
});

test("no bridge method reaches the network, messages, keys or security settings", () => {
  const methods = Object.keys(bridge.METHOD_PERMISSIONS);
  assert.equal(methods.length, 18);
  for (const method of methods) {
    assert.doesNotMatch(method, /fetch|http|message|send|token|session|secur|password|e2ee|crypt|setting|eval|html/i, method);
  }
  for (const forbidden of ["messages.send", "settings.set", "keys.read", "net.fetch", "ui.setHtml"]) {
    const result = bridge.readInbound(call(forbidden, {}), ALL);
    assert.ok(result.kind === "refused" && result.code === "unknown-method", forbidden);
  }
});

test("hostile parameters are refused before anything is drawn or stored", () => {
  const refused = (method: string, params: unknown): void => {
    const result = bridge.readInbound(call(method, params), ALL);
    assert.ok(result.kind === "refused" && result.code === "schema", `${method} ${JSON.stringify(params).slice(0, 80)}`);
  };
  refused("ui.setToolbarButton", { label: "x", icon: "javascript:alert(1)", actionId: "a" });
  refused("ui.setToolbarButton", { label: "x", icon: "bell", actionId: "a", html: "<b>" });
  refused("ui.setPanel", { title: "t", tree: [{ type: "iframe", src: "https://evil.example" }] });
  refused("ui.setPanel", { title: "t", tree: [{ type: "list", items: [{ type: "list", items: [{ type: "list", items: [{ type: "list", items: [] }] }] }] }] });
  refused("ui.setPanel", { title: "t", tree: Array.from({ length: tree.TREE_NODES_MAX + 1 }, () => ({ type: "divider" })) });
  refused("commands.register", { name: "ping", description: "" });
  refused("commands.register", { name: "mod-", description: "" });
  refused("commands.register", { name: "PING-MOD", description: "" });
  refused("commands.register", { name: "help", description: "" });
  refused("commands.reply", { invocation: "0123456789abcdef" });
  refused("storage.set", { key: "a b", value: "x" });
  refused("storage.set", { key: "a", value: 3 });
  refused("sounds.override", { sound: "chat.message", file: "https://evil.example/a.ogg" });
  refused("theme.setCss", { css: "a".repeat(bridge.CSS_MAX_BYTES + 1) });
  refused("notify.toast", { text: 42 });
  const ok = bridge.readInbound(call("commands.register", { name: "ping-mod", description: "Répond pong" }), ALL);
  assert.ok(ok.kind === "call" && ok.method === "commands.register" && ok.params.name === "ping-mod");
  assert.ok(bridge.readInbound(call("commands.register", { name: "mod-dice", description: "Lance un dé" }), ALL).kind === "call");
});

test("markup sent by a plugin stays plain text and invisible characters are stripped", () => {
  const payload = '<img src=x onerror=alert(1)>';
  const toast = bridge.readInbound(call("notify.toast", { text: `${payload}\u202E\u200B` }), ALL);
  assert.ok(toast.kind === "call" && toast.method === "notify.toast");
  assert.equal(toast.params.text, payload);
  const panel = bridge.readInbound(call("ui.setPanel", { title: payload, tree: [{ type: "text", text: payload }, { type: "badge", text: "<script>", tone: "danger" }] }), ALL);
  assert.ok(panel.kind === "call" && panel.method === "ui.setPanel");
  assert.equal(panel.params.title, payload.slice(0, tree.TITLE_MAX));
  assert.equal(tree.treeText(panel.params.tree), `${payload} <script>`);
  for (const file of readdirSync(PLUGIN_COMPONENTS)) {
    const source = readFileSync(join(PLUGIN_COMPONENTS, file), "utf8");
    assert.doesNotMatch(source, /\{@html|innerHTML|outerHTML|insertAdjacentHTML/, file);
  }
});

test("the call meter allows 30 calls per second and the toast meter 3 per 10 seconds", () => {
  const calls = new bridge.Meter(bridge.CALLS_PER_SECOND_MAX, bridge.CALL_WINDOW_MS);
  for (let index = 0; index < 30; index += 1) {
    assert.equal(calls.allow(1_000), true);
  }
  assert.equal(calls.allow(1_500), false);
  assert.equal(calls.allow(2_000), true);
  const toasts = new bridge.Meter(bridge.TOASTS_MAX, bridge.TOAST_WINDOW_MS);
  assert.deepEqual([0, 1, 2, 3].map((n) => toasts.allow(n * 1_000)), [true, true, true, false]);
  assert.equal(toasts.allow(10_000), true);
});

test("the heartbeat flags a plugin silent for more than two seconds, but not a busy host or a hidden window", () => {
  const beat = new bridge.Heartbeat(0);
  let now = 0;
  const step = (answer: boolean, visible = true): boolean => {
    now += bridge.HEARTBEAT_MS;
    const blocked = beat.blocked(now, visible);
    const n = beat.ping(now);
    if (answer) {
      beat.pong(n, now + 5);
    }
    return blocked;
  };
  for (let index = 0; index < 10; index += 1) {
    assert.equal(step(true), false);
  }
  const silent = [false, false, false, false, false, true].map(() => step(false));
  assert.equal(silent.indexOf(true), 5, "blocked between 2 and 2.5 seconds after the first unanswered ping");
  const lagged = new bridge.Heartbeat(0);
  lagged.ping(0);
  assert.equal(lagged.blocked(3_000, true), false, "a frozen host tab does not blame the plugin");
  const hidden = new bridge.Heartbeat(0);
  hidden.ping(0);
  assert.equal(hidden.blocked(500, false), false);
  assert.equal(hidden.blocked(3_000, true), false);
});

test("two crashes in a row quarantine a plugin, a crash after a stable minute restarts it", () => {
  const first = bridge.crashVerdict({ count: 0, at: 0 }, 100_000);
  assert.equal(first.quarantine, false);
  assert.equal(bridge.crashVerdict(first.book, 110_000).quarantine, true);
  assert.equal(bridge.crashVerdict(first.book, 100_000 + bridge.STABLE_AFTER_MS + 1).quarantine, false);
});

test("forged heartbeat answers and repeated ready frames are metered like calls, so a flood of them is quarantined", () => {
  const beat = new bridge.Heartbeat(0);
  const pong = (n: number) => bridge.readInbound(JSON.stringify({ pong: n }), ALL);
  const ready = bridge.readInbound(JSON.stringify({ ready: 1 }), ALL);
  assert.equal(bridge.admit(ready, beat, false, 0), "ready");
  assert.equal(bridge.admit(ready, beat, true, 0), "metered", "a second ready");
  const first = beat.ping(500);
  const second = beat.ping(1_000);
  assert.equal(bridge.admit(pong(first), beat, true, 1_010), "pong");
  assert.equal(bridge.admit(pong(first), beat, true, 1_011), "metered", "the same answer twice");
  assert.equal(bridge.admit(pong(0), beat, true, 1_012), "metered", "an answer to no ping");
  assert.equal(bridge.admit(pong(second + 1), beat, true, 1_013), "metered", "an answer to a ping never sent");
  assert.equal(bridge.admit(pong(second), beat, true, 1_014), "pong", "a late answer to a ping still pending");
  const meter = new bridge.Meter(bridge.CALLS_PER_SECOND_MAX, bridge.CALL_WINDOW_MS);
  let allowed = 0;
  for (let index = 0; index < 100; index += 1) {
    if (bridge.admit(pong(1), beat, true, 2_000) === "metered" && meter.allow(2_000)) {
      allowed += 1;
    }
  }
  assert.equal(allowed, bridge.CALLS_PER_SECOND_MAX, "the 31st forged answer trips the call meter");
  const runtime = readFileSync(join(UI, "src", "lib", "plugins", "runtime.ts"), "utf8");
  const dispatch = runtime.slice(runtime.indexOf("function onMessage("), runtime.indexOf("function markReady("));
  const beforeMeter = dispatch.slice(0, dispatch.indexOf("if (!host.calls.allow(now)) {"));
  assert.match(beforeMeter, /const admission = admit\(inbound, host\.beat, host\.ready, now\);/);
  assert.doesNotMatch(beforeMeter, /inbound\.kind/, "only the admission decides what skips the call meter");
});

test("every frame a plugin can make is metered, stops it or is dropped unread, and only a pending heartbeat answer or the first ready skips the meter", () => {
  const read = (kind: string, payload: string) => bridge.readFrame(frame(kind, payload), TOKEN, "null", true);
  assert.deepEqual(read("s", "70000"), { ok: false, violation: "size" }, "an oversized message stops the plugin");
  assert.deepEqual(read("t", ""), { ok: false, violation: "type" }, "a message that is not text stops the plugin");
  assert.deepEqual(read("c", "boom"), { ok: true, frame: { kind: "c", payload: "boom" } }, "a crash report goes to the crash book");
  for (const kind of ["x", "i", "p", "M"]) {
    assert.deepEqual(read(kind, '{"ready":1}'), { ok: false, violation: null }, `unknown kind ${kind}`);
  }
  assert.deepEqual(bridge.readFrame(TOKEN, TOKEN, "null", true), { ok: false, violation: null }, "a token without a kind");
  assert.deepEqual(bridge.readFrame(frame("m", '{"ready":1}', "b".repeat(64)), TOKEN, "null", true), { ok: false, violation: null }, "another token");
  assert.deepEqual(bridge.readFrame({ toString: () => frame("m", "{}") }, TOKEN, "null", true), { ok: false, violation: null }, "not a string");
  const beat = new bridge.Heartbeat(0);
  const pending = beat.ping(0);
  const metered: Array<[string, string, readonly string[]]> = [
    ["unreadable JSON", "{", ALL],
    ["a JSON string", '"ready"', ALL],
    ["an array", "[1]", ALL],
    ["null", "null", ALL],
    ["a number", "1", ALL],
    ["a ready with another value", '{"ready":2}', ALL],
    ["a ready with an extra key", '{"ready":1,"x":1}', ALL],
    ["a fractional pong", '{"pong":1.5}', ALL],
    ["a pong written as text", '{"pong":"1"}', ALL],
    ["a pong with an extra key", '{"pong":1,"x":1}', ALL],
    ["a call without id", '{"method":"storage.keys","params":null}', ALL],
    ["a call with an extra key", '{"id":1,"method":"storage.keys","params":null,"x":1}', ALL],
    ["an unknown method", '{"id":2,"method":"net.fetch","params":null}', ALL],
    ["a prototype key as method", '{"id":3,"method":"__proto__","params":null}', ALL],
    ["a method without its permission", '{"id":4,"method":"notify.toast","params":{"text":"x"}}', []],
    ["bad parameters", '{"id":5,"method":"storage.get","params":{"key":""}}', ALL],
    ["a valid call", '{"id":6,"method":"storage.keys","params":null}', ALL],
  ];
  for (const [what, payload, granted] of metered) {
    const checked = read("m", payload);
    assert.ok(checked.ok, what);
    const inbound = bridge.readInbound(checked.ok ? checked.frame.payload : "", granted);
    assert.equal(bridge.admit(inbound, beat, true, 10), "metered", what);
    assert.equal(bridge.admit(inbound, beat, false, 10), "metered", `${what}, before the plugin is ready`);
  }
  assert.equal(bridge.admit(bridge.readInbound(JSON.stringify({ pong: pending }), ALL), beat, true, 20), "pong", "the pending answer still skips the meter");
});

test("a plugin name, author or description carrying a direction control is refused, so it cannot move the words of rcord around it", async () => {
  const code = new TextEncoder().encode("rcord.version;");
  const manifest = { id: "audit.direction", name: "Ping", version: "1.0.0", author: "Essai", description: "Sonde", class: "plugin", permissions: [], main: "probe.js" };
  const verdict = async (patch: Record<string, string>) => verifyArchive(await buildArchive({ ...manifest, ...patch }, [{ path: "probe.js", bytes: code }]), DEPS);
  for (const point of [0x202a, 0x202b, 0x202c, 0x202d, 0x202e, 0x2066, 0x2067, 0x2068, 0x2069]) {
    for (const field of ["name", "author", "description"]) {
      const result = await verdict({ [field]: `Ping ${String.fromCodePoint(point)}gniP` });
      assert.equal(result.ok ? null : result.code, "manifest-invalid", `${field} with U+${point.toString(16)}`);
    }
  }
  assert.ok((await verdict({})).ok, "the same manifest without a direction control is accepted");
  assert.ok((await verdict({ name: String.fromCodePoint(0x5e4, 0x5d9, 0x5e0, 0x5d2) })).ok, "a name written in a right-to-left script stays accepted");
  assert.ok((await verdict({ name: "Mon plugin « doux »" })).ok, "guillemets stay accepted");
});

test("the consent window draws the plugin name in its own isolated frame, so guillemets in a name cannot pose as the words of rcord", () => {
  const source = readFileSync(join(PLUGIN_COMPONENTS, "PluginConsentModal.svelte"), "utf8");
  const heading = source.slice(source.indexOf('<h2 class="ui-dialog-title"'), source.indexOf("</h2>") + "</h2>".length);
  assert.match(heading, /\{titleLead\} « <bdi class="plugin-text" data-testid="plugin-consent-name">\{mod\.manifest\.name\}<\/bdi> »\{titleTail\}<\/h2>$/);
  assert.equal((source.match(/mod\.manifest\.name/g) ?? []).length, 1, "the name is never written into a sentence of rcord nor in a label, only in its frame");
  const chip = source.slice(source.indexOf(".plugin-text {"), source.indexOf("}", source.indexOf(".plugin-text {")));
  assert.match(chip, /border: 1px solid var\(--rcord-border-subtle\);/);
  assert.match(chip, /background-color: var\(--rcord-surface-inset\);/);
});

test("the consent window frames the author and labels the description as written by the plugin, so neither can pass for a line of rcord", () => {
  const source = readFileSync(join(PLUGIN_COMPONENTS, "PluginConsentModal.svelte"), "utf8");
  const summary = source.slice(source.indexOf('id="plugin-consent-summary"'), source.indexOf("</p>", source.indexOf('id="plugin-consent-summary"')));
  assert.match(summary, /· par <bdi class="plugin-text" data-testid="plugin-consent-author">\{mod\.manifest\.author\}<\/bdi>\s*$/);
  assert.equal((source.match(/mod\.manifest\.author/g) ?? []).length, 1, "the author is only shown inside its frame");
  const about = source.slice(source.indexOf('<section class="about"'), source.indexOf("</section>", source.indexOf('<section class="about"')));
  assert.match(about, /aria-labelledby="plugin-consent-about"/);
  assert.match(about, /<h3 id="plugin-consent-about">Description fournie par le plugin<\/h3>/);
  assert.match(about, /<p class="description" data-testid="plugin-consent-description"><bdi>\{mod\.manifest\.description\}<\/bdi><\/p>/);
  assert.equal((source.match(/\{mod\.manifest\.description\}/g) ?? []).length, 1, "the description is only shown under its label");
  const box = source.slice(source.indexOf("  .description {"), source.indexOf("}", source.indexOf("  .description {")));
  assert.match(box, /border: 1px solid var\(--rcord-border-subtle\);/);
  assert.doesNotMatch(box, /text-strong/, "the words of the plugin are not drawn in the strong voice of rcord");
});

test("the dialog that grants a plugin its permissions frames its name and author, so neither can pass for a line of rcord next to the Accepter button", () => {
  const source = readFileSync(join(PLUGIN_COMPONENTS, "PluginDialog.svelte"), "utf8");
  const head = source.slice(source.indexOf('<h2 class="ui-dialog-title"'), source.indexOf("</p>", source.indexOf('<h2 class="ui-dialog-title"')));
  assert.match(head, /\{titleLead\} « <bdi class="plugin-text" data-testid="plugin-dialog-name">\{plugin\.name\}<\/bdi> »<\/h2>/);
  assert.match(head, /· par <bdi class="plugin-text" data-testid="plugin-dialog-author">\{plugin\.author\}<\/bdi>$/);
  assert.equal((source.match(/plugin\.name/g) ?? []).length, 1, "the name is only shown in its frame");
  assert.equal((source.match(/plugin\.author/g) ?? []).length, 1, "the author is only shown in its frame");
  const chip = source.slice(source.indexOf(".plugin-text {"), source.indexOf("}", source.indexOf(".plugin-text {")));
  assert.match(chip, /border: 1px solid var\(--rcord-border-subtle\);/);
  assert.match(chip, /background-color: var\(--rcord-surface-inset\);/);
});

test("a plugin name, author or description carrying a direction mark is refused like the other direction controls", async () => {
  const code = new TextEncoder().encode("rcord.version;");
  const manifest = { id: "audit.marks", name: "Ping", version: "1.0.0", author: "Essai", description: "Sonde", class: "plugin", permissions: [], main: "probe.js" };
  const verdict = async (patch: Record<string, string>) => verifyArchive(await buildArchive({ ...manifest, ...patch }, [{ path: "probe.js", bytes: code }]), DEPS);
  for (const point of [0x61c, 0x200e, 0x200f]) {
    for (const field of ["name", "author", "description"]) {
      const result = await verdict({ [field]: `Ping ${String.fromCodePoint(point)}» 989` });
      assert.equal(result.ok ? null : result.code, "manifest-invalid", `${field} with U+${point.toString(16)}`);
    }
  }
  assert.ok((await verdict({})).ok, "the same manifest without a direction mark is accepted");
});

test("the quarantine alert shows the plugin name in its own frame beside its identifier, so a name cannot pose as rcord in the alert that asks you to relaunch it", () => {
  const runtime = readFileSync(join(UI, "src", "lib", "plugins", "runtime.ts"), "utf8");
  const start = runtime.indexOf("async function quarantine(");
  const alert = runtime.slice(start, runtime.indexOf("}, 15_000);", start));
  assert.match(alert, /title: "Plugin mis en quarantaine",/);
  assert.match(alert, /plugin: \{ name: host\.meta\.name, id: host\.meta\.id \},/);
  assert.doesNotMatch(alert, /\$\{[^}]*\.name\}/, "the name is never written into the title or the body of the alert");
  const stack = readFileSync(join(UI, "src", "components", "ToastStack.svelte"), "utf8");
  assert.match(stack, /<bdi class="plugin-text" data-testid="toast-plugin-name">\{toast\.plugin\.name\}<\/bdi>/);
  assert.match(stack, /<code class="plugin-id">\{toast\.plugin\.id\}<\/code>/);
  assert.equal((stack.match(/toast\.plugin\.name/g) ?? []).length, 1, "the name is only drawn inside its frame");
  const chip = stack.slice(stack.indexOf(".plugin-text {"), stack.indexOf("}", stack.indexOf(".plugin-text {")));
  assert.match(chip, /border: 1px solid var\(--rcord-border-subtle\);/);
});

test("a plugin notification is signed by its framed name and its identifier, never by a sentence of rcord with the name inside", () => {
  const runtime = readFileSync(join(UI, "src", "lib", "plugins", "runtime.ts"), "utf8");
  const call = runtime.slice(runtime.indexOf('case "notify.toast":'), runtime.indexOf('case "sounds.override":'));
  assert.match(call, /pushToast\(\{ title: "Notification d'un plugin", body: call\.params\.text, tone: "info", action: null, plugin: \{ name: host\.meta\.name, id: host\.meta\.id \} \}, 6_000\);/);
  assert.doesNotMatch(call, /\$\{/, "no plugin text is written into the title");
});

test("a command conflict and the sandbox frame name a plugin by its identifier, and the runtime never writes a plugin name into a sentence", () => {
  const runtime = readFileSync(join(UI, "src", "lib", "plugins", "runtime.ts"), "utf8");
  assert.match(runtime, /return fail\(`\/\$\{call\.params\.name\} est déjà fournie par le plugin d'identifiant \$\{taken\.pluginId\}`\);/);
  assert.match(runtime, /frame\.setAttribute\("title", `Plugin isolé \$\{meta\.id\}`\);/);
  const written = (runtime.match(/\$\{[^}]*(?:\.name|pluginName)\}/g) ?? []).filter((found) => found !== "${call.params.name}");
  assert.deepEqual(written, [], "only a command name, made of lowercase letters, digits and hyphens, is written into a sentence");
});

test("the plugins tab frames the plugin name in every notice, and each row shows the identifier and frames the author", () => {
  const panel = readFileSync(join(PLUGIN_COMPONENTS, "PluginsPanel.svelte"), "utf8");
  assert.doesNotMatch(panel, /`[^`]*\$\{[^}]*manifest\.name\}[^`]*`/, "no notice writes the name into a sentence");
  assert.equal((panel.match(/name: (?:pending\.)?mod\.manifest\.name, tail: /g) ?? []).length, 5, "the five notices carry the name apart from their text");
  assert.match(panel, /\{notice\.lead\}<bdi class="plugin-text" data-testid="plugins-notice-name">\{notice\.name\}<\/bdi>\{notice\.tail\}/);
  assert.match(panel, /<strong class="name">\{plugin\.name\}<\/strong>\s*<code class="plugin-id" data-testid="plugin-id">\{plugin\.id\}<\/code>/);
  assert.match(panel, /v\{plugin\.version\} · par <bdi class="plugin-text" data-testid="plugin-author">\{plugin\.author\}<\/bdi> · \{formatBytes\(plugin\.size\)\}/);
  assert.equal((panel.match(/\{plugin\.author\}/g) ?? []).length, 1, "the author is only shown inside its frame");
  const chip = panel.slice(panel.indexOf(".plugin-text {"), panel.indexOf("}", panel.indexOf(".plugin-text {")));
  assert.match(chip, /border: 1px solid var\(--rcord-border-subtle\);/);
});

test("a plugin that bears the name of another installed plugin is flagged with the other identifier, whatever the case, width or invisible characters", () => {
  const installed = [
    { id: "ping.ref", name: "Ping" },
    { id: "autre", name: "Autre" },
  ];
  assert.equal(homonymOf(installed, "ping.twin", "Ping"), "ping.ref");
  assert.equal(homonymOf(installed, "ping.twin", "  PING "), "ping.ref", "case and spaces");
  assert.equal(homonymOf(installed, "ping.twin", String.fromCodePoint(0xff30, 0xff49, 0xff4e, 0xff47)), "ping.ref", "full-width letters");
  assert.equal(homonymOf(installed, "ping.twin", `Pi${String.fromCodePoint(0x200b)}ng`), "ping.ref", "an invisible character");
  assert.equal(homonymOf(installed, "ping.ref", "Ping"), null, "an update of the same plugin");
  assert.equal(homonymOf(installed, "ping.twin", "Pong"), null);
  assert.equal(homonymOf(installed, "ping.twin", "Pling"), null);
});

test("a plugin whose name only looks like the name of another installed plugin is flagged the same way, letter by letter", () => {
  const installed = [
    { id: "ping.ref", name: "Ping" },
    { id: "cloud.ref", name: "Cloud" },
    { id: "modem.ref", name: "Modem" },
    { id: "vue.ref", name: "Wave" },
  ];
  const from = (...codes: number[]): string => String.fromCodePoint(...codes);
  assert.equal(homonymOf(installed, "twin", `${from(0x420)}${from(0x456)}ng`), "ping.ref", "Cyrillic letters");
  assert.equal(homonymOf(installed, "twin", `${from(0x3a1)}${from(0x3b9)}ng`), "ping.ref", "Greek letters");
  assert.equal(homonymOf(installed, "twin", `Pin${from(0x581)}`), "ping.ref", "an Armenian letter");
  assert.equal(homonymOf(installed, "twin", `Pi${from(0x300)}ng`), "ping.ref", "an accent");
  assert.equal(homonymOf(installed, "twin", from(0x1d40f, 0x1d422, 0x1d427, 0x1d420)), "ping.ref", "mathematical letters");
  assert.equal(homonymOf(installed, "twin", "CIoud"), "cloud.ref", "a capital I for an l");
  assert.equal(homonymOf(installed, "twin", "C1oud"), "cloud.ref", "a one for an l");
  assert.equal(homonymOf(installed, "twin", "Cl0ud"), "cloud.ref", "a zero for an o");
  assert.equal(homonymOf(installed, "twin", "Modern"), "modem.ref", "r and n for an m");
  assert.equal(homonymOf(installed, "twin", "VVave"), "vue.ref", "two v for a w");
  const consent = readFileSync(join(PLUGIN_COMPONENTS, "PluginConsentModal.svelte"), "utf8");
  assert.match(consent, /Un autre plugin installé porte déjà ce nom, ou un nom qui s'y confond à l'écran, sous l'identifiant/);
});

test("a name written with a sign seldom used is flagged even when no installed name looks like it", () => {
  const from = (...codes: number[]): string => String.fromCodePoint(...codes);
  for (const name of ["Ping", "Anti-Spam 2.0 (bêta)", "L’Été à la Cour — Œuvre", "Weiß & Co", `Fête ${from(0x1f389)}`, "e\u0301cran"]) {
    assert.equal(unusualName({ name }), false, name);
  }
  for (const code of [0x111, 0x142, 0xf8, 0xd0, 0xfe, 0x131, 0x251, 0x1e05, 0x430, 0x3bf, 0x1c0, 0x2d51, 0x200b, 0x3042, 0x1f1e6, 0x10330]) {
    assert.equal(unusualName({ name: `Pi${from(code)}g` }), true, code.toString(16));
  }
});

test("a plugin name that the manifest validator accepts is still flagged when a blank, an invisible code point or a letter of another script makes it look like an installed name", async () => {
  const installed = [
    { id: "ping.ref", name: "Ping" },
    { id: "cloud.ref", name: "Cloud" },
    { id: "dark.ref", name: "Dark Mode" },
  ];
  const from = (...codes: number[]): string => String.fromCodePoint(...codes);
  const code = new TextEncoder().encode("rcord.version;");
  const cases: readonly (readonly [string, string, string])[] = [
    [`Pi${from(0x2065)}ng`, "ping.ref", "an unassigned invisible code point U+2065"],
    [`Pi${from(0xfff0)}ng`, "ping.ref", "an unassigned invisible code point U+FFF0"],
    [`Pi${from(0xe0080)}ng`, "ping.ref", "an unassigned invisible code point U+E0080"],
    [`Pi${from(0x2028)}ng`, "ping.ref", "a line separator"],
    [`Pi${from(0x2029)}ng`, "ping.ref", "a paragraph separator"],
    [`Dark${from(0x3164)}Mode`, "dark.ref", "a Hangul filler drawn as a blank"],
    [`Dark${from(0x2800)}Mode`, "dark.ref", "a blank Braille pattern"],
    [`${from(0xa4d1)}ing`, "ping.ref", "a Lisu letter"],
    [`${from(0x13e2)}ing`, "ping.ref", "a Cherokee letter"],
    [`Cl${from(0x2c9f)}ud`, "cloud.ref", "a Coptic letter"],
  ];
  for (const [name, twin, label] of cases) {
    const archive = await buildArchive({ id: "audit.twin", name, version: "1.0.0", author: "Essai", description: "Sonde", class: "plugin", permissions: [], main: "probe.js" }, [{ path: "probe.js", bytes: code }]);
    const verdict = await verifyArchive(archive, DEPS);
    assert.ok(verdict.ok, `${label} passes the manifest validator`);
    assert.equal(homonymOf(installed, "audit.twin", verdict.mod.manifest.name), twin, label);
  }
  assert.equal(homonymOf(installed, "audit.twin", "Pong"), null);
});

test("a plugin name drawn like an installed one through its punctuation, another alphabet, the writing direction or a long blank is flagged", async () => {
  const from = (...codes: number[]): string => String.fromCodePoint(...codes);
  const code = new TextEncoder().encode("rcord.version;");
  const cases: readonly (readonly [string, string, string])[] = [
    ["Anti-Spam", `Anti${from(0x2010)}Spam`, "a hyphen U+2010, drawn exactly like the ASCII one"],
    ["Anti-Spam", `Anti${from(0x2011)}Spam`, "a non breaking hyphen"],
    ["Anti-Spam", `Anti${from(0x2212)}Spam`, "a minus sign"],
    ["L'horloge", `L${from(0xa78c)}horloge`, "a saltillo, drawn exactly like the ASCII apostrophe"],
    ["L'horloge", `L${from(0x2019)}horloge`, "a curly apostrophe"],
    ["Alerte !", `Alerte ${from(0x1c3)}`, "a click letter, drawn exactly like an exclamation mark"],
    ["Radio : 1", `Radio ${from(0xa789)} 1`, "a colon letter, drawn exactly like a colon"],
    ["Web", `We${from(0x185)}`, "a tone letter for a b"],
    [from(0x41f, 0x43e, 0x433, 0x43e, 0x434, 0x430), from(0x3a0, 0x43e, 0x433, 0x43e, 0x434, 0x430), "a Greek pi in a Russian name"],
    [`${from(0x110)}akovo`, `${from(0xd0)}akovo`, "an eth for a barred d"],
    ["Filter", "FlLTER", "another case, with an l for the I"],
    ["Cloud", `C${from(0x5e1, 0x5d5)}ud`, "two Hebrew letters, drawn from right to left"],
    ["Cloud", `C${from(0x647, 0x200c, 0x627)}ud`, "two Arabic letters kept apart, drawn from right to left"],
    ["Solo", `${from(0x5e1)}Sol`, "a first letter that turns the whole name around"],
    ["Ping", `Ping${from(0x3164).repeat(40)}x`, "a long blank that pushes the end of the name out of sight"],
    ["Ping", `${from(0x2800).repeat(3)}Ping${from(0xa0, 0x2003, 0xa0, 0x2003)}x`, "wide blanks on both sides"],
  ];
  for (const [name, twin, label] of cases) {
    const archive = await buildArchive({ id: "audit.twin", name: twin, version: "1.0.0", author: "Essai", description: "Sonde", class: "plugin", permissions: [], main: "probe.js" }, [{ path: "probe.js", bytes: code }]);
    const verdict = await verifyArchive(archive, DEPS);
    assert.ok(verdict.ok, `${label} passes the manifest validator`);
    assert.equal(homonymOf([{ id: "ref", name }], "audit.twin", verdict.mod.manifest.name), "ref", label);
    assert.equal(homonymOf([{ id: "ref", name: verdict.mod.manifest.name }], "audit.twin", name), "ref", `${label}, the other way round`);
  }
});

test("every character of the Unicode table of lookalikes is flagged against what it imitates", () => {
  const missed = [...LOOKALIKES].filter(([form, letters]) => homonymOf([{ id: "ref", name: `Mod ${letters} x` }], "twin", `Mod ${form} x`) === null);
  assert.deepEqual(missed, []);
  assert.ok(LOOKALIKES.size > 3000, String(LOOKALIKES.size));
});

test("names that nobody would take for one another are not flagged", () => {
  const names = ["Ping", "Pong", "Pling", "Ping  2", "Ping 3", "Ping Pro", "C++", "C#", "Cloud", "Clock", "Dock", "Modem", "Model", "Radio 1", "Radio 2", "Anti-Spam", "Anti-Raid", "Alerte !", "Alerte ?", "Sons", "Son", "Horloge", "L'horloge", "Statut", "Statuts", "Solo", "Duo"];
  const flagged = names.flatMap((name, at) => names.slice(at + 1).filter((other) => homonymOf([{ id: "ref", name }], "twin", other) !== null).map((other) => `${name} / ${other}`));
  assert.deepEqual(flagged, []);
});

test("both permission windows and the plugins tab show the plugin identifier beside its name", () => {
  const consent = readFileSync(join(PLUGIN_COMPONENTS, "PluginConsentModal.svelte"), "utf8");
  assert.match(consent, /\{#if homonym !== null\}\s*<p class="ui-alert warning" role="note" data-testid="plugin-consent-homonym">/);
  assert.match(consent, /sous l'identifiant <code class="plugin-id">\{homonym\}<\/code>/);
  assert.match(consent, /<dt>Identifiant<\/dt>\s*<dd><code class="plugin-id" data-testid="plugin-consent-id">\{mod\.manifest\.id\}<\/code><\/dd>/);
  const panel = readFileSync(join(PLUGIN_COMPONENTS, "PluginsPanel.svelte"), "utf8");
  assert.match(panel, /const homonym = homonymOf\(plugins, mod\.manifest\.id, mod\.manifest\.name\);/);
  assert.match(panel, /homonym=\{pending\.homonym\}/);
  assert.match(panel, /homonym: homonymOf\(plugins, plugin\.id, check\.mod\.manifest\.name\)/);
  const dialog = readFileSync(join(PLUGIN_COMPONENTS, "PluginDialog.svelte"), "utf8");
  assert.match(dialog, /<p class="ui-dialog-subtitle"><code class="plugin-id" data-testid="plugin-dialog-id">\{plugin\.id\}<\/code> · version/);
});

test("plugin panels, plugin replies and the slash menu frame the plugin name, and the safe-mode banner shows the plugin identifier", () => {
  const slot = readFileSync(join(PLUGIN_COMPONENTS, "PluginSlot.svelte"), "utf8");
  assert.match(slot, /<span class="by">plugin <bdi class="plugin-text" data-testid="plugin-panel-owner">\{panel\.pluginName\}<\/bdi><\/span>/);
  assert.match(slot, /<span class="who">Visible uniquement par vous · plugin <bdi class="plugin-text" data-testid="plugin-reply-owner">\{reply\.pluginName\}<\/bdi> · \/\{reply\.command\}<\/span>/);
  const slash = readFileSync(join(UI, "src", "components", "SlashMenu.svelte"), "utf8");
  assert.match(slash, /<span class="origin">Plugin <bdi class="plugin-text" data-testid="slash-plugin-name">\{entry\.command\.pluginName\}<\/bdi><\/span>/);
  assert.equal((slash.match(/pluginName/g) ?? []).length, 1, "the slash menu shows the plugin name only inside its frame");
  const banner = readFileSync(join(UI, "src", "components", "mods", "SafeModeBanner.svelte"), "utf8");
  assert.match(banner, /\{#if mod\.kind === "plugin"\}\s*<code class="plugin-id" data-testid="safe-mode-banner-plugin-id">\{mod\.id\}<\/code>/);
});

test("the theme and sound pack consent window frames the mod name and author and labels its description, so none of them can pass for a line of rcord", () => {
  const source = readFileSync(join(UI, "src", "components", "mods", "ModConsentModal.svelte"), "utf8");
  assert.match(source, /<h2 class="ui-dialog-title" id="mod-consent-title">Installer « <bdi class="mod-text" data-testid="mod-consent-name">\{mod\.manifest\.name\}<\/bdi> » \?<\/h2>/);
  assert.match(source, /· par <bdi class="mod-text" data-testid="mod-consent-author">\{mod\.manifest\.author\}<\/bdi>\s*<\/p>/);
  assert.match(source, /<h3 id="mod-consent-about">Description fournie par le mod<\/h3>\s*<p class="description" data-testid="mod-consent-description"><bdi>\{mod\.manifest\.description\}<\/bdi><\/p>/);
  assert.equal((source.match(/(?<!\$)\{mod\.manifest\.(?:name|author|description)\}/g) ?? []).length, 3, "each text of the manifest is drawn once as text, inside its frame");
  const chip = source.slice(source.indexOf(".mod-text {"), source.indexOf("}", source.indexOf(".mod-text {")));
  assert.match(chip, /border: 1px solid var\(--rcord-border-subtle\);/);
});

test("mod notices and the shadowed sound badge frame the mod name, and a theme export error no longer writes the theme name into a sentence", () => {
  const settings = readFileSync(join(UI, "src", "components", "settings", "CustomCssSettings.svelte"), "utf8");
  const sentences = [...settings.matchAll(/(\w+=\{)?`[^`]*\$\{[^}]*(?:manifest\.name|theme\.name)\}[^`]*`/g)].filter((found) => found[1] === undefined).map((found) => found[0]);
  assert.deepEqual(sentences, [], "no notice or error writes a mod name into a sentence");
  assert.equal((settings.match(/modNotice = \{ lead: "[^"]*", name: mod\.manifest\.name, tail: /g) ?? []).length, 2);
  assert.match(settings, /\{modNotice\.lead\}<bdi class="mod-text" data-testid="mod-notice-name">\{modNotice\.name\}<\/bdi>\{modNotice\.tail\}/);
  assert.match(settings, /function packSaved\(notice: \{ lead: string; name: string; tail: string \}\): void \{\s*modNotice = notice;/);
  const creator = readFileSync(join(UI, "src", "components", "mods", "SoundPackCreator.svelte"), "utf8");
  assert.doesNotMatch(creator, /`[^`]*\$\{built\.ready\.name\}[^`]*`/);
  assert.equal((creator.match(/\{ lead: "« ", name: built\.ready\.name, tail: /g) ?? []).length, 3, "the pack creator hands over the name apart from the sentence");
  assert.match(creator, /\{notice\.lead\}<bdi class="mod-text" data-testid="pack-creator-notice-name">\{notice\.name\}<\/bdi>\{notice\.tail\}/);
  const packs = readFileSync(join(UI, "src", "components", "mods", "SoundPacksPanel.svelte"), "utf8");
  assert.match(packs, /Masqué par « <bdi class="mod-text" data-testid="sound-pack-shadowed-by">\{shadowed\.get\(sound\.id\)\}<\/bdi> »/);
});

test("a plugin command typed in an end-to-end encrypted conversation is refused before any plugin hears of it", async () => {
  const { app } = await import("../src/lib/store.ts");
  const native = await import("../src/lib/nativeRun.ts");
  app.update((state) => ({ ...state, dms: [{ id: "900", is_encrypted: true }, { id: "901", is_encrypted: false }] as never }));
  const secret = await native.runNative({ channelId: null, dmId: "900" }, "/ping-mod mot de passe 1234");
  assert.equal(secret.kind, "error");
  assert.match(secret.kind === "error" ? secret.message : "", /^\/ping-mod est une commande de plugin : elle est coupée dans une conversation chiffrée de bout en bout\. Rien n'a été envoyé\.$/);
  const plain = await native.runNative({ channelId: null, dmId: "901" }, "/ping-mod bonjour");
  assert.equal(plain.kind, "error");
  assert.doesNotMatch(plain.kind === "error" ? plain.message : "", /chiffrée/, "an ordinary conversation reaches the plugin runtime");
  assert.equal(native.routeCommand("/ping-mod", null), "native");
});

test("plugin commands use their own name space and never collide with native commands", () => {
  assert.deepEqual(bridge.commandOf("/ping-mod   hello there "), { name: "ping-mod", args: "hello there" });
  assert.deepEqual(bridge.commandOf("/MOD-DICE 2d6"), { name: "mod-dice", args: "2d6" });
  for (const text of ["/ping", "/help", "/mod", "/mod-", "/-mod", "ping-mod", "/shrug-mod-x!", "/ping_mod"]) {
    assert.equal(bridge.commandOf(text), null, text);
  }
});

test("the sandbox address follows the shell: same origin route on the web, dedicated scheme in the desktop app", () => {
  assert.equal(bridge.sandboxUrl({ protocol: "https:", hostname: "chat.example.org", origin: "https://chat.example.org" }), "https://chat.example.org/plugin-sandbox");
  assert.equal(bridge.sandboxUrl({ protocol: "http:", hostname: "tauri.localhost", origin: "http://tauri.localhost" }), "http://rcord-sandbox.localhost/");
  assert.equal(bridge.sandboxUrl({ protocol: "tauri:", hostname: "localhost", origin: "tauri://localhost" }), "rcord-sandbox://localhost/");
  const proto = readFileSync(join(ROOT, "crates", "rcord-proto", "src", "plugins.rs"), "utf8");
  assert.match(proto, new RegExp(`SANDBOX_ROUTE: &str = "${bridge.SANDBOX_ROUTE}"`));
  assert.match(proto, /"http:\/\/rcord-sandbox\.localhost",\s+"rcord-sandbox:\/\/localhost"/);
  const conf = readFileSync(join(ROOT, "apps", "desktop", "src-tauri", "tauri.conf.json"), "utf8");
  assert.match(conf, /frame-src https:\/\/www\.youtube-nocookie\.com http:\/\/rcord-sandbox\.localhost rcord-sandbox:\/\/localhost;/);
});

test("the plugin iframe gets scripts only and no device permission", () => {
  assert.equal(bridge.SANDBOX_ATTRIBUTE, "allow-scripts");
  for (const policy of bridge.FRAME_PERMISSIONS.split(";")) {
    assert.match(policy.trim(), /^[a-z-]+ 'none'$/);
  }
  const runtime = readFileSync(join(UI, "src", "lib", "plugins", "runtime.ts"), "utf8");
  assert.match(runtime, /frame\.setAttribute\("sandbox", SANDBOX_ATTRIBUTE\)/);
  assert.doesNotMatch(runtime, /allow-same-origin|srcdoc|contentDocument|\beval\(|new Function/);
  const boot = readFileSync(join(ROOT, "crates", "rcord-proto", "src", "plugin_sandbox.js"), "utf8");
  for (const name of ["RTCPeerConnection", "webkitRTCPeerConnection", "WebSocket", "EventSource", "fetch", "XMLHttpRequest", "BroadcastChannel", "Worker", "SharedWorker", "WebAssembly", "Notification", "sendBeacon"]) {
    assert.ok(boot.includes(`"${name}"`), name);
  }
});

test("every permission has a French description and a safety level, and the list matches the archive format", () => {
  assert.deepEqual(Object.keys(PERMISSION_INFO).sort(), [...KNOWN_PERMISSIONS].sort());
  for (const [permission, info] of Object.entries(PERMISSION_INFO)) {
    assert.ok(info.title.length > 3 && info.detail.length > 10, permission);
    assert.ok(info.level === "declarative" || info.level === "code", permission);
  }
  assert.equal(PERMISSION_INFO["storage:local"].level, "code");
  assert.equal(PERMISSION_INFO["ui:toolbar-button"].level, "declarative");
});

test("an update that asks for a new permission pauses the plugin until the user agrees", () => {
  const installed = freshGrant(["ui:toolbar-button", "commands:register"]);
  assert.equal(installed.status, "active");
  assert.deepEqual(installed.granted, ["ui:toolbar-button", "commands:register"]);
  const same = planUpdate(installed, ["commands:register"]);
  assert.equal(same.status, "active");
  assert.deepEqual(same.granted, ["commands:register"], "a dropped permission is no longer granted");
  assert.deepEqual(addedPermissions(installed.permissions, ["commands:register", "storage:local"]), ["storage:local"]);
  const grown = planUpdate(installed, ["ui:toolbar-button", "commands:register", "storage:local"]);
  assert.equal(grown.status, "paused");
  assert.deepEqual(grown.pending, ["storage:local"]);
  assert.ok(!grown.granted.includes("storage:local"));
  const accepted = acceptPending(grown, grown.pending);
  assert.equal(accepted.status, "active");
  assert.deepEqual(accepted.pending, []);
  assert.ok(accepted.granted.includes("storage:local"));
  const quarantined = planUpdate({ ...installed, status: "quarantined", reason: "bloqué" }, ["ui:toolbar-button", "events:ui"]);
  assert.equal(quarantined.status, "quarantined", "an update never lifts a quarantine on its own");
  assert.equal(acceptPending(quarantined, quarantined.pending).status, "quarantined");
});

test("a script and its manifest become a canonical plugin archive, other mixes are refused", async () => {
  const code = new TextEncoder().encode('rcord.commands.register("ping-mod", "Ping", (call) => call.reply("pong"));\n');
  const manifest = new TextEncoder().encode(JSON.stringify({ id: "ping-plugin", name: "Ping", version: "1.0.0", author: "Test", description: "Répond pong", class: "plugin", permissions: ["commands:register"] }));
  const bundle = await install.bundleFiles([{ name: "ping.js", bytes: code }, { name: "manifest.json", bytes: manifest }]);
  assert.ok(bundle.ok && bundle.source === "js");
  const verdict = await verifyArchive(bundle.archive, DEPS);
  assert.ok(verdict.ok, verdict.ok ? "" : verdict.code);
  assert.equal(verdict.mod.manifest.class, "plugin");
  assert.equal(verdict.mod.code, new TextDecoder().decode(code));
  assert.deepEqual(verdict.mod.manifest.permissions, ["commands:register"]);
  const theme = new TextEncoder().encode(JSON.stringify({ id: "t", name: "T", version: "1.0.0", author: "a", class: "theme" }));
  assert.equal((await install.bundleFiles([{ name: "a.js", bytes: code }, { name: "manifest.json", bytes: theme }])).ok, false);
  const sounds = new TextEncoder().encode(JSON.stringify({ id: "s", name: "S", version: "1.0.0", author: "a", class: "plugin", sounds: {} }));
  assert.equal((await install.bundleFiles([{ name: "a.js", bytes: code }, { name: "manifest.json", bytes: sounds }])).ok, false);
  const other = new TextEncoder().encode(JSON.stringify({ id: "p", name: "P", version: "1.0.0", author: "a", class: "plugin", main: "other.js" }));
  assert.equal((await install.bundleFiles([{ name: "a.js", bytes: code }, { name: "manifest.json", bytes: other }])).ok, false);
  assert.equal((await install.bundleFiles([{ name: "a.js", bytes: code }])).ok, false);
  assert.equal((await install.bundleFiles([{ name: "a.js", bytes: code }, { name: "manifest.json", bytes: manifest }, { name: "b.js", bytes: code }])).ok, false);
  const unknown = new TextEncoder().encode(JSON.stringify({ id: "probe-plugin", name: "Sonde", version: "1.0.0", author: "Test", description: "", class: "plugin", permissions: ["messages:read"] }));
  const built = await install.bundleFiles([{ name: "a.js", bytes: code }, { name: "manifest.json", bytes: unknown }]);
  assert.ok(built.ok);
  const refused = await verifyArchive(built.archive, DEPS);
  assert.equal(refused.ok ? "ok" : refused.code, "permission-unknown");
});

type Fake = { started: string[] };

function param(): EngineParam {
  return { value: 1, setValueAtTime: () => undefined, linearRampToValueAtTime: () => undefined, cancelScheduledValues: () => undefined } as unknown as EngineParam;
}

function fakeEngine(): Fake {
  const state: Fake = { started: [] };
  const audio = {
    state: "running",
    currentTime: 0,
    destination: {},
    resume: async () => undefined,
    createGain: () => ({ gain: param(), connect: () => undefined, disconnect: () => undefined }),
    createBiquadFilter: () => ({ type: "lowpass" as BiquadFilterType, frequency: param(), connect: () => undefined, disconnect: () => undefined }),
    createBufferSource: (): EngineSource => {
      const node: EngineSource = {
        buffer: null,
        onended: null,
        connect: () => undefined,
        disconnect: () => undefined,
        start: () => {
          state.started.push((node.buffer as EngineBuffer & { url: string }).url);
        },
        stop: () => undefined,
      };
      return node;
    },
    decodeAudioData: async (data: ArrayBuffer): Promise<EngineBuffer> => ({ duration: 0.4, url: new TextDecoder().decode(data) }) as EngineBuffer,
  };
  const env: EngineEnv = {
    createContext: () => audio as never,
    fetchBytes: async (url: string) => new TextEncoder().encode(url).buffer as ArrayBuffer,
    canPlayWebm: () => true,
    now: () => 9_000_000,
    setTimer: () => 0,
    clearTimer: () => undefined,
    listen: () => () => undefined,
  };
  configureSoundEngine(env);
  return state;
}

function override(name: string, packId: string): SoundOverride {
  return { packId, bytes: new TextEncoder().encode(`pack:${name}`).buffer as ArrayBuffer, shape: () => undefined };
}

async function settle(): Promise<void> {
  for (let round = 0; round < 8; round += 1) {
    await new Promise((resolve) => setImmediate(resolve));
  }
}

test("a plugin sound sits above sound packs and goes away with the plugin", async () => {
  const engine = fakeEngine();
  unlockAudio();
  setSoundOverrides(new Map([["chat.message", override("pack", "p1")], ["voice.mute", override("pack-mute", "p1")]]));
  setPluginSoundOverrides(new Map([["chat.message", override("plugin", "plugin:ping:ding.ogg")]]));
  preloadSounds(["chat.message", "voice.mute"]);
  await settle();
  assert.equal(playSound("chat.message", 0.5), true);
  assert.equal(playSound("voice.mute", 0.5), true);
  assert.deepEqual(engine.started, ["pack:plugin", "pack:pack-mute"]);
  setPluginSoundOverrides(new Map());
  setSoundOverrides(new Map());
  assert.equal(soundSource("chat.message"), "native");
});
