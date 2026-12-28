import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { test } from "node:test";
import type { Look } from "../src/lib/composeGuard.ts";
import { COMPOSE_SELECTOR, SCREEN_SELECTOR } from "../src/lib/protectedScreen.ts";
import type { User } from "../src/lib/api.ts";
import { installPage } from "./support/dom.ts";
import { selectorTest } from "./support/markup.ts";
import type { Matchable } from "./support/markup.ts";
import { hookModules } from "./support/modules.ts";

hookModules();
installPage();
const { contrastOf, doubtful, guilty, onScreen } = await import("../src/lib/composeGuard.ts");
const { COMPOSE_HOST, HOST_FENCE, ZONE_FENCE, drawsFar, fenceRules, fenceSelector, markZoneAncestors, onlyVariables } = await import("../src/lib/safeMode.ts");
const { handleOf } = await import("../src/lib/format.ts");

const UI = fileURLToPath(new URL("..", import.meta.url));
const source = (path: string): string => readFileSync(`${UI}/${path}`, "utf8");

class Style {
  private readonly entries: Map<string, string>;
  constructor(entries: Iterable<[string, string]>) {
    this.entries = new Map(entries);
  }
  get length(): number {
    return this.entries.size;
  }
  item(index: number): string {
    return [...this.entries.keys()][index] ?? "";
  }
  get cssText(): string {
    return Array.from(this.entries, ([name, value]) => `${name}: ${value};`).join(" ");
  }
  set cssText(text: string) {
    this.entries.clear();
    for (const [name, value] of declarations(text)) {
      this.entries.set(name, value);
    }
  }
  getPropertyValue(name: string): string {
    return (this.entries.get(name) ?? "").replace(/\s*!important$/, "");
  }
  getPropertyPriority(name: string): string {
    return (this.entries.get(name) ?? "").endsWith("!important") ? "important" : "";
  }
  setProperty(name: string, value: string, priority = ""): void {
    this.entries.set(name, priority === "" ? value : `${value} !important`);
  }
  removeProperty(name: string): void {
    this.entries.delete(name);
  }
}

function declarations(text: string): [string, string][] {
  return text
    .split(";")
    .map((part) => part.trim())
    .filter((part) => part !== "")
    .map((part) => [part.slice(0, part.indexOf(":")).trim(), part.slice(part.indexOf(":") + 1).trim()]);
}

type Owner = { cssRules: CSSStyleRule[]; insertRule: (text: string, index: number) => number; deleteRule: (index: number) => void };

function owned(owner: Owner, nested: boolean): Owner {
  owner.insertRule = (text, index) => {
    const cut = text.indexOf("{");
    const rule = new CSSStyleRule(text.slice(0, cut).trim(), text.slice(cut + 1, text.lastIndexOf("}")));
    if (nested) {
      rule.parentRule = owner as unknown as CSSStyleRule;
    } else {
      rule.parentStyleSheet = owner;
    }
    owner.cssRules.splice(index, 0, rule);
    return index;
  };
  owner.deleteRule = (index) => void owner.cssRules.splice(index, 1);
  return owner;
}

class CSSStyleRule {
  selectorText: string;
  readonly style: Style;
  parentRule: CSSStyleRule | null = null;
  parentStyleSheet: Owner | null = null;
  cssRules: CSSStyleRule[] = [];
  insertRule!: Owner["insertRule"];
  deleteRule!: Owner["deleteRule"];
  constructor(selector: string, text: string) {
    this.selectorText = selector;
    this.style = new Style(declarations(text));
    owned(this, true);
  }
}

function sheetOf(...rules: [string, string][]): Owner {
  const sheet = owned({ cssRules: [], insertRule: () => 0, deleteRule: () => undefined }, false);
  for (const [selector, text] of rules) {
    sheet.insertRule(`${selector} { ${text} }`, sheet.cssRules.length);
  }
  return sheet;
}

const fence = (sheet: Owner): void => fenceRules(sheet.cssRules as unknown as CSSRule[]);
const written = (sheet: { cssRules: CSSStyleRule[] }): [string, string][] => sheet.cssRules.map((rule) => [rule.selectorText, rule.style.cssText]);

class Node implements Matchable {
  readonly tag: string;
  readonly parent: Node | null;
  readonly marks: Map<string, string>;
  constructor(tag: string, parent: Node | null, marks: Record<string, string> = {}) {
    this.tag = tag;
    this.parent = parent;
    this.marks = new Map(Object.entries(marks));
  }
  get parentElement(): Node | null {
    return this.parent;
  }
  getAttribute(name: string): string | null {
    return this.marks.get(name) ?? null;
  }
  setAttribute(name: string, value: string): void {
    this.marks.set(name, value);
  }
  removeAttribute(name: string): void {
    this.marks.delete(name);
  }
}

test("a theme rule reaches neither the place where a message is written nor what draws around its ancestors", () => {
  const html = new Node("html", null);
  const main = new Node("main", html);
  const zone = new Node("form", main, { "data-rcord-protected": "compose" });
  const field = new Node("textarea", zone);
  const aside = new Node("aside", html);
  const marked = markZoneAncestors([zone], new Set(), COMPOSE_HOST);
  const reached = (selector: string, node: Node): boolean => selectorTest(selector.replace(/::[\w-]+$/, ""))(node);
  for (const node of [zone, field]) {
    assert.equal(reached(fenceSelector("*"), node), false, node.tag);
    assert.equal(reached(fenceSelector("*::before"), node), false, `${node.tag}::before`);
  }
  for (const node of [html, main]) {
    assert.equal(reached(fenceSelector("*"), node), true, `${node.tag} keeps the colours of the theme`);
    assert.equal(reached(fenceSelector("*", true), node), false, node.tag);
    assert.equal(reached(fenceSelector("*::after"), node), false, `${node.tag}::after`);
  }
  assert.deepEqual([reached(fenceSelector("*", true), aside), reached(fenceSelector("*::after"), aside)], [true, true]);
  markZoneAncestors([], marked, COMPOSE_HOST);
  assert.deepEqual([html, main].map((node) => node.marks.size), [0, 0]);
});

test("on the ancestors of that place a theme keeps its colours and loses what hides, moves or covers", () => {
  const sheet = sheetOf(["main, .x", "color: red; opacity: 0; transform: scale(0) !important; background-color: blue; --rcord-accent: pink; animation-name: none"], [".y", "color: red"]);
  fence(sheet);
  assert.deepEqual(written(sheet), [
    [`main${ZONE_FENCE}, .x${ZONE_FENCE}`, "color: red; background-color: blue; --rcord-accent: pink;"],
    [
      `main${ZONE_FENCE}${HOST_FENCE}, .x${ZONE_FENCE}${HOST_FENCE}`,
      "color: red; opacity: 0; transform: scale(0) !important; background-color: blue; --rcord-accent: pink; animation-name: none;",
    ],
    [`.y${ZONE_FENCE}`, "color: red;"],
  ]);
  for (const denied of [
    "position", "inset-block-start", "top", "z-index", "display", "visibility", "opacity", "filter", "transform", "translate", "rotate", "scale", "clip-path",
    "mask-image", "zoom", "content", "content-visibility", "contain", "container-type", "mix-blend-mode", "pointer-events", "animation-name", "order", "-webkit-mask-image", "offset-path", "direction", "writing-mode",
  ]) {
    const single = sheetOf(["main", `${denied}: x; color: red`]);
    fence(single);
    assert.equal(single.cssRules[0].style.cssText, "color: red;", denied);
    assert.equal(single.cssRules[1].selectorText, `main${ZONE_FENCE}${HOST_FENCE}`, denied);
  }
});

test("a nested rule still finds its parent when the parent holds that place", () => {
  const sheet = sheetOf(["main", "opacity: 0; color: red"]);
  sheet.cssRules[0].insertRule("& .message { color: blue }", 0);
  fence(sheet);
  assert.deepEqual(written(sheet), [[`main${ZONE_FENCE}`, "color: red;"]]);
  assert.deepEqual(written(sheet.cssRules[0]), [
    [`&${HOST_FENCE}`, "opacity: 0; color: red;"],
    [`& .message${ZONE_FENCE}`, "color: blue;"],
  ]);
});

test("a theme cannot send the shadow or the reflection of its own text far from where it stands", () => {
  for (const near of ["0 0 6px red", "1px 2px 0.5rem rgb(1 2 3 / 50%)", "rgba(0, 0, 0, 0.5) 0px 1px 2px", "0 0 4px color-mix(in srgb, red 20%, blue)", "#ff00ff 0 0 4px, 0 24px 0 #000", "none"]) {
    assert.equal(drawsFar(near), false, near);
  }
  for (const far of ["0 300px 0 red", "0 -25px 0 red", "0 0 6px red, 9rem 0 0 red", "0 2em 0 red", "0 50vh 0 red", "0 calc(20px * 90) 0 red", "0 var(--far) 0 red", "0 1e3px 0 red"]) {
    assert.equal(drawsFar(far), true, far);
  }
  const sheet = sheetOf(["b", "text-shadow: 0 300px 0 red; color: red; -webkit-box-reflect: below; border-image-outset: 90px"], ["i", "text-shadow: 0 0 4px red"], ["u", "filter: drop-shadow(0 300px 0 red)"], ["s", "filter: drop-shadow(0 1px 2px rgb(0 0 0 / 40%)) blur(1px)"]);
  fence(sheet);
  assert.deepEqual(sheet.cssRules.map((rule) => rule.style.cssText).filter((text) => text !== ""), [
    "color: red;",
    "text-shadow: 0 0 4px red;",
    "filter: drop-shadow(0 1px 2px rgb(0 0 0 / 40%)) blur(1px);",
  ]);
});

test("a sheet that only sets variables on the root changes nothing around that place", () => {
  const only = (...rules: [string, string][]): boolean => onlyVariables(sheetOf(...rules).cssRules as unknown as CSSRule[]);
  assert.equal(only([":root", "--rcord-accent: red"], [":root:root", "--rcord-bg-primary: #000000"]), true);
  assert.equal(only([":root", "--rcord-accent: red; color: red"]), false);
  assert.equal(only([":root", "--rcord-accent: red"], ["body::after", "--x: 1"]), false);
  assert.equal(only([":root", "--rcord-wallpaper: url(data:image/png)"]), false, "a picture can carry words");
});

const CLEAR: Look = { shown: true, width: 800, height: 65, cut: 0, aside: 0, legible: true, hits: Array.from({ length: 36 }, () => true) };
const covered = (share: number): Look => ({ ...CLEAR, hits: CLEAR.hits.map((_, index) => index >= CLEAR.hits.length * share) });

test("a theme is stopped when it covers, hides, shrinks or blanks the field someone types in, and for nothing else", () => {
  for (const look of [covered(1), covered(0.3), { ...CLEAR, shown: false }, { ...CLEAR, legible: false }, { ...CLEAR, width: 40, height: 20 }]) {
    assert.deepEqual([doubtful(look), guilty(CLEAR, look)], [true, true], JSON.stringify(look));
  }
  for (const look of [CLEAR, covered(0.1), { ...CLEAR, width: 700 }]) {
    assert.deepEqual([doubtful(look), guilty(CLEAR, look)], [false, false], JSON.stringify(look));
  }
  assert.equal(guilty(covered(1), covered(1)), false, "a window of rcord covers it with or without the theme");
  assert.equal(guilty({ ...CLEAR, shown: false }, { ...CLEAR, shown: false }), false);
  assert.ok(contrastOf([255, 255, 255], [0, 0, 0]) > 20 && contrastOf([90, 90, 90], [92, 92, 92]) < 1.1);
});

test("a margin that pushes the lower edge of the field out of the window does not stop a theme, a field pushed out does", () => {
  const field = (top: number, height = 58) => ({ left: 8, right: 710, top, bottom: top + height });
  const seen = onScreen(field(410), 720, 450);
  assert.deepEqual([seen.top, seen.height, Math.round(seen.cut * 58)], [410, 40, 18], "only the part of the field that shows is watched for what covers it");
  assert.equal(onScreen(field(380), 720, 450).cut, 0);
  for (const [top, stopped] of [[392, false], [401, false], [403, false], [404, true], [420, true], [450, true], [-9_999, true]] as const) {
    const look = { ...CLEAR, cut: onScreen(field(top), 720, 450).cut };
    assert.deepEqual([doubtful(look), guilty(CLEAR, look)], [stopped, stopped], `top ${top}`);
  }
  const short = { ...CLEAR, cut: 0.5 };
  assert.equal(guilty(short, short), false, "a window too small cuts it with or without the theme");
  assert.equal(guilty(CLEAR, { ...covered(0.3), cut: 0.3 }), true, "what covers the part that shows still stops the theme");
});

test("a field pushed aside stops the theme before the start of what is typed leaves the window", () => {
  const field = (left: number, width = 720) => ({ left, right: left + width, top: 392, bottom: 450 });
  for (const [left, stopped] of [[0, false], [-21, false], [-30, true], [-90, true], [-200, true], [60, true]] as const) {
    const { aside, cut } = onScreen(field(left), 720, 450);
    const look = { ...CLEAR, aside, cut };
    assert.deepEqual([cut, doubtful(look), guilty(CLEAR, look)], [0, stopped, stopped], `left ${left}`);
  }
  const narrow = { ...CLEAR, aside: 0.4 };
  assert.equal(guilty(narrow, narrow), false, "a window too narrow cuts it with or without the theme");
});

test("every place where text is written for someone else is marked, and none of these marks pauses the theme", () => {
  const places = [
    "Composer", "PollComposer", "MessageEditor", "ForumView", "MediaGalleryView", "ThreadPanel", "ChannelEdit", "ScheduledDrawer", "BotModalDialog", "ReportDialog", "RequestReport", "GuildEvents",
    "WhiteboardStage", "StatusEditor", "activities/SketchRoom", "activities/GarticRoom", "activities/PetitBacRoom", "activities/CodenamesRoom",
    "VoiceStatusLine", "admin/SystemAnnouncements", "mods/MarketDetail",
  ];
  for (const place of places) {
    assert.match(source(`src/components/${place}.svelte`), /data-rcord-protected="compose"/, place);
  }
  assert.match(source("src/components/Composer.svelte"), /data-rcord-target=\{placeholder\}/);
  const zone = new Node("form", null, { "data-rcord-protected": "compose" });
  assert.deepEqual([selectorTest(COMPOSE_SELECTOR)(zone), selectorTest(SCREEN_SELECTOR)(zone)], [true, false]);
  assert.match(source("src/theme.css"), /:root\[data-rcord-protected-worn\] \[data-rcord-protected="compose"\] \{\n {4}all: initial;/);
});

test("a person met for the first time is shown with the name no one else can take", () => {
  const user = (username: string, display_name: string | null): User => ({ id: "1", username, display_name }) as unknown as User;
  assert.equal(handleOf(user("bob_42", "Alice")), "@bob_42");
  assert.equal(handleOf(user("bob_42", null)), "");
  assert.equal(handleOf(user("bob_42", "bob_42")), "");
  assert.equal(handleOf(null), "");
  const view = source("src/components/DmView.svelte");
  assert.match(view, /data-testid="friend-handle">\{handleOf\(entry\.user\)\}/);
  assert.match(view, /subtitle=\{headline\(activeDm\)\}/);
  assert.match(source("src/components/MessageRequests.svelte"), /data-testid="request-handle">\{handleOf\(entry\.sender\)\}/);
});
