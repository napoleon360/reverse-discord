import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { registerHooks } from "node:module";
import { join } from "node:path";
import { test } from "node:test";
import { sanitizeUserCss } from "../src/lib/customTheme.ts";
import {
  CEILING,
  CEILING_DBTP,
  GAIN_MAX_DB,
  GAIN_MIN_DB,
  LOUDNESS_TARGET_DB,
  applyGain,
  dbOf,
  limitChannels,
  loudnessDb,
  normalizingGain,
  truePeak,
} from "../src/lib/mods/limiter.ts";
import {
  ARCHIVE_MAX_BYTES,
  MOD_ERROR_TEXT,
  buildArchive,
  modFileName,
  modSlug,
  pathIssue,
  soundExtension,
  soundVerdict,
  verifyArchive,
  writeArchive,
} from "../src/lib/mods/modFormat.ts";
import type { ModErrorCode } from "../src/lib/mods/modFormat.ts";
import {
  PACKS_BYTES_MAX,
  PACKS_MAX,
  SOUND_GROUPS,
  addToStack,
  moveInStack,
  normalizeInStack,
  packVersionBump,
  packsActive,
  readStack,
  removeFromStack,
  resolveWinners,
  shadowedSounds,
  soundIdFromFileName,
  toggleInStack,
} from "../src/lib/mods/packStack.ts";
import type { PackMeta, StackEntry } from "../src/lib/mods/packStack.ts";
import { SOUND_MANIFEST } from "../src/lib/audio/soundManifest.ts";
import type { SoundId } from "../src/lib/audio/soundManifest.ts";
import {
  activeVoices,
  configureSoundEngine,
  cooldownFor,
  playSound,
  preloadSounds,
  setSoundOverrides,
  soundFormat,
  soundSource,
  startLoop,
  stopLoop,
  unlockAudio,
} from "../src/lib/audio/soundEngine.ts";
import type { EngineBuffer, EngineEnv, EngineParam, EngineSource, SoundOverride } from "../src/lib/audio/soundEngine.ts";

registerHooks({
  resolve(specifier, context, nextResolve) {
    if (specifier.startsWith(".") && !/\.[a-z]+$/.test(specifier) && context.parentURL?.includes("/src/lib/")) {
      return nextResolve(`${specifier}.ts`, context);
    }
    return nextResolve(specifier, context);
  },
});

const UI = join(import.meta.dirname, "..");
const ROOT = join(UI, "..", "..", "..");
const FIXTURES = join(UI, "tests", "fixtures", "mods");
const IDS = Object.keys(SOUND_MANIFEST) as SoundId[];
const DEPS = { css: (css: string) => sanitizeUserCss(css).issues.map((issue) => issue.kind), soundIds: new Set<string>(IDS) };

type VectorCase = {
  name: string;
  archive: string;
  ok: boolean;
  code?: ModErrorCode;
  class?: string;
  sha256?: string;
  sounds?: { id: string; container: string; duration_ms: number }[];
  styles?: string[];
};

type Vectors = { version: number; cases: VectorCase[]; css: { source: string; kind: string | null }[] };

const VECTORS = JSON.parse(readFileSync(join(ROOT, "docs", "protocol", "rcordmod-vectors.json"), "utf8")) as Vectors;

function source(path: string): string {
  return readFileSync(join(UI, path), "utf8");
}

function fixture(name: string): Uint8Array {
  return new Uint8Array(readFileSync(join(FIXTURES, name)));
}

function archiveOf(name: string): Uint8Array {
  const found = VECTORS.cases.find((entry) => entry.name === name);
  assert.ok(found, name);
  return new Uint8Array(Buffer.from(found.archive, "base64"));
}

test("every shared .rcordmod vector gets the same verdict from the client validator", async () => {
  assert.ok(VECTORS.cases.length >= 40);
  for (const vector of VECTORS.cases) {
    const verdict = await verifyArchive(new Uint8Array(Buffer.from(vector.archive, "base64")), DEPS);
    if (vector.ok) {
      assert.ok(verdict.ok, `${vector.name}: ${verdict.ok ? "" : verdict.code}`);
      assert.equal(verdict.mod.manifest.class, vector.class, vector.name);
      assert.equal(verdict.mod.sha256, vector.sha256, vector.name);
      const sounds = verdict.mod.sounds
        .map((sound) => ({ id: sound.id, container: sound.container, duration_ms: Math.round(sound.duration * 1000) }))
        .sort((a, b) => (a.id < b.id ? -1 : 1));
      assert.deepEqual(sounds, [...(vector.sounds ?? [])].sort((a, b) => (a.id < b.id ? -1 : 1)), vector.name);
      assert.deepEqual(verdict.mod.styles.map((style) => style.path), vector.styles, vector.name);
    } else {
      assert.equal(verdict.ok, false, vector.name);
      assert.equal(verdict.ok ? null : verdict.code, vector.code, vector.name);
    }
  }
  for (const sheet of VECTORS.css) {
    assert.equal(sanitizeUserCss(sheet.source).issues[0]?.kind ?? null, sheet.kind, sheet.source);
  }
});

test("Zip Slip, symlinks, nested archives and zip bombs are refused with a French reason", async () => {
  const expected: Record<string, ModErrorCode> = {
    "zip-slip-parent": "path-invalid",
    "zip-slip-absolute": "path-invalid",
    "zip-slip-backslash": "path-invalid",
    "zip-slip-drive": "path-invalid",
    symlink: "symlink",
    "nested-by-name": "nested-archive",
    "nested-by-content": "nested-archive",
    "zip-bomb-ratio": "ratio",
    "too-many-entries": "entry-count",
    "fake-audio-html": "audio-format",
    "css-protected-target": "css-protected",
    "permission-unknown": "permission-unknown",
    "manifest-not-json": "manifest-invalid",
  };
  for (const [name, code] of Object.entries(expected)) {
    const verdict = await verifyArchive(archiveOf(name), DEPS);
    assert.equal(verdict.ok ? null : verdict.code, code, name);
    assert.match(MOD_ERROR_TEXT[code], /^[^\n]{12,}\.$/);
  }
  const huge = new Uint8Array(ARCHIVE_MAX_BYTES + 1);
  const verdict = await verifyArchive(huge, DEPS);
  assert.equal(verdict.ok ? null : verdict.code, "archive-size");
  for (const path of ["../x.css", "/x.css", "a\\b.css", "c:/x.css", ".git/config", "a//b.css", "a/b/c/d/e.css", "é.css"]) {
    assert.ok(pathIssue(path), path);
  }
  assert.equal(pathIssue("sounds/chat.message.ogg"), false);
});

test("every accepted container is sniffed from its real bytes and a disguised file is refused", () => {
  const cases: Array<[string, string, string]> = [
    ["ping.ogg", "chat.message", "ogg-opus"],
    ["ping.mp3", "chat.message", "mp3"],
    ["ping.m4a", "chat.message", "mp4"],
    ["ping.webm", "chat.message", "webm"],
    ["ping.wav", "chat.message", "wav"],
    ["ring.ogg", "call.incoming", "ogg-opus"],
  ];
  for (const [file, id, container] of cases) {
    const verdict = soundVerdict(fixture(file), [id], file);
    assert.ok(verdict.ok, file);
    assert.equal(verdict.probe.container, container, file);
  }
  const ring = soundVerdict(fixture("ring.ogg"), ["chat.message"], "ring.ogg");
  assert.equal(ring.ok ? null : ring.code, "audio-duration");
  const long = soundVerdict(fixture("long.ogg"), ["chat.message"], "long.ogg");
  assert.equal(long.ok ? null : long.code, "audio-duration");
  const html = soundVerdict(new TextEncoder().encode("<!doctype html><script>alert(1)</script>"), ["chat.message"], "x.ogg");
  assert.equal(html.ok ? null : html.code, "audio-format");
  const png = soundVerdict(fixture("preview.png"), ["chat.message"], "x.wav");
  assert.equal(png.ok ? null : png.code, "audio-format");
  assert.equal(soundExtension("ogg-opus"), "ogg");
  assert.equal(soundExtension("mp4"), "m4a");
});

test("a hostile WebM header, a __proto__ sound key, a deep manifest and deeply nested CSS get the server validator's refusal", async () => {
  const expected: Record<string, ModErrorCode> = {
    "webm-doctype-past-header": "audio-format",
    "webm-duration-past-info": "audio-format",
    "webm-track-type-past-track": "audio-format",
    "manifest-proto-sound": "sound-unknown",
    "manifest-deep-json": "manifest-invalid",
    "css-deep-nesting": "css-syntax",
  };
  for (const [name, code] of Object.entries(expected)) {
    const verdict = await verifyArchive(archiveOf(name), DEPS);
    assert.equal(verdict.ok ? null : verdict.code, code, name);
  }
  assert.equal(sanitizeUserCss("(".repeat(200_000)).issues[0]?.kind, "syntax");
  assert.equal(sanitizeUserCss("@media screen {".repeat(10_000)).issues[0]?.kind, "syntax");
});

test("an exported pack and an exported theme reimport byte for byte with the same verdict", async () => {
  const ogg = fixture("ping.ogg");
  const pack = await buildArchive(
    { id: "local.mon-pack.ab12cd", name: "Mon pack « doux »", version: "1.0.2", author: "Alice", description: "Sons calmes", class: "soundpack", sounds: { "chat.message": "sounds/chat.message.ogg", "call.incoming": "sounds/call.incoming.ogg" } },
    [
      { path: "sounds/chat.message.ogg", bytes: ogg },
      { path: "sounds/call.incoming.ogg", bytes: fixture("ring.ogg") },
    ],
  );
  const again = await buildArchive(
    { id: "local.mon-pack.ab12cd", name: "Mon pack « doux »", version: "1.0.2", author: "Alice", description: "Sons calmes", class: "soundpack", sounds: { "chat.message": "sounds/chat.message.ogg", "call.incoming": "sounds/call.incoming.ogg" } },
    [
      { path: "sounds/chat.message.ogg", bytes: ogg },
      { path: "sounds/call.incoming.ogg", bytes: fixture("ring.ogg") },
    ],
  );
  assert.deepEqual(pack, again, "the writer is deterministic");
  const verdict = await verifyArchive(pack, DEPS);
  assert.ok(verdict.ok);
  assert.deepEqual([...verdict.mod.sounds.find((sound) => sound.id === "chat.message")!.bytes], [...ogg]);
  assert.equal(verdict.mod.manifest.name, "Mon pack « doux »");
  const { themeArchive, themeFromMod, themeModId, replacedTheme } = await import("../src/lib/mods/themeMods.ts");
  const theme = { id: "0123456789abcdef", name: "Nuit d'été", enabled: true, css: ":root { --rcord-brand: #8b5cf6; }\n", updatedAt: 1 };
  const exported = await themeArchive(theme, "bob");
  const checked = await verifyArchive(exported, DEPS);
  assert.ok(checked.ok);
  assert.equal(checked.mod.manifest.class, "theme");
  assert.equal(checked.mod.manifest.id, themeModId(theme));
  const restored = themeFromMod(checked.mod, "fedcba9876543210", 2);
  assert.equal(restored.css.trim(), theme.css.trim());
  assert.equal(restored.origin?.author, "bob");
  assert.equal(replacedTheme([restored], checked.mod.manifest.id)?.id, "fedcba9876543210");
  assert.equal(replacedTheme([theme], checked.mod.manifest.id)?.id, theme.id, "reimporting the export of a local theme replaces that theme instead of doubling it");
  assert.equal(replacedTheme([theme], "local.autre.0123abcd"), null);
  const reexported = await themeArchive(restored, "carol");
  const reverdict = await verifyArchive(reexported, DEPS);
  assert.ok(reverdict.ok);
  assert.equal(reverdict.mod.manifest.id, checked.mod.manifest.id, "a reimported theme keeps its identity");
  assert.equal(reverdict.mod.manifest.author, "bob");
  assert.equal(modFileName("Nuit d'été"), "nuit-d-ete.rcordmod");
  assert.equal(modSlug("<>"), "mod-local");
  const hostile = await themeArchive({ ...theme, css: "[data-rcord-protected] { display: none }" }, "eve");
  const refused = await verifyArchive(hostile, DEPS);
  assert.equal(refused.ok ? null : refused.code, "css-protected");
});

test("a hand-built archive with a ZIP64 marker or a gap between entries is refused", async () => {
  const good = await writeArchive([{ path: "manifest.json", bytes: new TextEncoder().encode("{}"), compress: false }]);
  const gap = new Uint8Array(good.length + 4);
  gap.set(good, 4);
  const shifted = await verifyArchive(gap, DEPS);
  assert.equal(shifted.ok, false);
  const zip64 = good.slice();
  const eocd = zip64.length - 22;
  zip64[eocd + 10] = 0xff;
  zip64[eocd + 11] = 0xff;
  const verdict = await verifyArchive(zip64, DEPS);
  assert.equal(verdict.ok, false);
});

test("protected zones and the reserved z-index range are refused by the sanitizer, and red cases stay blocked", () => {
  const blocked = [
    "[data-rcord-protected] { display: none !important; }",
    "[data-rcord-\\70rotected] { opacity: 0 }",
    "rcord-safe-guard { visibility: hidden }",
    "body:has([data-rcord-protected]) { filter: blur(20px) }",
    "body::after { content: ''; position: fixed; inset: 0; z-index: 2147483647; }",
    ".x { z-index: 2e9 }",
    ".x { z-index: calc(1 + 1) }",
    ":root { --top: calc(100000 * 30000) }",
    ":root { --x: pow(10, 12) }",
    ":root { --rcord-protected-z: 1 }",
    ".x { z-index: var(--rcord-protected-z) }",
  ];
  for (const css of blocked) {
    const issues = sanitizeUserCss(css).issues;
    assert.equal(issues[0]?.kind, "protected", css);
    assert.match(issues[0]?.message ?? "", /zone protégée/);
  }
  for (const css of ["* { display: none !important; }", "dialog { opacity: 0 }", ".x { z-index: 1999999999 }", ".x { z-index: var(--z-modal) }"]) {
    assert.equal(sanitizeUserCss(css).issues.length, 0, css);
  }
  assert.match(source("src/lib/protectedScreen.ts"), /const ZONE_SELECTOR = "\[data-rcord-protected\]";/);
  const safe = source("src/lib/safeMode.ts");
  assert.match(safe, /function compromised\(before: ZoneLook, after: ZoneLook, reach: number\): boolean \{/, "a sheet that passes the sanitizer but hides or covers a zone is caught at runtime");
  assert.match(safe, /removeProperty\("pointer-events"\)/, "a click-through overlay is measured with the sheet's pointer-events removed");
  assert.match(safe, /reach < before\.hits/, "losing any of the five sampled points of a zone suspends the sheet");
  assert.match(safe, /after\.animated && !before\.animated/, "a delayed hide by animation suspends the sheet");
  assert.match(safe, /setInterval\(onTick, TICK_MS\)/, "zones are rescanned while shown, so a :hover or :focus-within hide is caught");
  assert.match(safe, /elementFromPoint/);
  const theme = source("src/theme.css");
  assert.match(theme, /--rcord-protected-z: 2000000000;/);
  assert.match(theme, /\.ui-overlay\[data-rcord-protected\] \{\n  z-index: calc\(var\(--rcord-protected-z\) \+ 100\);/);
  const zones: Array<[string, string]> = [
    ["src/components/LoginScreen.svelte", "login"],
    ["src/components/SudoPrompt.svelte", "sudo"],
    ["src/components/AuthAlternatives.svelte", "passkeys"],
    ["src/components/settings/AccountIdentitySettings.svelte", "passkeys"],
    ["src/components/settings/QrApprovalSettings.svelte", "qr-code"],
    ["src/components/SecretPanel.svelte", "secret"],
    ["src/components/mods/ModConsentModal.svelte", "mod-consent"],
    ["src/components/mods/SafeModeBanner.svelte", "safe-mode-banner"],
  ];
  for (const [file, zone] of zones) {
    assert.ok(source(file).includes(`data-rcord-protected="${zone}"`), file);
  }
  assert.match(source("src/components/DmConversation.svelte"), /data-rcord-protected=\{secret \? "secret" : undefined\}/);
});

test("every theme selector is fenced out of the protected zones, pseudo-elements included, without raising its specificity", async () => {
  const { HOST_FENCE, ZONE_FENCE, fenceSelector } = await import("../src/lib/safeMode.ts");
  assert.ok(ZONE_FENCE.startsWith(":where(:not([data-rcord-protected], [data-rcord-protected] *"));
  assert.equal(fenceSelector(".auth form"), `.auth form${ZONE_FENCE}`);
  assert.equal(fenceSelector(".auth::before"), `.auth${ZONE_FENCE}${HOST_FENCE}::before`);
  assert.equal(fenceSelector(".a, .b > c:hover"), `.a${ZONE_FENCE}, .b > c:hover${ZONE_FENCE}`);
  assert.equal(fenceSelector("a > ::after"), `a > *${ZONE_FENCE}${HOST_FENCE}::after`);
  assert.equal(fenceSelector("::selection"), `*${ZONE_FENCE}${HOST_FENCE}::selection`);
  assert.equal(fenceSelector("button:after"), `button${ZONE_FENCE}${HOST_FENCE}:after`);
  assert.equal(fenceSelector(":is(.a, .b)::part(x)"), `:is(.a, .b)${ZONE_FENCE}${HOST_FENCE}::part(x)`);
  assert.equal(fenceSelector('input[value="a,b::c"]'), `input[value="a,b::c"]${ZONE_FENCE}`);
  assert.equal(fenceSelector("a\\:b::after"), `a\\:b${ZONE_FENCE}${HOST_FENCE}::after`);
  assert.match(source("src/lib/safeMode.ts"), /fenceRules\(next\.cssRules\);\r?\n\s+sheet = next;/);
});

type FakeEntry = { value: string; priority: string };

class FakeStyle {
  entries = new Map<string, FakeEntry>();
  constructor(declarations: Record<string, string> = {}) {
    for (const [name, value] of Object.entries(declarations)) {
      const important = value.endsWith("!important");
      this.entries.set(name, { value: value.replace(/\s*!important$/, ""), priority: important ? "important" : "" });
    }
  }
  get cssText(): string {
    return Array.from(this.entries, ([name, entry]) => `${name}: ${entry.value}${entry.priority === "" ? "" : " !important"};`).join(" ");
  }
  set cssText(text: string) {
    if (text === "") {
      this.entries.clear();
    }
  }
  getPropertyValue(name: string): string {
    return this.entries.get(name)?.value ?? "";
  }
  getPropertyPriority(name: string): string {
    return this.entries.get(name)?.priority ?? "";
  }
  setProperty(name: string, value: string, priority = ""): void {
    this.entries.set(name, { value, priority });
  }
  removeProperty(name: string): void {
    this.entries.delete(name);
  }
}

type FakeParent = { cssRules: FakeRule[]; deleteRule: (index: number) => void };

class FakeRule {
  parentRule: FakeRule | null = null;
  parentStyleSheet: FakeParent | null = null;
  cssRules: FakeRule[] | undefined = undefined;
  style = new FakeStyle();
  deleteRule(index: number): void {
    this.cssRules?.splice(index, 1);
  }
  adopt(children: FakeRule[]): this {
    this.cssRules = children;
    for (const child of children) {
      child.parentRule = this;
    }
    return this;
  }
}

class CSSStyleRule extends FakeRule {
  selectorText: string;
  constructor(selector: string, declarations: Record<string, string> = {}) {
    super();
    this.selectorText = selector;
    this.style = new FakeStyle(declarations);
    this.cssRules = [];
  }
}

class CSSNestedDeclarations extends FakeRule {
  constructor(declarations: Record<string, string>) {
    super();
    this.style = new FakeStyle(declarations);
  }
}

class CSSScopeRule extends FakeRule {}
class CSSMediaRule extends FakeRule {}
class CSSPropertyRule extends FakeRule {
  name: string;
  constructor(name: string) {
    super();
    this.name = name;
  }
}
class CSSFontFaceRule extends FakeRule {
  constructor(family: string) {
    super();
    this.style = new FakeStyle({ "font-family": family, src: 'local("Arial")' });
  }
}
class CSSKeyframesRule extends FakeRule {
  name: string;
  constructor(name: string) {
    super();
    this.name = name;
  }
}

function fakeSheet(rules: FakeRule[]): FakeParent {
  const sheet: FakeParent = {
    cssRules: rules,
    deleteRule(index: number) {
      rules.splice(index, 1);
    },
  };
  for (const rule of rules) {
    rule.parentStyleSheet = sheet;
  }
  return sheet;
}

async function fenceFake(rules: FakeRule[]): Promise<FakeParent> {
  const { fenceRules } = await import("../src/lib/safeMode.ts");
  const sheet = fakeSheet(rules);
  fenceRules(sheet.cssRules as unknown as CSSRule[]);
  return sheet;
}

test("a theme rule never matches an ancestor of a protected zone, so nothing it sets is inherited inside", async () => {
  const { ZONE_ANCESTOR, ZONE_FENCE, fenceSelector, markZoneAncestors } = await import("../src/lib/safeMode.ts");
  assert.equal(ZONE_ANCESTOR, "data-rcord-protected-ancestor");
  assert.match(ZONE_FENCE, /:not\(\[data-rcord-protected\], \[data-rcord-protected\] \*, \[data-rcord-protected-ancestor\]\)/);
  type Node = { name: string; parentElement: Node | null; marks: Set<string>; setAttribute: (name: string) => void; removeAttribute: (name: string) => void };
  const node = (name: string, parentElement: Node | null): Node => {
    const marks = new Set<string>();
    return { name, parentElement, marks, setAttribute: (attr) => void marks.add(attr), removeAttribute: (attr) => void marks.delete(attr) };
  };
  const html = node("html", null);
  const body = node("body", html);
  const app = node("app", body);
  const login = node("login", app);
  const aside = node("aside", app);
  const marked = markZoneAncestors([login], new Set());
  assert.deepEqual([html, body, app].map((item) => item.marks.has(ZONE_ANCESTOR)), [true, true, true]);
  assert.equal(login.marks.size + aside.marks.size, 0);
  const secret = node("secret", aside);
  const both = markZoneAncestors([secret], marked);
  assert.deepEqual([html, body, app, aside].map((item) => item.marks.has(ZONE_ANCESTOR)), [true, true, true, true]);
  markZoneAncestors([], both);
  assert.deepEqual([html, body, app, aside].map((item) => item.marks.size), [0, 0, 0, 0]);
  assert.match(source("src/lib/safeMode.ts"), /new MutationObserver\(onZoneMutation\)/);
  assert.match(source("src/lib/safeMode.ts"), /attributeFilter: \[[^\]]*"data-rcord-protected"\]/);
  assert.equal(fenceSelector(":root"), `:root${ZONE_FENCE}`);
  assert.equal(fenceSelector("body"), `body${ZONE_FENCE}`);
  const sheet = await fenceFake([new CSSStyleRule(":root", { "--rcord-font-size-md": "0px !important" }), new CSSStyleRule("body", { "letter-spacing": "-1em" })]);
  assert.deepEqual(
    sheet.cssRules.map((rule) => (rule as CSSStyleRule).selectorText),
    [`:root${ZONE_FENCE}`, `body${ZONE_FENCE}`],
  );
  assert.equal(sheet.cssRules[0].style.getPropertyValue("--rcord-font-size-md"), "0px");
});

test("declarations written straight under @scope are emptied, those nested in a style rule keep their fenced parent", async () => {
  const { scopedDeclarations } = await import("../src/lib/safeMode.ts");
  const scoped = new CSSNestedDeclarations({ color: "transparent !important" });
  const scope = new CSSScopeRule().adopt([scoped]);
  const insideStyle = new CSSNestedDeclarations({ color: "red" });
  const host = new CSSStyleRule(".p").adopt([new CSSStyleRule("& .q"), insideStyle]);
  const deepScoped = new CSSNestedDeclarations({ color: "transparent" });
  const outer = new CSSStyleRule("body").adopt([new CSSMediaRule().adopt([new CSSScopeRule().adopt([deepScoped])])]);
  assert.equal(scopedDeclarations(scoped as unknown as CSSRule), true);
  assert.equal(scopedDeclarations(insideStyle as unknown as CSSRule), false);
  assert.equal(scopedDeclarations(deepScoped as unknown as CSSRule), true);
  await fenceFake([scope, host, outer]);
  assert.equal(scoped.style.cssText, "");
  assert.equal(deepScoped.style.cssText, "");
  assert.equal(insideStyle.style.getPropertyValue("color"), "red");
});

test("a theme @property is dropped, since a registration can swap the value of any variable read inside a zone", async () => {
  const kept = new CSSStyleRule(".a", { color: "red" });
  const media = new CSSMediaRule().adopt([new CSSPropertyRule("--rcord-text-muted")]);
  const sheet = await fenceFake([new CSSPropertyRule("--rcord-font-size-md"), kept, new CSSPropertyRule("--theme-angle"), media]);
  assert.deepEqual(
    sheet.cssRules.map((rule) => rule.constructor.name),
    ["CSSStyleRule", "CSSMediaRule"],
  );
  assert.equal(media.cssRules?.length, 0);
});

test("a theme @font-face may not redefine a family rcord itself uses, and every family named by rcord's styles is listed", async () => {
  const { APP_FONT_FAMILIES, familyOf } = await import("../src/lib/safeMode.ts");
  assert.equal(familyOf(' "Segoe  UI" '), "segoe ui");
  assert.equal(familyOf("'Inter'"), "inter");
  const own = new CSSFontFaceRule('"Ma police"');
  const media = new CSSMediaRule().adopt([new CSSFontFaceRule("'Segoe UI Variable Text'")]);
  const sheet = await fenceFake([new CSSFontFaceRule('"Inter"'), own, new CSSFontFaceRule("Consolas"), media]);
  assert.deepEqual(sheet.cssRules, [own, media]);
  assert.equal(media.cssRules?.length, 0);
  const named = new Set<string>();
  const files = readdirSync(join(UI, "src"), { recursive: true, encoding: "utf8" }).filter((file) => /\.(css|svelte|ts)$/.test(file));
  for (const file of files) {
    const text = readFileSync(join(UI, "src", file), "utf8");
    const lists: string[] = [];
    for (const match of text.matchAll(/(?:font-family|--[\w-]*font-(?:sans|mono)[\w-]*)\s*:\s*([^;{}]+)/g)) {
      lists.push(match[1]);
    }
    for (const match of text.matchAll(/\bfont\s*:\s*[^;{}]*?\d[\d.]*(?:px|rem|em|%)(?:\/[\d.]+\w*)?\s+([^;{}]+)/g)) {
      lists.push(match[1]);
    }
    for (const list of lists) {
      for (const part of list.replace(/var\(--[\w-]+,?/g, "").replace(/[()`$]/g, "").split(",")) {
        const family = familyOf(part);
        if (family !== "" && !["inherit", "initial", "unset", "revert"].includes(family) && /^[\w\s"'-]+$/.test(family)) {
          named.add(family);
        }
      }
    }
  }
  assert.ok(named.has("inter") && named.has("cascadia code") && named.has("iowan old style"), [...named].join(", "));
  assert.deepEqual([...named].filter((family) => !APP_FONT_FAMILIES.has(family)), []);
});

test("a theme @font-face that spells a family of rcord with a letter the browser folds to ASCII is dropped too", async () => {
  const { APP_FONT_FAMILIES, familyOf } = await import("../src/lib/safeMode.ts");
  const folded: string[] = [];
  for (let point = 0x80; point <= 0x10ffff; point += 1) {
    if (point >= 0xd800 && point <= 0xdfff) {
      continue;
    }
    const char = String.fromCodePoint(point);
    if (/^[a-z]$/iu.test(char)) {
      folded.push(char);
      assert.match(familyOf(char), /^[a-z]$/, `U+${point.toString(16)}`);
    }
  }
  const longS = String.fromCodePoint(0x17f);
  const kelvin = String.fromCodePoint(0x212a);
  assert.ok(folded.includes(longS) && folded.includes(kelvin), folded.join(""));
  assert.ok(APP_FONT_FAMILIES.has(familyOf(`"Ca${longS}cadia Code"`)));
  const own = new CSSFontFaceRule('"Ma police"');
  const sheet = await fenceFake([
    new CSSFontFaceRule(`"${longS}egoe UI Variable Text"`),
    new CSSFontFaceRule(`"Ca${longS}cadia Code"`),
    new CSSFontFaceRule(`"Boo${kelvin} Antiqua"`),
    own,
  ]);
  assert.deepEqual(sheet.cssRules, [own]);
});

test("theme keyframes are renamed, with the theme's own animation references, so they never replace rcord's", async () => {
  const { THEME_KEYFRAMES_PREFIX, themeAnimationName } = await import("../src/lib/safeMode.ts");
  assert.equal(themeAnimationName("spin"), JSON.stringify(`${THEME_KEYFRAMES_PREFIX}spin`));
  assert.equal(themeAnimationName(' "deux mots" '), JSON.stringify(`${THEME_KEYFRAMES_PREFIX}deux mots`));
  assert.equal(themeAnimationName("none"), "none");
  const frames = new CSSKeyframesRule("svelte-1x2y3z-rise");
  const user = new CSSStyleRule(".k", { "animation-name": "svelte-1x2y3z-rise, none !important" });
  const nested = new CSSNestedDeclarations({ "animation-name": "spin" });
  await fenceFake([frames, user, new CSSStyleRule(".n").adopt([new CSSStyleRule("& b"), nested])]);
  assert.equal(frames.name, `${THEME_KEYFRAMES_PREFIX}svelte-1x2y3z-rise`);
  assert.equal(user.style.getPropertyValue("animation-name"), `${JSON.stringify(`${THEME_KEYFRAMES_PREFIX}svelte-1x2y3z-rise`)}, none`);
  assert.equal(user.style.getPropertyPriority("animation-name"), "important");
  assert.equal(nested.style.getPropertyValue("animation-name"), JSON.stringify(`${THEME_KEYFRAMES_PREFIX}spin`));
});

test("the limiter keeps a full-scale square wave and its inter-sample peaks under -1 dBTP", () => {
  const rate = 48000;
  const square = new Float32Array(rate / 2);
  for (let index = 0; index < square.length; index += 1) {
    square[index] = Math.sin((2 * Math.PI * 997 * index) / rate) >= 0 ? 1 : -1;
  }
  const tone = new Float32Array(rate / 2);
  for (let index = 0; index < tone.length; index += 1) {
    tone[index] = 1.3 * Math.sin((2 * Math.PI * 12000 * index) / rate + Math.PI / 4);
  }
  const sampled = tone.reduce((most, sample) => Math.max(most, Math.abs(sample)), 0);
  assert.ok(sampled < 0.95, `${sampled}`);
  assert.ok(truePeak([tone]) > 1, "the reconstructed peak of a quarter-phase tone sits above every sample, and above full scale");
  for (const channel of [square, tone]) {
    const report = limitChannels([channel], rate);
    assert.ok(report.peakBefore >= 1, `${report.peakBefore}`);
    assert.ok(truePeak([channel]) <= CEILING + 1e-6, `${truePeak([channel])}`);
    assert.ok(report.peakAfter <= CEILING + 1e-6);
    assert.ok(report.reductionDb > 0);
    assert.ok(channel.every((sample) => Number.isFinite(sample)));
  }
  assert.ok(Math.abs(dbOf(CEILING) - CEILING_DBTP) < 1e-9);
  const quiet = new Float32Array(4800).map((_, index) => 0.1 * Math.sin((2 * Math.PI * 440 * index) / rate));
  const copy = quiet.slice();
  const report = limitChannels([quiet], rate);
  assert.equal(report.reductionDb, 0);
  assert.deepEqual(quiet, copy, "a quiet sound passes through untouched");
});

test("a pack sound goes through its gain then the limiter before it plays, and the limiter report is kept", async () => {
  const { packState, shaper } = await import("../src/lib/mods/soundPacks.ts");
  const { get } = await import("svelte/store");
  const rate = 48000;
  const channel = new Float32Array(rate / 4);
  for (let index = 0; index < channel.length; index += 1) {
    channel[index] = 0.9 * Math.sin((2 * Math.PI * 997 * index) / rate);
  }
  const buffer = { duration: channel.length / rate, sampleRate: rate, numberOfChannels: 1, getChannelData: () => channel };
  shaper("chat.message", "pack-loud", 12)(buffer);
  assert.ok(truePeak([channel]) <= CEILING + 1e-6, `${truePeak([channel])}`);
  const report = get(packState).reports["chat.message"];
  assert.equal(report.packId, "pack-loud");
  assert.equal(report.gainDb, 12);
  assert.ok(report.peakBefore > 3, `${report.peakBefore}`);
  assert.ok(report.reductionDb > 9, `${report.reductionDb}`);
});

test("loudness normalization brings a loud and a quiet sound toward -20 dBFS within its bounds", () => {
  const rate = 48000;
  const make = (amplitude: number): Float32Array =>
    new Float32Array(rate).map((_, index) => amplitude * Math.sin((2 * Math.PI * 440 * index) / rate));
  const loud = make(0.9);
  const quiet = make(0.02);
  const loudDb = loudnessDb([loud], rate);
  const quietDb = loudnessDb([quiet], rate);
  assert.ok(loudDb !== null && quietDb !== null);
  assert.ok(Math.abs(loudDb - (20 * Math.log10(0.9 / Math.SQRT2))) < 0.2, `${loudDb}`);
  const loudGain = normalizingGain(loudDb);
  const quietGain = normalizingGain(quietDb);
  assert.ok(Math.abs(loudDb + loudGain - LOUDNESS_TARGET_DB) < 0.06);
  assert.ok(quietGain <= GAIN_MAX_DB && quietGain > 0);
  applyGain([loud], loudGain);
  assert.ok(Math.abs((loudnessDb([loud], rate) ?? 0) - LOUDNESS_TARGET_DB) < 0.2);
  assert.equal(loudnessDb([new Float32Array(rate)], rate), null, "silence has no loudness");
  assert.equal(normalizingGain(null), 0);
  assert.equal(normalizingGain(40), GAIN_MIN_DB);
  assert.equal(normalizingGain(-90), GAIN_MAX_DB);
});

function pack(id: string, name: string, sounds: string[], bytes = 1000, modId = `mod.${id}`): PackMeta {
  return {
    id,
    modId,
    name,
    version: "1.0.0",
    author: "a",
    description: "",
    sha256: "0".repeat(64),
    source: "import",
    installedAt: 0,
    bytes,
    sounds: sounds.map((sound) => ({ id: sound, path: `sounds/${sound}.ogg`, container: "ogg-opus", duration: 0.3, size: 100, loudnessDb: -14, gainDb: -6 })),
  };
}

test("the first active pack defining a sound wins, in stack order, and safe mode wins over every pack", () => {
  const packs = [pack("a", "Alpha", ["chat.message", "voice.mute"]), pack("b", "Bêta", ["chat.message", "call.incoming"])];
  let stack: StackEntry[] = readStack([{ id: "b", enabled: true }, { id: "a", enabled: true, normalize: false }, { id: "ghost" }], packs);
  assert.deepEqual(stack.map((entry) => entry.id), ["b", "a"]);
  let winners = resolveWinners(stack, packs, false);
  assert.equal(winners.get("chat.message")?.packId, "b");
  assert.equal(winners.get("voice.mute")?.packId, "a");
  assert.equal(winners.get("voice.mute")?.gainDb, 0, "normalization off keeps the recorded level");
  assert.equal(winners.get("call.incoming")?.gainDb, -6);
  assert.deepEqual([...shadowedSounds(stack, packs, "a")], [["chat.message", "Bêta"]]);
  stack = moveInStack(stack, "a", -1);
  assert.equal(resolveWinners(stack, packs, false).get("chat.message")?.packId, "a");
  stack = toggleInStack(stack, "a", false);
  winners = resolveWinners(stack, packs, false);
  assert.equal(winners.get("chat.message")?.packId, "b");
  assert.equal(winners.has("voice.mute"), false, "a disabled pack falls back to the native sound");
  assert.equal(resolveWinners(stack, packs, true).size, 0);
  assert.equal(packsActive(stack, packs), true);
  assert.equal(packsActive(toggleInStack(stack, "b", false), packs), false);
  assert.equal(normalizeInStack(stack, "b", false).find((entry) => entry.id === "b")?.normalize, false);
  assert.deepEqual(removeFromStack(stack, "b").map((entry) => entry.id), ["a"]);
  assert.deepEqual(moveInStack(stack, "a", -1), stack);
});

test("a new pack goes on top, a reimport replaces in place and the count and size limits hold", () => {
  const packs = [pack("a", "Alpha", ["chat.message"])];
  const stack = readStack([{ id: "a", enabled: false }], packs);
  const added = addToStack(stack, packs, pack("b", "Bêta", ["chat.message"]));
  assert.ok(added.ok);
  assert.deepEqual(added.stack.map((entry) => [entry.id, entry.enabled]), [["b", true], ["a", false]]);
  const replaced = addToStack(stack, packs, pack("c", "Alpha 2", ["voice.mute"], 1000, "mod.a"));
  assert.ok(replaced.ok);
  assert.equal(replaced.replaced?.id, "a");
  assert.deepEqual(replaced.stack.map((entry) => [entry.id, entry.enabled]), [["c", false]]);
  const full = Array.from({ length: PACKS_MAX }, (_, index) => pack(`p${index}`, `P${index}`, ["chat.message"]));
  const refused = addToStack(readStack([], full), full, pack("z", "Z", ["chat.message"]));
  assert.equal(refused.ok, false);
  assert.match(refused.ok ? "" : refused.error, /16 packs de sons au plus/);
  const heavy = addToStack([], [], pack("h", "H", ["chat.message"], PACKS_BYTES_MAX + 1));
  assert.equal(heavy.ok, false);
  assert.equal(packVersionBump("1.2.3"), "1.2.4");
  assert.equal(packVersionBump("x"), "1.0.0");
  assert.equal(soundIdFromFileName("Chat.Message.OGG", IDS), "chat.message");
  assert.equal(soundIdFromFileName("ping.ogg", IDS), null);
  const grouped = new Map(SOUND_GROUPS.map((group) => [group.key, IDS.filter(group.match)]));
  assert.equal([...grouped.values()].reduce((sum, ids) => sum + ids.length, 0), IDS.length, "every catalog sound is in exactly one creator group");
  assert.ok(grouped.get("stream")?.includes("stream.start"));
  assert.ok(grouped.get("chat")?.includes("ui.error"));
  assert.ok(grouped.get("games")?.includes("chess.move"));
});

type Fake = {
  started: string[];
  shaped: string[];
  failPack: boolean;
  unlock: () => void;
  advance: (ms: number) => void;
};

function param(): EngineParam {
  return {
    value: 0,
    setValueAtTime: () => undefined,
    linearRampToValueAtTime: () => undefined,
    cancelScheduledValues: () => undefined,
    exponentialRampToValueAtTime: () => undefined,
  } as unknown as EngineParam;
}

function fakeEngine(): Fake {
  let clock = 5_000_000;
  const timers: Array<{ at: number; run: () => void; id: number }> = [];
  let nextTimer = 1;
  const state: Fake = { started: [], shaped: [], failPack: false, unlock: () => undefined, advance: () => undefined };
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
    decodeAudioData: async (data: ArrayBuffer): Promise<EngineBuffer> => {
      const url = new TextDecoder().decode(data);
      if (url.startsWith("pack:") && state.failPack) {
        throw new Error("decode");
      }
      return { duration: 0.4, url } as EngineBuffer;
    },
  };
  const env: EngineEnv = {
    createContext: () => audio as never,
    fetchBytes: async (url: string) => new TextEncoder().encode(url).buffer as ArrayBuffer,
    canPlayWebm: () => true,
    now: () => clock,
    setTimer: (run: () => void, delay: number) => {
      const id = nextTimer;
      nextTimer += 1;
      timers.push({ at: clock + delay, run, id });
      return id;
    },
    clearTimer: (timer: unknown) => {
      const index = timers.findIndex((entry) => entry.id === timer);
      if (index >= 0) {
        timers.splice(index, 1);
      }
    },
    listen: () => () => undefined,
  };
  state.advance = (ms: number) => {
    clock += ms;
    for (const timer of timers.filter((entry) => entry.at <= clock).sort((a, b) => a.at - b.at)) {
      timers.splice(timers.indexOf(timer), 1);
      timer.run();
    }
  };
  configureSoundEngine(env);
  return state;
}

function override(name: string, state: Fake, packId = "p1"): SoundOverride {
  return {
    packId,
    bytes: new TextEncoder().encode(`pack:${name}`).buffer as ArrayBuffer,
    shape: () => {
      state.shaped.push(name);
    },
  };
}

async function settle(): Promise<void> {
  for (let round = 0; round < 8; round += 1) {
    await new Promise((resolve) => setImmediate(resolve));
  }
}

test("an overridden sound plays the pack buffer through its shaper, and other ids stay native", async () => {
  const engine = fakeEngine();
  unlockAudio();
  setSoundOverrides(new Map([["chat.message", override("ding", engine)]]));
  preloadSounds(["chat.message", "voice.mute"]);
  await settle();
  assert.equal(playSound("chat.message", 0.5), true);
  assert.equal(playSound("voice.mute", 0.5), true);
  assert.equal(engine.started[0], "pack:ding");
  assert.match(engine.started[1], /voice\.mute\.webm/);
  assert.deepEqual(engine.shaped, ["ding"], "the limiter runs once per decoded pack buffer");
  assert.equal(soundSource("chat.message"), "pack");
  assert.equal(soundSource("voice.mute"), "native");
});

test("a pack buffer that fails to decode falls back to the native sound without switching the global format", async () => {
  const engine = fakeEngine();
  engine.failPack = true;
  unlockAudio();
  setSoundOverrides(new Map([["chat.mention", override("broken", engine)]]));
  preloadSounds(["chat.mention"]);
  await settle();
  assert.equal(playSound("chat.mention", 0.5), true);
  assert.match(engine.started[0], /chat\.mention\.webm/);
  assert.equal(soundFormat(), "webm");
  assert.equal(soundSource("chat.mention"), "native");
});

test("a pack decode that finishes after the stack changed is dropped instead of cached", async () => {
  const engine = fakeEngine();
  unlockAudio();
  setSoundOverrides(new Map([["chat.vip", override("vip", engine)]]));
  preloadSounds(["chat.vip"]);
  setSoundOverrides(new Map());
  await settle();
  assert.equal(soundSource("chat.vip"), "native");
  engine.advance(cooldownFor("chat.vip") + 1);
  playSound("chat.vip", 0.5);
  await settle();
  engine.advance(cooldownFor("chat.vip") + 1);
  assert.equal(playSound("chat.vip", 0.5), true);
  assert.ok(!engine.started.includes("pack:vip"), engine.started.join(","));
  assert.match(engine.started[engine.started.length - 1], /chat\.vip\.webm/);
});

test("the strict inflater matches the browser deflater on dynamic blocks and refuses trailing or truncated data", async () => {
  const { inflateStrict } = await import("../src/lib/mods/modFormat.ts");
  const text = new TextEncoder().encode(Array.from({ length: 4000 }, (_, index) => `ligne ${index} ${(index * 2654435761) % 10007}`).join("\n"));
  const packed = new Uint8Array(await new Response(new Blob([text]).stream().pipeThrough(new CompressionStream("deflate-raw"))).arrayBuffer());
  assert.equal((packed[0] >> 1) & 3, 2, "dynamic Huffman block");
  assert.deepEqual(inflateStrict(packed, text.length), text);
  const junk = new Uint8Array(packed.length + 1);
  junk.set(packed);
  assert.throws(() => inflateStrict(junk, text.length));
  assert.throws(() => inflateStrict(packed.subarray(0, packed.length - 3), text.length));
  assert.throws(() => inflateStrict(packed, text.length - 1));
  assert.throws(() => inflateStrict(packed, text.length + 1));
  const stored = new Uint8Array([0x01, 0x03, 0x00, 0xfc, 0xff, 0x61, 0x62, 0x63]);
  assert.deepEqual([...inflateStrict(stored, 3)], [0x61, 0x62, 0x63]);
});

test("safe mode cuts a playing pack sound and a ringing pack loop at once, then the loop rings natively", async () => {
  const engine = fakeEngine();
  unlockAudio();
  setSoundOverrides(new Map([["chat.reminder", override("rappel", engine)], ["call.incoming", override("sonnerie", engine)]]));
  preloadSounds(["chat.reminder", "call.incoming"]);
  await settle();
  assert.equal(playSound("chat.reminder", 0.5), true);
  startLoop("call.incoming", () => 0.5);
  await settle();
  assert.ok(engine.started.includes("pack:sonnerie"));
  const before = activeVoices();
  assert.ok(before >= 2);
  setSoundOverrides(new Map());
  assert.equal(activeVoices(), 0, "every pack voice is faded out as safe mode starts");
  engine.started.length = 0;
  engine.advance(cooldownFor("call.incoming") + 10_000);
  await settle();
  engine.advance(10_000);
  await settle();
  assert.ok(engine.started.some((url) => /call\.incoming\.webm/.test(url)), engine.started.join(","));
  assert.ok(!engine.started.includes("pack:sonnerie"));
  stopLoop("call.incoming");
});

test("safe mode is asked by ?safemode=1, reached by the shortcut, the guard button, Avancé and the modding screen, and stops sound packs", async () => {
  const stored = new Map<string, string>();
  const replaced: string[] = [];
  const listeners: string[] = [];
  Object.assign(globalThis, {
    window: {
      location: { href: "https://rcord.test/channels/1?safemode=1&x=2" },
      addEventListener: (name: string) => listeners.push(name),
    },
    localStorage: {
      getItem: (key: string) => stored.get(key) ?? null,
      setItem: (key: string, value: string) => stored.set(key, value),
      removeItem: (key: string) => stored.delete(key),
    },
    history: { state: null, replaceState: (_state: unknown, _title: string, url: string) => replaced.push(url) },
  });
  const boot = await import("../src/lib/cssBoot.ts");
  const look = await import("../src/lib/look.ts");
  for (const [key, value] of [["rcord.looks", "1"], ["rcord.token", "jeton"], ["rcord.baseUrl", "https://rcord.test"], ["rcord.activeAccount", "7"]]) {
    stored.set(key, value);
  }
  look.bootLook();
  stored.set(look.ownName(boot.COMPILED_CSS_KEY), "body { color: red }");
  stored.set(look.ownName("rcord.mods.soundPacks"), "1");
  assert.equal(boot.bootCustomCss(), null, "no custom CSS is applied while the question is open");
  assert.equal(stored.get(boot.SAFE_MODE_KEY), undefined, "a link received cuts nothing by itself");
  assert.deepEqual(replaced, ["https://rcord.test/channels/1?x=2"]);
  assert.match(source("src/lib/cssBoot.ts"), /askSafeMode\(\(\) => window\.location\.reload\(\), \(\) => \(asked = false\)\)/);
  stored.set(boot.SAFE_MODE_KEY, "1");
  assert.equal(boot.bootCustomCss(), null, "no custom CSS is applied in safe mode");
  assert.ok(listeners.includes("keydown"));
  assert.match(source("src/lib/cssBoot.ts"), /void import\("\.\/safeMode"\)\.then\(\(safe\) => safe\.showSafeBanner\(true\)\)/);
  const loader = source("src/lib/audio/soundLoader.ts");
  const packLink = await import("../src/lib/mods/packLink.ts");
  assert.equal(packLink.packsInstalled(), true);
  assert.equal(packLink.packsWanted(), false, "safe mode wins over the active packs flag");
  stored.delete(boot.SAFE_MODE_KEY);
  assert.equal(packLink.packsWanted(), true);
  stored.set(boot.SAFE_MODE_KEY, "1");
  const link = source("src/lib/mods/packLink.ts");
  assert.match(link, /window\.addEventListener\(SAFE_MODE_EVENT, \(\) => void reloadPacks\(\)\);/);
  assert.match(loader, /loading \?\?= Promise\.all\(\[\n    import\("\.\/soundEngine"\),\n    import\("\.\.\/mods\/packLink"\)\.then\(/, "the first sound after F5 waits for the pack overrides");
  assert.match(loader, /Promise\.race\(\[link\.linkPacks\(\), new Promise<void>\(\(resolve\) => setTimeout\(resolve, PACKS_WAIT_MS\)\)\]\)/, "a stuck IndexedDB never silences the native sounds for long");
  assert.match(loader, /const PACKS_WAIT_MS = 1500;/);
  assert.match(source("src/components/settings/SoundSettings.svelte"), /if \(!packsInstalled\(\)\) \{/, "the overridden sounds stay listed, marked paused, during safe mode");
  const safe = source("src/lib/safeMode.ts");
  assert.match(safe, /export function restartInSafeMode\(\): void \{\n  remember\(SAFE_MODE_KEY, "1"\);\n  window\.location\.assign\(safeModeUrl\(window\.location\.href\)\);/);
  assert.match(source("src/components/settings/AdvancedSettings.svelte"), /data-testid="advanced-safe-restart" onclick=\{restartInSafeMode\}/);
  assert.match(source("src/components/settings/CustomCssSettings.svelte"), /data-testid="safe-mode-restart" onclick=\{restartInSafeMode\}/);
  assert.match(safe, /import\("\.\/mods\/safeBanner"\)/);
  assert.match(safe, /detail: \{ on: true, source \} \}\)\);\n  showSafeBanner\(true\);/);
  assert.match(safe, /source: "settings" \} \}\)\);\n  showSafeBanner\(false\);/);
});

test("the sound packs tab links back to Voix & Vidéo › Sons, which links to the packs", () => {
  assert.match(source("src/components/mods/SoundPacksPanel.svelte"), /data-testid="sound-packs-native-settings" onclick=\{onsounds\}/);
  assert.match(source("src/components/settings/CustomCssSettings.svelte"), /onsounds=\{ongo === undefined \? undefined : \(\) => ongo\("voice", "sounds"\)\}/);
  assert.match(source("src/components/AccountSettings.svelte"), /<loaded\.default ongo=\{\(next: "voice", anchor: string\) => goTo\(next, anchor\)\} \/>/);
  assert.match(source("src/components/settings/SoundSettings.svelte"), /ongo\("custom-css", "sound-packs"\)/);
  assert.match(source("src/components/VoiceSettings.svelte"), /id="settings-anchor-sounds"/);
});

test("all new modding code loads lazily and never enters the startup chunk", () => {
  const eager = ["src/main.ts", "src/App.svelte", "src/lib/store.ts", "src/lib/cssBoot.ts", "src/lib/audio/soundLoader.ts"];
  for (const file of eager) {
    const text = source(file);
    assert.doesNotMatch(text, /^import [^;]*from "[^"]*mods\/(soundPacks|modFormat|limiter|packStack|themeMods|safeBanner|packLink)"/m, file);
  }
  assert.match(source("src/lib/mods/packLink.ts"), /import\("\.\/soundPacks"\)/);
  const settings = source("src/components/settings/CustomCssSettings.svelte");
  for (const lazy of ["../mods/SoundPacksPanel.svelte", "../mods/SoundPackCreator.svelte", "../mods/ModConsentModal.svelte"]) {
    assert.ok(settings.includes(`import("${lazy}")`), lazy);
  }
  assert.doesNotMatch(source("src/lib/mods/modFormat.ts"), /^import \{/m, "the validator stays pure");
  assert.doesNotMatch(source("src/lib/mods/limiter.ts"), /^import /m);
});

test("the server validator shares the vectors, and the CLI can check an archive", () => {
  const rust = readFileSync(join(ROOT, "crates", "rcord-mods", "src", "tests.rs"), "utf8");
  assert.match(rust, /include_str!\("\.\.\/\.\.\/\.\.\/docs\/protocol\/rcordmod-vectors\.json"\)/);
  const cli = readFileSync(join(ROOT, "crates", "rcord-cli", "src", "lib.rs"), "utf8");
  assert.match(cli, /Commands::VerifyMod \{ path \} => verify_mod\(&path, out\)\?,/);
});
