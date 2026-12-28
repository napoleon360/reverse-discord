import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { before, test } from "node:test";
import { rolePaint } from "../src/lib/permissions.ts";
import { guildGroups } from "../src/lib/settingsTree.ts";
import { installPage } from "./support/dom.ts";
import { renderComponent, sharedModule } from "./support/render.ts";

type Call = { method: string; path: string; body: unknown };

let community: typeof import("../src/lib/community.ts");
const calls: Call[] = [];
let reply: { status: number; body: unknown } = { status: 200, body: {} };

const source = (file: string): string => readFileSync(new URL(`../src/${file}`, import.meta.url), "utf8");
const words = (html: string): string => html.replace(/<!--.*?-->/gs, "").replace(/<[^>]*>/g, " ").replace(/\s+/g, " ").trim();

const TIERS = [
  { emojis: 200, stickers: 60, sounds: 48 },
  { emojis: 250, stickers: 75, sounds: 60 },
  { emojis: 350, stickers: 90, sounds: 72 },
  { emojis: 500, stickers: 120, sounds: 96 },
];

before(async () => {
  installPage();
  const define = (name: string, value: unknown): void => void Object.defineProperty(globalThis, name, { configurable: true, writable: true, value });
  define("navigator", { onLine: true, userAgent: "", language: "fr", languages: ["fr"], platform: "" });
  define("matchMedia", () => ({ matches: false, addEventListener: () => undefined, removeEventListener: () => undefined }));
  define("fetch", async (url: string, init: { method?: string; body?: string } = {}) => {
    calls.push({ method: init.method ?? "GET", path: new URL(url).pathname, body: init.body === undefined ? null : JSON.parse(init.body) });
    return new Response(JSON.stringify(reply.body), { status: reply.status, headers: { "content-type": "application/json" } });
  });
  community = await sharedModule("lib/community");
});

test("a role keeps its plain colour for everything that knows no style", async () => {
  const { ROLE_STYLES, ROLE_SWATCHES, secondaryOf } = await sharedModule<typeof import("../src/lib/roleColors.ts")>("lib/roleColors");
  assert.equal(rolePaint({ color: 0 }), null);
  assert.equal(rolePaint({ color: 0, style: "holographic" }), null);
  assert.equal(rolePaint({ color: 0xff8800 }), "#ff8800");
  assert.equal(rolePaint({ color: 0xff8800, style: "solid", color_secondary: 0x00ff00 }), "#ff8800");
  assert.equal(rolePaint({ color: 0xff8800, style: "gradient", color_secondary: 0x0000ff }), "#ff8800 #0000ff");
  assert.equal(rolePaint({ color: 0xff8800, style: "holographic" }), "#ff8800 sheen");
  assert.deepEqual(ROLE_STYLES.map((entry) => entry.style), ["solid", "gradient", "holographic"]);
  for (const swatch of ROLE_SWATCHES) {
    assert.notEqual(secondaryOf(swatch), swatch);
  }
});

test("the ramp of a role stops with high contrast and moves only under the pointer", () => {
  const theme = source("theme.css");
  const rule = (selector: string): string => {
    const start = theme.indexOf(`${selector} {`);
    assert.notEqual(start, -1, selector);
    return theme.slice(start, theme.indexOf("}", start));
  };
  assert.doesNotMatch(rule('\n[style*="--rcord-paint"]'), /animation/);
  assert.match(rule('[style*="--rcord-paint"]:hover'), /animation: rcord-paint/);
  assert.match(rule(':root[data-rcord-contrast="high"] [style*="--rcord-paint"]'), /background-image: none;[\s\S]*animation: none/);
  assert.match(theme, /@media \(prefers-reduced-motion: reduce\) \{\s*\*,[\s\S]*?animation-duration: 0\.01ms !important/);
});

test("supporting a server is one entry of its menu, for every member", async () => {
  const menu = words(await renderComponent("GuildMenu", { canManage: false, canEvents: false, owner: false, hideMuted: false, guildId: "5", onaction: () => undefined }));
  assert.match(menu, /Soutenir le serveur/);
  const member = guildGroups("Pi", { manage: false, ban: false, audit: false, moderate: false, webhooks: false, follows: false });
  const ids = member.flatMap((group) => group.entries.map((entry) => entry.id));
  assert.ok(ids.includes("boosts") && !ids.includes("public-web"));
});

test("the way to the next tier is counted from the tier already reached", () => {
  const at = (count: number, tier: number, everything_open = false) => community.boostProgress({ count, tier, thresholds: [2, 5, 10], everything_open });
  assert.deepEqual(at(0, 0), { share: 0, next: 2, missing: 2 });
  assert.deepEqual(at(3, 1), { share: 1 / 3, next: 5, missing: 2 });
  assert.deepEqual(at(12, 3), { share: 1, next: null, missing: 0 });
  assert.deepEqual(at(0, 3, true), { share: 1, next: null, missing: 0 });
  assert.equal(community.boostsLabel(1), "1 soutien");
  assert.equal(community.boostsLabel(2), "2 soutiens");
  assert.equal(community.gainOf({ tiers: TIERS } as never, 3), "500 emojis, 120 autocollants, 96 sons");
});

test("a page is addressed by the server name or number, and settings travel with their version", async () => {
  assert.equal(community.publicAddress("les-amis", "20", "https://chat.example.org/"), "https://chat.example.org/public/g/les-amis/c/20");
  const known = { guild_id: "5", available: true, enabled: true, slug: "5", invited: false, channels: [], concealed: 0, updated_at: 77 };
  calls.length = 0;
  reply = { status: 200, body: known };
  await community.allowPublicWeb(known, false);
  await community.openPublicChannel(known, "20", true);
  await community.showPublicName("5", true);
  await community.placeBoosts("5", 2);
  assert.deepEqual(calls.map((call) => [call.method, call.path.replace("/api/v1", ""), call.body]), [
    ["PUT", "/guilds/5/public-web", { enabled: false, updated_at: 77 }],
    ["PUT", "/guilds/5/public-web/channels/20", { open: true, updated_at: 77 }],
    ["PUT", "/guilds/5/public-web/name", { shown: true }],
    ["PUT", "/guilds/5/boosts", { slots: 2 }],
  ]);
});

test("every refusal is said in French, without the raw text", async () => {
  for (const code of [40035, 40183, 40184, 40185, 40186, 40187, 40188]) {
    reply = { status: 403, body: { code, message: "raw server text" } };
    const answer = await community.publicWeb("5");
    assert.equal(answer.ok, false);
    const said = answer.ok ? "" : answer.error;
    assert.match(said, /^[A-ZÉ].*\.$/u, String(code));
    assert.doesNotMatch(said, /raw/, String(code));
  }
});

test("a public channel says so in its header and next to the message field, and no other does", async () => {
  const channel = { id: "20", guild_id: "5", name: "annonces", kind: "text", parent_id: null, position: 0, public_web: true };
  const compact = words(await renderComponent("PublicMark", { channel, compact: true }));
  assert.equal(compact, "Public sur le web");
  const note = words(await renderComponent("PublicMark", { channel }));
  assert.match(note, /Public sur le web : tout le monde peut lire ce que vous écrivez ici\. Choisir mon nom/);
  assert.match(source("App.svelte"), /\{#if channel\?\.public_web\}\s*\{#await import\("[./a-z]*PublicMark\.svelte"\)\}\s*\{@render publicNote\(\)\}\s*\{:then /);
  assert.match(source("App.svelte"), /\{#snippet publicNote\(\)\}\s*<p [^>]*>Public sur le web : tout le monde peut lire ce que vous écrivez ici\.<\/p>/);
  assert.match(source("components/ChannelHeader.svelte"), /\{#if channel\?\.public_web\}\s*\{#await import\("[./a-z]*PublicMark\.svelte"\)\}\s*<span>Public sur le web<\/span>\s*\{:then /);
  assert.match(await renderComponent("PublicMark", { channel, compact: true }), /<button[^>]*aria-label="Public sur le web : en savoir plus"/);
  assert.ok(source("lib/store.ts").includes("public_web: payload.public_web === true"));
});

test("before a channel opens, its team learns what does not protect the page and what shows at once", () => {
  const pane = source("components/guild/GuildPublicWeb.svelte").replace(/\s+/g, " ");
  const warning = pane.slice(pane.indexOf('data-testid="public-web-warning"'), pane.indexOf('data-testid="public-web-confirm"'));
  assert.match(warning, /<p>Le règlement, l'accueil et la candidature du serveur ne protègent pas cette page\.<\/p>/);
  assert.doesNotMatch(warning, /\{#if/);
  assert.match(pane, /Aucun message écrit avant l'ouverture n'y paraît, mais le nom et le sujet du salon s'y lisent aussitôt\./);
});

const ROOM = { id: "20", guild_id: "5", name: "annonces", kind: "text", parent_id: null, position: 0 };
const ME = { id: "1", username: "alice", display_name: null, avatar_url: null };

async function room(open: boolean, online: boolean): Promise<typeof import("../src/lib/store.ts")> {
  const store = await sharedModule<typeof import("../src/lib/store.ts")>("lib/store");
  store.app.update((state) => ({
    ...state,
    user: ME,
    channels: [{ ...ROOM, public_web: open }],
    activeGuildId: "5",
    activeChannelId: "20",
    gatewayStatus: online ? "online" : "offline",
  }) as never);
  reply = { status: 200, body: { id: "900", channel_id: "20", author_id: "1", content: "bonjour", created_at: 5 } };
  calls.length = 0;
  return store;
}

const posted = (): unknown[] => calls.filter((call) => call.method === "POST").map((call) => (call.body as { public_web?: unknown }).public_web);

test("a message says it may be public only when its author saw the mark while writing", async () => {
  const store = await room(true, true);
  assert.equal(await store.postMessage("bonjour"), true);
  assert.equal(await store.postPoll({ kind: "channel", channelId: "20" }, { question: "Ici ?", answers: ["oui", "non"] } as never), true);
  const kit = await sharedModule<typeof import("../src/lib/chatActions.ts")>("lib/chatActions");
  assert.equal(await kit.sendSticker({ channelId: "20" }, "7"), null);
  assert.deepEqual(posted(), [true, true, true]);
  await room(false, true);
  assert.equal(await store.postMessage("bonjour"), true);
  assert.equal(await store.postPoll({ kind: "channel", channelId: "20" }, { question: "Ici ?", answers: ["oui", "non"] } as never), true);
  assert.equal(await kit.sendSticker({ channelId: "20" }, "7"), null);
  assert.deepEqual(posted(), [undefined, undefined, undefined]);
});

test("a message written offline keeps what its author saw, whatever the channel became since", async () => {
  for (const [seen, now] of [[false, true], [true, false]]) {
    const store = await room(seen === true, false);
    assert.equal(await store.postMessage("écrit hors ligne"), true);
    assert.deepEqual(calls, []);
    await room(now === true, true);
    await store.flushOutbox();
    assert.deepEqual(posted(), [seen ? true : undefined]);
  }
});

test("the queue of the browser never invents the mark for a message that has none", async () => {
  const { loadOutbox, saveOutbox } = await sharedModule<typeof import("../src/lib/outbox.ts")>("lib/outbox");
  const item = { key: "a", target: { kind: "channel", id: "20", guildId: "5" }, body: "x", text: "x", replyId: null, attachmentIds: [], silent: false, ttlSecs: null, anchor: null, uncertain: false, status: "waiting", error: null, createdAt: 5 } as const;
  saveOutbox("rcord.outbox:essai:1", [item, { ...item, key: "b", publicWeb: true }, { ...item, key: "c", publicWeb: "true" }] as never);
  assert.deepEqual(loadOutbox("rcord.outbox:essai:1").map((entry) => entry.publicWeb), [false, true, false]);
});

test("the audit log names both new actions and their changes", async () => {
  const { describeChanges } = await sharedModule<typeof import("../src/lib/auditChanges.ts")>("lib/auditChanges");
  assert.deepEqual(describeChanges({ slots: { old: 0, new: 2 } }), ["Soutiens : 0 → 2"]);
  assert.deepEqual(describeChanges({ channel_id: "20", open: { old: false, new: true } }), ["Salon : 20", "Public sur le web : non → oui"]);
  const log = source("components/AuditLog.svelte");
  assert.match(log, /boost_update: "[^"]+"/);
  assert.match(log, /public_web_update: "[^"]+"/);
});

test("the new screens and the member list stay out of the startup bundle", () => {
  for (const eager of ["App.svelte", "components/GuildSettings.svelte", "components/ChannelHeader.svelte", "lib/store.ts"]) {
    assert.doesNotMatch(source(eager), /from "[^"]*(?:community|GuildBoosts|GuildPublicWeb|PublicMark|PublicName|MemberList)(?:\.svelte)?"/, eager);
  }
});
