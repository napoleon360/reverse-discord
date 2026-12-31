import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { before, test } from "node:test";
import type { LayoutComponent } from "../src/lib/appTypes.ts";
import { layoutRoom, visibleAttachments } from "../src/lib/embeddedFiles.ts";
import { galleryShape, layoutControls, layoutTexts, mediaBox } from "../src/lib/layout.ts";
import { pinned } from "../src/lib/scrollPin.ts";
import { PLAIN_CONTEXT, parseMessage, plainExcerpt } from "../src/lib/markdown.ts";
import type { SensitiveChoice } from "../src/lib/safety.ts";
import { installPage } from "./support/dom.ts";
import { parseMarkup } from "./support/markup.ts";
import type { MarkupNode } from "./support/markup.ts";
import { renderComponent, sharedModule } from "./support/render.ts";

type Store = typeof import("../src/lib/store.ts");
type Fixed = { id: string; filename: string; content_type: string; url: string; thumb_url: string | null; [more: string]: unknown };

const VIEWER = "1";
const LAUNCHER = "2";
const ROBOT = "90";
const RELAYED = "/api/v1/app-media/abc?sig=1";

let store: Store;
let safetyKit: typeof import("../src/lib/safety.ts");

function file(id: string, filename: string, more: Record<string, unknown> = {}): Fixed {
  const url = `/api/v1/attachments/${id}/download?sig=1`;
  return { id, filename, content_type: "image/png", size_bytes: 10, url, thumb_url: `${url}&thumb=1`, width: 800, height: 400, spoiler: false, ...more };
}

const FILES = [file("10", "plan.png"), file("11", "film.mp4", { content_type: "video/mp4", thumb_url: null }), file("12", "notes.txt", { content_type: "text/plain", thumb_url: null, width: null, height: null }), file("13", "libre.png")];

const TREE: LayoutComponent[] = [
  {
    type: "container",
    accent_color: 0x112233,
    components: [
      { type: "text_display", content: "## Titre de <script>alert(1)</script>" },
      { type: "section", components: [{ type: "text_display", content: "Ligne **forte**" }], accessory: { type: "thumbnail", media: { url: RELAYED }, description: "Une vignette" } },
      { type: "separator", divider: true, spacing: "large" },
      { type: "media_gallery", items: [{ media: { url: "attachment://plan.png" }, description: "Le plan du parc" }, { media: { url: "attachment://film.mp4" } }] },
      { type: "file", file: { url: "attachment://notes.txt" } },
      { type: "action_row", components: [{ type: "button", style: "link", label: "Site", url: "https://site.example/" }] },
    ],
  },
  { type: "section", components: [{ type: "text_display", content: "À voir" }], accessory: { type: "button", style: "primary", label: "Suite", custom_id: "suite" } },
];

function choose(sensitive_media: SensitiveChoice): void {
  store.app.update((state) => ({ ...state, safety: { ...safetyKit.readSafety(null), sensitive_media } }));
}

function message(attachments: readonly Fixed[] = FILES, launcher: string | null = null): Record<string, unknown> {
  const interaction = launcher === null ? {} : { interaction: { id: "8", name: "note", user_id: launcher, personal: true } };
  return { id: "700", channel_id: "30", author_id: ROBOT, content: "Titre", attachments, app: { layout: TREE, ...interaction } };
}

async function laid(layout: readonly LayoutComponent[], more: Record<string, unknown> = {}, state: Record<string, unknown> = {}): Promise<MarkupNode> {
  const props = { message: message(), layout, adult: false, label: "Robot", savedFiles: [], onnotice: () => undefined, ...more };
  return parseMarkup(await renderComponent("ComponentsV2", props, state));
}

function addresses(root: MarkupNode): string[] {
  return ["img", "video", "a"].flatMap((tag) => root.all(tag)).flatMap((node) => [node.getAttribute("src"), node.getAttribute("href")]).filter((found) => found !== null);
}

before(async () => {
  installPage();
  const define = (name: string, value: unknown): void => void Object.defineProperty(globalThis, name, { configurable: true, writable: true, value });
  define("navigator", { onLine: true, userAgent: "", language: "fr", languages: ["fr"], platform: "" });
  define("matchMedia", () => ({ matches: false, addEventListener: () => undefined, removeEventListener: () => undefined }));
  store = await sharedModule<Store>("lib/store");
  safetyKit = await sharedModule("lib/safety");
  store.app.update((state) => ({ ...state, user: { id: VIEWER, username: "nora" }, relationships: [] }) as never);
  choose("flagged");
});

test("a file named by the layout is not repeated under it, and the others stay", () => {
  assert.deepEqual(visibleAttachments(FILES, undefined, TREE).map((entry) => entry.filename), ["libre.png"]);
  const twins = [file("20", "plan.png"), file("21", "plan.png")];
  assert.deepEqual(visibleAttachments(twins, undefined, TREE).map((entry) => entry.id), ["21"], "only the one that is drawn goes away");
  assert.deepEqual(visibleAttachments(FILES, undefined).length, FILES.length, "a message without a layout is untouched");
  const embeds = [{ image: { url: FILES[0].url } }];
  assert.deepEqual(visibleAttachments(FILES, embeds).map((entry) => entry.id), ["11", "12", "13"]);
});

test("the layout gives its texts, its controls, its room and the shape of its galleries", () => {
  assert.deepEqual(layoutTexts(TREE), ["## Titre de <script>alert(1)</script>", "Ligne **forte**", "À voir"]);
  assert.deepEqual(layoutControls(TREE).map((entry) => (entry.type === "button" ? entry.label : "")), ["Site", "Suite"]);
  assert.ok(layoutRoom(TREE) > layoutRoom(TREE.slice(1)) && layoutRoom([]) === 0);
  assert.deepEqual([1, 2, 3, 4, 5, 10].map(galleryShape), ["one", "two", "three", "four", "many", "many"]);
  assert.deepEqual(mediaBox(4_000, 2_000), { width: 480, ratio: "4000 / 2000" });
  assert.deepEqual(mediaBox(20, 10), { width: 20, ratio: "20 / 10" }, "a small picture is never stretched");
  assert.equal(mediaBox(null, 10), null);
});

test("every component is drawn from this server, described, and its text stays text", async () => {
  const drawn = await laid(TREE);
  assert.match(drawn.one("layout-container").getAttribute("style") ?? "", /border-left-color: ?#112233/);
  assert.equal(drawn.all("script").length, 0);
  assert.match(drawn.words(), /<script>alert\(1\)<\/script>/);
  assert.equal(drawn.all("strong").length, 1);
  assert.equal(drawn.all("hr").length, 1);
  const own = addresses(drawn).filter((address) => address !== "https://site.example/");
  assert.ok(own.length >= 5 && own.every((address) => address.startsWith("/api/v1/") || address.startsWith("https://rcord.test/api/v1/")), own.join(" "));
  assert.deepEqual(drawn.all("img").map((node) => node.getAttribute("alt")), ["Une vignette", "Le plan du parc"]);
  assert.equal(drawn.one("layout-gallery").getAttribute("aria-label"), "Galerie de 2 médias");
  assert.equal(drawn.all("video")[0]?.getAttribute("aria-label"), "Lecture vidéo de film.mp4");
  assert.match(drawn.one("layout-file").words(), /notes\.txt/);
  assert.equal(drawn.one("component-link").getAttribute("href"), "https://site.example/");
  assert.equal(drawn.one("component-button-suite").getAttribute("disabled"), null);
});

test("an address of another site is never put in the page", async () => {
  for (const url of ["https://pisteur.example/a.png", "//pisteur.example/a.png", "attachment://absent.png", "data:image/png;base64,AAAA"]) {
    const drawn = await laid([
      { type: "media_gallery", items: [{ media: { url } }] },
      { type: "section", components: [{ type: "text_display", content: "a" }], accessory: { type: "thumbnail", media: { url } } },
      { type: "file", file: { url } },
    ]);
    assert.deepEqual(addresses(drawn), [], url);
    assert.equal(drawn.all('[data-testid="layout-media-lost"]').length, 2, url);
  }
});

test("a hidden or sensitive media leaves no address in the page before the click", async () => {
  const gallery = (spoiler: boolean): LayoutComponent[] => [{ type: "media_gallery", items: [{ media: { url: "attachment://plan.png" }, spoiler }] }];
  const veiled = await laid(gallery(true));
  assert.deepEqual(addresses(veiled), []);
  assert.match(veiled.one("layout-media-spoiler").getAttribute("aria-label") ?? "", /afficher le média masqué/);
  assert.equal(addresses(await laid(gallery(true), {}, { opened: { "10": true } })).length, 2);
  assert.deepEqual(addresses(await laid(gallery(false), { message: message([file("10", "plan.png", { spoiler: true })]) })), [], "the mark of the file counts too");
  const sensitive = { message: message([file("10", "plan.png", { sensitive: true })]) };
  const hidden = await laid(gallery(false), sensitive);
  assert.equal(hidden.all('[data-testid="sensitive-media"]').length, 1);
  assert.deepEqual(addresses(hidden), []);
  assert.deepEqual(addresses(await laid(gallery(false), { adult: true })), []);
  assert.equal(addresses(await laid(gallery(false), sensitive, { uncovered: { "10": true } })).length, 2);
  const whole: LayoutComponent[] = [{ ...(TREE[0] as Extract<LayoutComponent, { type: "container" }>), spoiler: true }];
  const shut = await laid(whole);
  assert.deepEqual(addresses(shut), []);
  assert.doesNotMatch(shut.words(), /Titre|forte|notes/);
  assert.match(shut.one("layout-spoiler").getAttribute("aria-label") ?? "", /afficher le contenu masqué/);
  assert.ok(addresses(await laid(whole, {}, { opened: { "container-0-Titre": true } })).length > 4);
  assert.deepEqual(addresses(await laid(whole, { message: { ...message(), content: "Autre" } }, { opened: { "container-0-Titre": true } })), [], "a changed message is hidden again");
  choose("all");
  const every = await laid(TREE);
  assert.equal(every.all("img").length + every.all("video").length, 0);
  choose("flagged");
});

test("the economy of data holds a layout media back until the click", async () => {
  store.app.update((state) => ({ ...state, settings: { ...state.settings, ui: { ...state.settings.ui, data_saver_mode: true } } }));
  const items = [{ media: { url: RELAYED } }, { media: { url: "attachment://film.mp4" } }, { media: { url: "attachment://plan.png" } }];
  const drawn = await laid([{ type: "media_gallery", items }]);
  assert.equal(drawn.all('[data-testid="layout-media-saver"]').length, 2, "the film and the picture of unknown weight");
  assert.equal(drawn.all("img").length, 1, "a light picture is drawn");
  store.app.update((state) => ({ ...state, settings: { ...state.settings, ui: { ...state.settings.ui, data_saver_mode: false } } }));
});

test("the buttons of a personal answer belong to the person who ran it, in a section as in a row", async () => {
  const pressed = async (launcher: string | null): Promise<string | null> => {
    const drawn = await laid(TREE, { message: message(FILES, launcher) });
    return drawn.one("component-button-suite").getAttribute("disabled");
  };
  assert.notEqual(await pressed(LAUNCHER), null);
  assert.equal(await pressed(VIEWER), null);
  assert.equal(await pressed(null), null);
  const parts = parseMarkup(await renderComponent("AppMessageParts", { message: message(FILES, LAUNCHER) }));
  assert.match(parts.one("components-reserved").words(), /Seule la personne qui a lancé la commande/);
});

test("a component of a later version is said, and nothing around it is lost", async () => {
  const drawn = await laid([{ type: "carousel" } as never, { type: "text_display", content: "après" }]);
  assert.match(drawn.words(), /version plus récente de rcord\. après/);
});

test("the layout is fetched on demand, keeps its room and its words when it cannot be", () => {
  const source = (path: string): string => readFileSync(new URL(`../src/components/${path}.svelte`, import.meta.url), "utf8");
  const parts = source("AppMessageParts");
  assert.match(parts, /\{#await import\("\.\/ComponentsV2\.svelte"\)\}\s*<div aria-hidden="true" style:height=\{`\$\{layoutRoom\(layout\)\}px`\}>/);
  assert.match(parts, /\{:catch\}\s*<div class="plain" data-testid="layout-text"><EmbedMarkdown text=\{message\.content\} context=/, "what is hidden stays hidden");
  for (const host of ["GuildMessage", "DmConversation"]) {
    const read = source(host);
    assert.match(read, /content=\{layout\.length > 0 \? "" : /, `${host} never writes the text twice`);
    assert.match(read, /\{:catch\}\s*\{#if layout\.length > 0\}<p>\{plainExcerpt\(message\.content, 4_000\)\}<\/p>\{\/if\}/, `${host} keeps the text without the screen, and hides what is hidden`);
  }
  assert.ok(!["ComponentsV2", "AppRow", "AppMessageParts"].some((path) => source(path).includes("{@html")));
});

test("the bar of a private reply says when it answers an application", async () => {
  const conversation = readFileSync(new URL("../src/components/DmConversation.svelte", import.meta.url), "utf8");
  assert.match(conversation, /<ReplyBanner message=\{replyTo\} ondismiss=/);
  const bar = parseMarkup(await renderComponent("ReplyBanner", { message: { id: "9", dm_id: "3", author_id: ROBOT, author_bot: true, content: "Bonjour" }, ondismiss: () => undefined }));
  assert.equal(bar.one("quote-badge").words(), "APP");
});

test("a hidden block stays hidden in the text that other screens read", () => {
  const read = (nodes: readonly unknown[]): string => JSON.stringify(nodes, (key, value: unknown) =>
    typeof value === "object" && value !== null && "kind" in value && value.kind === "spoiler" ? null : value);
  for (const text of [
    "*Avant\n||Le coupable||\n||Le jardinier||\n||avoue||",
    "Avant a\n||b Le jardinier||",
    "Si a \n||b Le jardinier||",
  ]) {
    assert.doesNotMatch(read(parseMessage(text, PLAIN_CONTEXT).blocks), /jardinier/, text);
    assert.doesNotMatch(plainExcerpt(text, 200), /jardinier/, text);
  }
});

test("a list held at the bottom stays there when its last messages grow, until the reader goes up", () => {
  assert.equal(pinned(1_000, 1_000), true);
  assert.equal(pinned(1_000, 1_079), true, "the browser moved the page down while a message above grew");
  assert.equal(pinned(1_000, 999.4), true);
  assert.equal(pinned(1_000, 960), false, "the reader scrolled up");
  assert.equal(pinned(null, 5_000), false);
  for (const name of ["MessageList", "DmConversation"]) {
    const list = readFileSync(new URL(`../src/components/${name}.svelte`, import.meta.url), "utf8");
    assert.match(list, /\} else if \(!pinned\(bottomTop, viewport\.scrollTop\)\) \{\s*bottomTop = null;/);
    assert.match(list, /const held = pinned\(bottomTop, element\.scrollTop\);\s*if \(held && positioned/);
  }
});

test("a reaction slot waits, then says it is offline, without holding the message", () => {
  const rich = readFileSync(new URL("../src/components/RichMessage.svelte", import.meta.url), "utf8");
  assert.match(rich, /\{#await import\("\.\/MessageReactions\.svelte"\)\}\s*<div class="reaction-slot" aria-hidden="true">/);
  assert.match(rich, /\{:catch\}\s*\{@render absent\("Réactions indisponibles"\)\}/);
  assert.match(rich, /use:whenBack>\s*\{what\} hors ligne : reconnectez-vous puis <button type="button" class="ui-link" onclick=\{again\}>réessayez<\/button>\./);
  assert.match(rich, /addEventListener\("online", again\)[\s\S]*removeEventListener\("online", again\)/);
  assert.match(rich, /\{#key attempt\}[\s\S]*MessageReactions\.svelte[\s\S]*\{\/key\}/);
});
