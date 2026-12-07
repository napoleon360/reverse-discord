import assert from "node:assert/strict";
import { test } from "node:test";
import {
  CSS_BUDGET_BYTES,
  DEFAULT_GUIDED,
  addTheme,
  compileThemes,
  cssBytes,
  guidedActive,
  guidedCss,
  moveTheme,
  normalizeGuided,
  removeTheme,
  replaceThemeCss,
  sanitizeUserCss,
  sniffWallpaper,
  themeFileName,
  themeName,
  toggleTheme,
  urlVerdict,
  wallpaperIssue,
} from "../src/lib/customTheme.ts";
import type { UserTheme } from "../src/lib/customTheme.ts";
import {
  edgeOption,
  indexOfValue,
  placeList,
  selectAction,
  stepOption,
  typeahead,
} from "../src/lib/selectModel.ts";
import {
  DEFAULT_STREAMER,
  normalizeStreamer,
  readStreamer,
  streamerEffects,
  streamerMask,
  streamerReason,
} from "../src/lib/streamerMode.ts";
import {
  DEFAULT_DISPLAY,
  developerIdentifier,
  effectiveFontPx,
  normalizeDisplay,
  patchDisplay,
  readDisplay,
  rootAttributes,
} from "../src/lib/displayPrefs.ts";
import {
  DEFAULT_KEYBINDS,
  SAFE_MODE_COMBO,
  bindingIssue,
  comboFromEvent,
  conflicts,
  formatCombo,
  matchesCombo,
  normalizeKeybinds,
  parseCombo,
  withBinding,
} from "../src/lib/keybinds.ts";
import type { KeyLike } from "../src/lib/keybinds.ts";
import { groupedEntries, guildGroups, sectionFor, visibleEntries } from "../src/lib/settingsTree.ts";
import { GAMES_MAX, addGame, normalizeActivity, removeGame } from "../src/lib/activityPrefs.ts";
import { SOUND_EVENTS, SOUND_PROFILES, soundRecipe } from "../src/lib/soundfx.ts";
import type { Recipe } from "../src/lib/soundfx.ts";
import { ICONS } from "../src/lib/icons.ts";

function blocked(source: string): string[] {
  return sanitizeUserCss(source).issues.map((issue) => issue.kind);
}

test("@import is refused however it is spelled, and no import ever reaches the output", () => {
  for (const source of [
    "@import url(https://evil.example/x.css);",
    "@IMPORT 'x.css';",
    "@\\69 mport 'x.css';",
    "@import url(data:text/css,a{});",
    "@media screen { @import 'x.css'; }",
  ]) {
    const out = sanitizeUserCss(`${source}\n.a { color: red; }`);
    assert.ok(out.issues.some((issue) => issue.kind === "import"), source);
    assert.ok(!/@import/i.test(out.css), source);
    assert.match(out.css, /color: red/);
  }
  const split = sanitizeUserCss("@im/**/port url(x.css);");
  assert.ok(!/@import/i.test(split.css));
  assert.deepEqual(split.issues.map((issue) => issue.kind), ["at-rule"]);
});

test("network and script urls are blocked in every spelling", () => {
  const cases: Array<[string, string]> = [
    [".a { background: url(https://x.example/a.png) }", "network-url"],
    [".a { background: url('http://x.example/a.png') }", "network-url"],
    [".a { background: url(//x.example/a.png) }", "network-url"],
    [".a { background: URL(ftp://x.example/a) }", "network-url"],
    [".a { background: url(ws://x.example) }", "network-url"],
    [".a { background: url(wss://x.example) }", "network-url"],
    [".a { background: \\75 rl(https://x.example) }", "network-url"],
    ['.a { background: url("ht\\\ntps://x.example") }', "network-url"],
    ['.a { background: url("ht\ttps://x.example") }', "network-url"],
    ['.a { background: image-set("https://x.example/a.png" 1x) }', "network-url"],
    [".a { background: -webkit-image-set(url(https://x.example/a.png) 1x) }", "network-url"],
    ['.a { cursor: url("javascript:alert(1)"), auto }', "script-scheme"],
    ['.a { content: "vbscript:msgbox" }', "script-scheme"],
    [".a { background: url(/api/v1/users/@me) }", "unsafe-url"],
    [".a { background: url(blob:https://x/1) }", "unsafe-url"],
    ['.a { --x: "https://evil.example"; }', "network-url"],
    [".a { background: image-set(var(--x) 1x) }", "unsafe-url"],
    [".a { background: url(ht\\\ntps://x) }", "syntax"],
  ];
  for (const [source, kind] of cases) {
    const out = sanitizeUserCss(source);
    assert.ok(out.issues.some((issue) => issue.kind === kind), `${source} → ${out.issues.map((i) => i.kind)}`);
    assert.ok(!/https?:|\/\/x|javascript:|vbscript:|blob:|ftp:|wss?:/i.test(out.css), source);
  }
  assert.equal(urlVerdict("data:image/png;base64,AAAA", "image"), null);
  assert.equal(urlVerdict("#gradient", "image"), null);
  assert.equal(urlVerdict("data:text/html,<script>", "image"), "unsafe-url");
  assert.equal(urlVerdict("data:font/woff2;base64,AA", "font"), null);
  assert.equal(urlVerdict("data:font/woff2;base64,AA", "image"), "unsafe-url");
});

test("expression, behavior, -moz-binding and external fonts are refused", () => {
  assert.deepEqual(blocked(".a { width: expression(alert(1)) }"), ["expression"]);
  assert.deepEqual(blocked(".a { behavior: url(x.htc) }"), ["behavior"]);
  assert.deepEqual(blocked(".a { -moz-binding: url(x.xml#b) }"), ["binding"]);
  assert.deepEqual(blocked("@font-face { font-family: X; src: url(https://f.example/x.woff2) }"), ["font-face"]);
  assert.deepEqual(blocked("@font-face { font-family: X; src: url(x.woff2) }"), ["font-face"]);
  const local = sanitizeUserCss("@font-face { font-family: Mine; src: local(\"Segoe UI\"), local(Arial) }");
  assert.deepEqual(local.issues, []);
  assert.match(local.css, /src: local\("Segoe UI"\), local\(Arial\);/);
});

test("selectors aimed at passwords, tokens or typed values are dropped with their rule", () => {
  for (const source of [
    'input[type="password"] { background: red }',
    "input[type=pass\\77 ord] { background: red }",
    '[TYPE^="pass" i] { color: red }',
    "input[value^=a] { color: red }",
    ":is(input)[data-token] { color: red }",
    "div:has(input[autocomplete=one-time-code]) { color: red }",
    '[data-testid="login-totp"] { color: red }',
    "#password { color: red }",
    ".secret-field { color: red }",
    "[name*=csrf] { color: red }",
    ".a::after { content: attr(value) }",
    'input[type$="word"] { color: red }',
    "input[type^=pa] { color: red }",
    "[name$=word] { color: red }",
    '[data-testid$="totp"] { color: red }',
    "input:not([type=text]):not([type=checkbox]) { color: red }",
    "input[type=hidden] { color: red }",
    "@scope (input[type=password]) { :scope { color: red } }",
  ]) {
    const out = sanitizeUserCss(source);
    assert.ok(out.issues.some((issue) => issue.kind === "sensitive-selector"), source);
    assert.ok(!/password|value|token|totp|csrf|secret/i.test(out.css), `${source} → ${out.css}`);
  }
});

test("valid themes are kept, nested and wrapped rules included, and the output is stable", () => {
  const source = `/* thème nuit */
:root { --rcord-bg-primary: #101018; --rcord-radius-md: 12px; }
.message:hover { background: rgba(255, 255, 255, .04) !important; }
@media (max-width: 767px) { .sidebar { display: none } }
@supports (backdrop-filter: blur(4px)) { .card { backdrop-filter: blur(4px) } }
@keyframes pulse { from { opacity: .4 } 50% { opacity: 1 } to { opacity: .4 } }
.panel { color: red; & .title { font-weight: 700 } }
.logo { background: url("data:image/svg+xml;utf8,<svg xmlns='http://www.w3.org/2000/svg'/>") center / contain }
.pill::before { content: "\\2605  étoile"; }`;
  const out = sanitizeUserCss(source);
  assert.deepEqual(out.issues, []);
  assert.equal(out.rules, 14);
  for (const fragment of [
    "--rcord-bg-primary: #101018;",
    "background: rgba(255, 255, 255, .04) !important;",
    "@media (max-width: 767px)",
    "@supports (backdrop-filter: blur(4px))",
    "@keyframes pulse",
    "& .title",
    'url("data:image/svg+xml;utf8,',
    "étoile",
  ]) {
    assert.ok(out.css.includes(fragment), fragment);
  }
  assert.ok(!out.css.includes("thème nuit"));
  const again = sanitizeUserCss(out.css);
  assert.deepEqual(again.issues, []);
  assert.equal(again.css, out.css);
  assert.equal(sanitizeUserCss("@charset \"utf-8\"; .a{color:red}").issues.length, 0);
  assert.deepEqual(sanitizeUserCss("html { scroll-behavior: smooth; overscroll-behavior: contain; }").issues, []);
  assert.deepEqual(sanitizeUserCss('input[type="checkbox"], [data-testid^="settings"], [type] { accent-color: red; }').issues, []);
  assert.deepEqual(blocked("@namespace svg url(http://www.w3.org/2000/svg);"), ["at-rule"]);
  assert.deepEqual(blocked(".a { width: calc(1px }"), ["syntax"]);
  assert.deepEqual(blocked(".a { color: red; ] }"), []);
});

test("the 256 KB cap is counted in UTF-8 bytes, per file and across all themes", () => {
  assert.equal(CSS_BUDGET_BYTES, 262144);
  assert.equal(cssBytes("é"), 2);
  const filler = (bytes: number) => `/*${"x".repeat(bytes - 4)}*/`;
  assert.equal(sanitizeUserCss(filler(CSS_BUDGET_BYTES)).issues.length, 0);
  const over = sanitizeUserCss(filler(CSS_BUDGET_BYTES + 1));
  assert.deepEqual(over.issues.map((issue) => issue.kind), ["budget"]);
  assert.equal(over.css, "");
  const accents = "é".repeat(CSS_BUDGET_BYTES / 2 + 1);
  assert.equal(accents.length < CSS_BUDGET_BYTES, true);
  assert.deepEqual(sanitizeUserCss(accents).issues.map((issue) => issue.kind), ["budget"]);
  const theme = (id: string, css: string): UserTheme => ({ id, name: id, enabled: true, css, updatedAt: 0 });
  const half = filler(CSS_BUDGET_BYTES / 2);
  const first = addTheme([], theme("a", half));
  assert.ok(first.ok);
  const second = first.ok ? addTheme(first.themes, theme("b", half)) : first;
  assert.ok(second.ok);
  const third = second.ok ? addTheme(second.themes, theme("c", ".a{}")) : second;
  assert.equal(third.ok, false);
  if (second.ok) {
    assert.equal(replaceThemeCss(second.themes, "a", `${half}.a{}`, 1).ok, false);
    const shrunk = replaceThemeCss(second.themes, "a", ".a{}", 5);
    assert.ok(shrunk.ok && shrunk.themes[0].updatedAt === 5);
  }
});

test("themes are toggled, reordered, renamed, removed and compiled in order", () => {
  const themes: UserTheme[] = [
    { id: "a", name: "A", enabled: true, css: ".a{color:red}", updatedAt: 0 },
    { id: "b", name: "B", enabled: false, css: ".b{color:blue}", updatedAt: 0 },
    { id: "c", name: "C", enabled: true, css: "@import 'x'; .c{color:green}", updatedAt: 0 },
  ];
  assert.deepEqual(moveTheme(themes, "c", -1).map((theme) => theme.id), ["a", "c", "b"]);
  assert.deepEqual(moveTheme(themes, "a", -1).map((theme) => theme.id), ["a", "b", "c"]);
  assert.equal(toggleTheme(themes, "b", true)[1].enabled, true);
  assert.deepEqual(removeTheme(themes, "b").map((theme) => theme.id), ["a", "c"]);
  const compiled = compileThemes(":root {\n  --rcord-density: 0.86;\n}", themes);
  assert.equal(compiled.issues, 1);
  assert.ok(compiled.css.indexOf("--rcord-density") < compiled.css.indexOf(".a {"));
  assert.ok(compiled.css.indexOf(".a {") < compiled.css.indexOf(".c {"));
  assert.ok(!compiled.css.includes(".b {"));
  assert.ok(!compiled.css.includes("@import"));
  assert.equal(themeName("  Nuit <b>violette</b>.css "), "Nuit bviolette/b");
  assert.equal(themeName(""), "Thème sans nom");
  assert.equal(themeFileName("Nuit Étoilée !"), "nuit-etoilee.css");
  assert.equal(themeFileName("***"), "theme.css");
});

test("guided customization only emits validated values", () => {
  assert.equal(guidedActive(DEFAULT_GUIDED), false);
  assert.equal(guidedCss(DEFAULT_GUIDED, null), "");
  const hostile = normalizeGuided({
    accent: "red;}body{display:none",
    backgroundMain: "#12AB34",
    backgroundSidebar: "url(https://x)",
    font: 'Arial"; } body { display: none',
    radius: 99,
    density: "huge",
    cardOpacity: 10,
    cardBlur: -4,
    wallpaper: "yes",
  });
  assert.deepEqual(hostile, {
    ...DEFAULT_GUIDED,
    backgroundMain: "#12ab34",
    radius: 20,
    cardOpacity: 40,
    cardBlur: 0,
  });
  const css = guidedCss(
    { ...hostile, font: "Segoe UI", density: "compact" },
    { "--rcord-brand": "rgb(1, 2, 3)", "--brand": "red", "--rcord-x": "red;}body{" },
  );
  assert.match(css, /--rcord-bg-primary: #12ab34;/);
  assert.match(css, /--rcord-radius-md: 20px;/);
  assert.match(css, /--rcord-radius-xl: 40px;/);
  assert.match(css, /--rcord-density: 0.86;/);
  assert.match(css, /--rcord-card-opacity: 0.4;/);
  assert.match(css, /--rcord-font-sans: "Segoe UI",/);
  assert.match(css, /--rcord-brand: rgb\(1, 2, 3\) !important;/);
  assert.ok(!css.includes("--brand:") && !css.includes("body{"));
  assert.deepEqual(sanitizeUserCss(css).issues, []);
});

test("wallpapers must be real PNG, JPEG or WebP images of 5 MB at most", () => {
  assert.equal(wallpaperIssue({ size: 1024, type: "image/png" }), null);
  assert.equal(wallpaperIssue({ size: 5 * 1024 * 1024, type: "image/webp" }), null);
  assert.ok(wallpaperIssue({ size: 5 * 1024 * 1024 + 1, type: "image/jpeg" }) !== null);
  assert.ok(wallpaperIssue({ size: 1024, type: "image/gif" }) !== null);
  assert.ok(wallpaperIssue({ size: 1024, type: "image/svg+xml" }) !== null);
  assert.ok(wallpaperIssue({ size: 0, type: "image/png" }) !== null);
  assert.equal(sniffWallpaper(new Uint8Array([0x89, 0x50, 0x4e, 0x47, 13, 10, 26, 10])), "image/png");
  assert.equal(sniffWallpaper(new Uint8Array([0xff, 0xd8, 0xff, 0xe0])), "image/jpeg");
  const webp = new TextEncoder().encode("RIFF\0\0\0\0WEBPVP8 ");
  assert.equal(sniffWallpaper(webp), "image/webp");
  assert.equal(sniffWallpaper(new TextEncoder().encode("<svg onload=alert(1)>")), null);
});

test("the rcord select moves over disabled options, types ahead and maps the keyboard", () => {
  const options = [
    { value: "online", label: "En ligne" },
    { value: "idle", label: "Inactif", disabled: true },
    { value: "dnd", label: "Ne pas déranger" },
    { value: "invisible", label: "Invisible" },
    { value: "away", label: "Écarté" },
  ];
  assert.equal(indexOfValue(options, "dnd"), 2);
  assert.equal(indexOfValue(options, "nope"), -1);
  assert.equal(stepOption(options, 0, 1), 2);
  assert.equal(stepOption(options, 2, -1), 0);
  assert.equal(stepOption(options, 4, 1), 4);
  assert.equal(stepOption(options, 0, -1), 0);
  assert.equal(stepOption(options, -1, 1), 0);
  assert.equal(stepOption(options, 0, 8), 4);
  assert.equal(edgeOption(options, "last"), 4);
  assert.equal(edgeOption([{ disabled: true }], "first"), -1);
  assert.equal(typeahead(options, "i", 0), 3);
  assert.equal(typeahead(options, "ec", 0), 4);
  assert.equal(typeahead(options, "ne pas", 0), 2);
  assert.equal(typeahead(options, "nn", 2), 2);
  assert.equal(typeahead(options, "zz", 0), -1);
  assert.equal(selectAction({ key: "ArrowDown" }, false), "open");
  assert.equal(selectAction({ key: "ArrowDown" }, true), "next");
  assert.equal(selectAction({ key: "ArrowUp", altKey: true }, true), "commit");
  assert.equal(selectAction({ key: "Enter" }, false), "open");
  assert.equal(selectAction({ key: "Enter" }, true), "commit");
  assert.equal(selectAction({ key: " " }, true), "commit");
  assert.equal(selectAction({ key: "Escape" }, true), "close");
  assert.equal(selectAction({ key: "Escape" }, false), null);
  assert.equal(selectAction({ key: "Tab" }, true), "commit-leave");
  assert.equal(selectAction({ key: "Home" }, true), "first");
  assert.equal(selectAction({ key: "PageDown" }, true), "page-down");
  assert.equal(selectAction({ key: "é" }, false), "type");
  assert.equal(selectAction({ key: "k", ctrlKey: true }, true), null);
  const below = placeList({ top: 100, bottom: 136, left: 20, width: 200 }, { width: 1280, height: 800 }, 320);
  assert.deepEqual(below, { top: 140, bottom: null, left: 20, width: 200, maxHeight: 320, above: false });
  const above = placeList({ top: 700, bottom: 736, left: 1200, width: 120 }, { width: 1280, height: 800 }, 320);
  assert.equal(above.above, true);
  assert.equal(above.left, 1280 - 160 - 8);
  assert.equal(above.top, null);
  assert.equal(above.bottom, 800 - 700 + 4);
  assert.ok(above.maxHeight <= 700 - 4 - 8);
});

test("streamer mode turns on manually, while sharing the screen or when OBS runs", () => {
  assert.deepEqual(readStreamer(null), DEFAULT_STREAMER);
  assert.deepEqual(readStreamer("{nope"), DEFAULT_STREAMER);
  assert.deepEqual(normalizeStreamer({ enabled: "yes", hideInvites: false }), { ...DEFAULT_STREAMER, hideInvites: false });
  const quiet = { screenSharing: false, obsRunning: false };
  assert.equal(streamerReason(DEFAULT_STREAMER, quiet), null);
  assert.equal(streamerReason(DEFAULT_STREAMER, { ...quiet, screenSharing: true }), "screen");
  assert.equal(streamerReason(DEFAULT_STREAMER, { ...quiet, obsRunning: true }), "obs");
  assert.equal(streamerReason({ ...DEFAULT_STREAMER, enabled: true }, { screenSharing: true, obsRunning: true }), "manual");
  assert.equal(streamerReason({ ...DEFAULT_STREAMER, autoScreenShare: false }, { ...quiet, screenSharing: true }), null);
  assert.equal(streamerReason({ ...DEFAULT_STREAMER, autoObs: false }, { ...quiet, obsRunning: true }), null);
  const off = streamerEffects(DEFAULT_STREAMER, quiet);
  assert.equal(off.active, false);
  assert.equal(off.muteSounds || off.muteNotifications || off.hideInvites, false);
  assert.equal(streamerMask(off), null);
  const live = streamerEffects({ ...DEFAULT_STREAMER, hidePersonal: false }, { ...quiet, screenSharing: true });
  assert.deepEqual(live, {
    active: true,
    reason: "screen",
    hideInvites: true,
    hidePersonal: false,
    muteNotifications: true,
    muteSounds: true,
  });
  assert.equal(streamerMask(live), "invites");
  assert.equal(streamerMask(streamerEffects({ ...DEFAULT_STREAMER, enabled: true }, quiet)), "invites personal");
});

test("developer mode adds the identifier to every context menu only when enabled", () => {
  const targets = [
    { kind: "member", userId: "11" },
    { kind: "channel", channelId: "22" },
    { kind: "guild", guildId: "33" },
    { kind: "message", messageId: "44" },
  ] as const;
  for (const target of targets) {
    assert.equal(developerIdentifier(false, target), null);
  }
  assert.deepEqual(
    targets.map((target) => developerIdentifier(true, target)),
    ["11", "22", "33", "44"],
  );
  assert.equal(DEFAULT_DISPLAY.developer, false);
  const on = patchDisplay(DEFAULT_DISPLAY, { developer: true });
  assert.equal(on.developer, true);
  assert.equal(rootAttributes(on)["data-rcord-developer"], "on");
  assert.equal(rootAttributes(DEFAULT_DISPLAY)["data-rcord-developer"], null);
  assert.equal(readDisplay(JSON.stringify(on)).developer, true);
});

test("display preferences are bounded and become root attributes", () => {
  const prefs = normalizeDisplay({
    accessibility: { contrast: "high", reducedMotion: true, fontPx: 30, saturation: -5, tts: "loud", ttsRate: 9 },
    chat: { density: "compact", timestamps: "hover", clock: "12h", spoilers: "always", codeWrap: true, reactions: false, jumboEmoji: false },
    locale: "de",
  });
  assert.deepEqual(prefs.accessibility, { contrast: "high", reducedMotion: true, fontPx: 20, saturation: 0, tts: "off", ttsRate: 2 });
  assert.equal(prefs.locale, "fr");
  assert.deepEqual(rootAttributes(prefs), {
    "data-rcord-contrast": "high",
    "data-rcord-motion": "reduced",
    "data-rcord-saturation": "0",
    "data-rcord-chat": "compact",
    "data-rcord-timestamps": "hover",
    "data-rcord-spoilers": "always",
    "data-rcord-code-wrap": "on",
    "data-rcord-reactions": "off",
    "data-rcord-jumbo": "off",
    "data-rcord-developer": null,
  });
  assert.equal(normalizeDisplay({ accessibility: { fontPx: 11.6 } }).accessibility.fontPx, 12);
  assert.equal(effectiveFontPx(DEFAULT_DISPLAY.accessibility, 125), 20);
  assert.equal(effectiveFontPx({ ...DEFAULT_DISPLAY.accessibility, fontPx: 14 }, 125), 14);
  assert.deepEqual(readDisplay("not json"), DEFAULT_DISPLAY);
});

function key(event: Partial<KeyLike> & { key: string }): KeyLike {
  return { code: "", ctrlKey: false, altKey: false, shiftKey: false, metaKey: false, ...event };
}

test("keybinds parse, match, refuse reserved combos and report conflicts", () => {
  assert.deepEqual(parseCombo("Ctrl+Shift+KeyM"), { ctrl: true, alt: false, shift: true, meta: false, key: "KeyM" });
  assert.equal(parseCombo("Hyper+K"), null);
  assert.equal(parseCombo(null), null);
  assert.equal(formatCombo({ ctrl: true, alt: true, shift: false, meta: false, key: "K" }), "Ctrl+Alt+K");
  assert.ok(matchesCombo(key({ key: "k", code: "KeyK", ctrlKey: true }), "Ctrl+K"));
  assert.ok(matchesCombo(key({ key: "k", code: "KeyK", metaKey: true }), "Ctrl+K"));
  assert.ok(!matchesCombo(key({ key: "K", code: "KeyK", ctrlKey: true, shiftKey: true }), "Ctrl+K"));
  assert.ok(matchesCombo(key({ key: ":", code: "Slash", ctrlKey: true, shiftKey: true }), "Ctrl+/"));
  assert.ok(matchesCombo(key({ key: "/", code: "NumpadDivide", ctrlKey: true }), "Ctrl+/"));
  assert.ok(matchesCombo(key({ key: "M", code: "KeyM", ctrlKey: true, shiftKey: true }), "Ctrl+Shift+M"));
  assert.ok(!matchesCombo(key({ key: "m", code: "KeyM" }), "Ctrl+Shift+M"));
  assert.equal(comboFromEvent(key({ key: "Control", code: "ControlLeft", ctrlKey: true }), "local"), null);
  assert.deepEqual(comboFromEvent(key({ key: "q", code: "KeyA", ctrlKey: true }), "global"), {
    ctrl: true,
    alt: false,
    shift: false,
    meta: false,
    key: "Q",
  });
  assert.equal(comboFromEvent(key({ key: "&", code: "Digit1", ctrlKey: true }), "global")?.key, "Digit1");
  assert.equal(comboFromEvent(key({ key: "F13", code: "F13" }), "global")?.key, "F13");
  assert.equal(comboFromEvent(key({ key: "q", code: "KeyA", ctrlKey: true }), "local")?.key, "Q");
  assert.equal(bindingIssue(parseCombo(SAFE_MODE_COMBO)!, "local"), "reserved");
  assert.equal(bindingIssue(parseCombo("Escape")!, "local"), "reserved");
  assert.equal(bindingIssue(parseCombo("K")!, "local"), "needs-modifier");
  assert.equal(bindingIssue(parseCombo("Shift+KeyM")!, "global"), "needs-modifier");
  assert.equal(bindingIssue(parseCombo("F13")!, "global"), null);
  assert.equal(bindingIssue(parseCombo("Alt+F4")!, "local"), null);
  assert.deepEqual(conflicts(DEFAULT_KEYBINDS), []);
  const clash = withBinding(DEFAULT_KEYBINDS, "local", "inbox", "Ctrl+K");
  assert.deepEqual(conflicts(clash), [["local:palette", "local:inbox"]]);
  const stored = normalizeKeybinds({ local: { palette: "Ctrl+Shift+F12", search: null, help: 7 }, global: { "toggle-deafen": "Ctrl+Alt+KeyD" } });
  assert.equal(stored.local.palette, DEFAULT_KEYBINDS.local.palette);
  assert.equal(stored.local.search, null);
  assert.equal(stored.local.help, DEFAULT_KEYBINDS.local.help);
  assert.equal(stored.global["toggle-deafen"], "Ctrl+Alt+KeyD");
  assert.equal(stored.global["toggle-mute"], "Ctrl+Shift+M");
});

test("the settings tree has every requested section, grouped like Discord", () => {
  const web = groupedEntries({ desktop: false, customServer: false });
  assert.deepEqual(web.map((group) => group.id), ["user", "app", "activity", "developers"]);
  assert.deepEqual(web[0].entries.map((entry) => entry.id), ["account", "profiles", "privacy", "devices", "encryption", "connections", "data"]);
  assert.deepEqual(web[1].entries.map((entry) => entry.id), [
    "appearance",
    "custom-css",
    "accessibility",
    "voice",
    "chat",
    "notifications",
    "keybinds",
    "language",
    "streamer",
    "advanced",
  ]);
  assert.deepEqual(web[2].entries.map((entry) => entry.id), ["activity-privacy", "games", "game-overlay", "clips"]);
  assert.deepEqual(web[3].entries.map((entry) => entry.id), ["developer"]);
  const desktop = visibleEntries({ desktop: true, customServer: true }).map((entry) => entry.id);
  assert.ok(desktop.includes("desktop") && desktop.includes("server"));
  for (const entry of visibleEntries({ desktop: true, customServer: true })) {
    assert.ok(entry.label.fr !== "" && entry.label.en !== "", entry.id);
  }
  assert.equal(sectionFor("security", { desktop: false, customServer: false }), "account");
  assert.equal(sectionFor("shortcuts", { desktop: false, customServer: false }), "keybinds");
  assert.equal(sectionFor("desktop", { desktop: false, customServer: false }), "account");
  const guild = guildGroups("Pi", { manage: true, ban: true, audit: true, moderate: true, webhooks: true, follows: true });
  assert.deepEqual(guild.map((group) => group.title), ["Pi", "Modération", "Membres & Accès", "Intégrations", "Outils", "Vous"]);
  assert.deepEqual(guild.map((group) => group.entries.map((entry) => entry.id)), [
    ["overview", "roles", "emojis", "stickers", "soundboard"],
    ["safety", "audit", "bans", "reports"],
    ["members", "invites", "rules", "onboarding"],
    ["integrations", "automations", "activities"],
    ["export"],
    ["profile"],
  ]);
  const member = guildGroups("Pi", { manage: false, ban: false, audit: false, moderate: false, webhooks: false, follows: false });
  assert.ok(!member.some((group) => group.title === "Modération"));
  assert.ok(!member.some((group) => group.title === "Intégrations"));
  assert.deepEqual(member.flatMap((group) => group.entries.map((entry) => entry.id)), ["overview", "members", "invites", "export", "profile"]);
  const hooks = guildGroups("Pi", { manage: false, ban: false, audit: false, moderate: false, webhooks: true, follows: true });
  assert.deepEqual(hooks.find((group) => group.title === "Intégrations")?.entries.map((entry) => entry.id), ["integrations"]);
  const moderator = guildGroups("Pi", { manage: false, ban: true, audit: true, moderate: true, webhooks: false, follows: false });
  assert.ok(!moderator.flatMap((group) => group.entries).some((entry) => entry.id === "automations" || entry.id === "activities"));
});

test("registered games are deduplicated and bounded", () => {
  const base = normalizeActivity(null);
  const first = addGame(base, "  Valorant ", "VALORANT-Win64-Shipping.exe", "a1", 1);
  assert.ok(first.ok);
  if (!first.ok) {
    return;
  }
  assert.deepEqual(first.prefs.games[0], { id: "a1", name: "Valorant", executable: "valorant-win64-shipping.exe", addedAt: 1 });
  assert.equal(addGame(first.prefs, "Autre nom", "valorant-win64-shipping.exe", "a2", 2).ok, false);
  assert.equal(addGame(first.prefs, "VALORANT", null, "a3", 2).ok, false);
  assert.equal(addGame(first.prefs, "   ", null, "a4", 2).ok, false);
  const unsafe = addGame(first.prefs, "Jeu", "../evil.bat", "a5", 2);
  assert.ok(unsafe.ok && unsafe.prefs.games[1].executable === null);
  assert.deepEqual(removeGame(first.prefs, "a1").games, []);
  const many = normalizeActivity({ games: Array.from({ length: 80 }, (_, index) => ({ id: `g${index}`, name: `Jeu ${index}` })) });
  assert.equal(many.games.length, GAMES_MAX);
  assert.equal(normalizeActivity({ clips: { duration: 999, quality: "8k" } }).clips.duration, 30);
});

const WAVE_RMS: Readonly<Record<string, number>> = { sine: Math.SQRT1_2, triangle: 1 / Math.sqrt(3) };

function level(recipe: Recipe): number {
  const main = recipe.voices.filter((voice) => voice.wave === recipe.voices[0].wave);
  const first = main[0];
  const partials = recipe.voices.filter((voice) => voice !== first && voice.start === first.start && voice.frequency === first.frequency * 2);
  const energy = (first.peak * WAVE_RMS[first.wave]) ** 2 + partials.reduce((sum, voice) => sum + (voice.peak * Math.SQRT1_2) ** 2, 0);
  return Math.sqrt(energy);
}

function worstOverlap(recipe: Recipe): number {
  let worst = 0;
  for (let step = 0; step <= 400; step += 1) {
    const at = (recipe.length * step) / 400;
    const sum = recipe.voices.filter((voice) => voice.start <= at && at <= voice.end).reduce((total, voice) => total + voice.peak, 0);
    worst = Math.max(worst, sum);
  }
  return worst;
}

test("the nineteen sound effects are balanced across profiles and never saturate", () => {
  assert.equal(SOUND_EVENTS.length, 19);
  for (const event of SOUND_EVENTS) {
    const levels = SOUND_PROFILES.map((profile) => level(soundRecipe(profile, event)));
    const spread = Math.max(...levels) / Math.min(...levels);
    assert.ok(spread < 1.05, `${event}: ${levels.map((value) => value.toFixed(4)).join(" / ")}`);
    for (const profile of SOUND_PROFILES) {
      const recipe = soundRecipe(profile, event);
      assert.ok(worstOverlap(recipe) <= 0.2, `${profile} ${event} ${worstOverlap(recipe)}`);
      assert.ok(recipe.voices.every((voice) => voice.peak <= 0.08), `${profile} ${event}`);
    }
  }
  const crystal = SOUND_EVENTS.map((event) => worstOverlap(soundRecipe("crystal", event)));
  assert.ok(Math.max(...crystal) * 4 < 1, "four overlapping effects stay below full scale");
});

function pathPoints(d: string): Array<[number, number]> {
  const tokens = d.match(/[a-zA-Z]|-?(?:\d+\.?\d*|\.\d+)(?:e[-+]?\d+)?/g) ?? [];
  const points: Array<[number, number]> = [];
  let x = 0;
  let y = 0;
  let startX = 0;
  let startY = 0;
  let command = "";
  let index = 0;
  const number = () => Number(tokens[index++]);
  while (index < tokens.length) {
    if (/[a-zA-Z]/.test(tokens[index])) {
      command = tokens[index++];
      if (command === "z" || command === "Z") {
        x = startX;
        y = startY;
        continue;
      }
    }
    const relative = command === command.toLowerCase();
    const ox = relative ? x : 0;
    const oy = relative ? y : 0;
    switch (command.toLowerCase()) {
      case "m":
      case "l":
      case "t": {
        x = ox + number();
        y = oy + number();
        if (command.toLowerCase() === "m") {
          startX = x;
          startY = y;
          command = relative ? "l" : "L";
        }
        break;
      }
      case "h":
        x = ox + number();
        break;
      case "v":
        y = oy + number();
        break;
      case "c":
        points.push([ox + number(), oy + number()], [ox + number(), oy + number()]);
        x = ox + number();
        y = oy + number();
        break;
      case "s":
      case "q":
        points.push([ox + number(), oy + number()]);
        x = ox + number();
        y = oy + number();
        break;
      case "a": {
        const rx = Math.abs(number());
        const ry = Math.abs(number());
        number();
        const large = number();
        const sweep = number();
        const ex = ox + number();
        const ey = oy + number();
        const dx = (x - ex) / 2;
        const dy = (y - ey) / 2;
        const scale = Math.max(1, Math.sqrt((dx * dx) / (rx * rx) + (dy * dy) / (ry * ry)));
        const ax = rx * scale;
        const ay = ry * scale;
        const sign = large === sweep ? -1 : 1;
        const numerator = Math.max(0, ax * ax * ay * ay - ax * ax * dy * dy - ay * ay * dx * dx);
        const denominator = ax * ax * dy * dy + ay * ay * dx * dx;
        const factor = denominator === 0 ? 0 : sign * Math.sqrt(numerator / denominator);
        const cx = factor * ((ax * dy) / ay) + (x + ex) / 2;
        const cy = factor * (-(ay * dx) / ax) + (y + ey) / 2;
        const from = Math.atan2((y - cy) / ay, (x - cx) / ax);
        let delta = Math.atan2((ey - cy) / ay, (ex - cx) / ax) - from;
        if (sweep === 1 && delta < 0) {
          delta += 2 * Math.PI;
        } else if (sweep === 0 && delta > 0) {
          delta -= 2 * Math.PI;
        }
        for (let step = 0; step <= 16; step += 1) {
          const angle = from + (delta * step) / 16;
          points.push([cx + ax * Math.cos(angle), cy + ay * Math.sin(angle)]);
        }
        x = ex;
        y = ey;
        break;
      }
      default:
        throw new Error(`commande ${command}`);
    }
    points.push([x, y]);
  }
  return points;
}

test("every icon shares the 24-unit grid and stays inside the stroke-safe area", () => {
  const names = Object.keys(ICONS);
  assert.ok(names.length >= 89);
  for (const name of names) {
    const outlines = ICONS[name as keyof typeof ICONS];
    assert.ok(outlines.length > 0, name);
    for (const outline of outlines) {
      for (const [px, py] of pathPoints(outline)) {
        assert.ok(px >= 0.99 && px <= 23.01 && py >= 0.99 && py <= 23.01, `${name}: ${px.toFixed(2)}, ${py.toFixed(2)} in ${outline}`);
      }
    }
  }
});
