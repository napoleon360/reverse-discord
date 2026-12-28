import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { before, test } from "node:test";
import type { FamilyLink, FamilyOverview } from "../src/lib/family.ts";
import type { SafetySettings, SensitiveChoice } from "../src/lib/safety.ts";
import { installPage } from "./support/dom.ts";
import { parseMarkup } from "./support/markup.ts";
import type { MarkupNode } from "./support/markup.ts";
import { renderComponent, sharedModule } from "./support/render.ts";

type Store = typeof import("../src/lib/store.ts");

const ALICE = { id: "1", username: "alice" };
const BOB = { id: "2", username: "bob" };
const CAROL = { id: "3", username: "carol" };
const PICTURE = { id: "90", filename: "plage.png", size: 10, content_type: "image/png", url: "/api/v1/attachments/90/plage.png", thumb_url: "/api/v1/attachments/90/thumb", width: 800, height: 600 };
const FILM = { ...PICTURE, id: "91", filename: "film.mp4", content_type: "video/mp4", thumb_url: null };

let store: Store;
let safetyKit: typeof import("../src/lib/safety.ts");
let veils: typeof import("../src/lib/mediaVeil.ts");
let actions: typeof import("../src/lib/safetyActions.ts");
let family: typeof import("../src/lib/family.ts");
const called: string[] = [];

function choose(patch: Partial<SafetySettings> | null): void {
  const safety = patch === null ? null : { ...safetyKit.readSafety(null), ...patch };
  store.app.update((state) => ({ ...state, safety }));
}

async function drawn(path: string, props: Record<string, unknown>, state: Record<string, unknown> = {}): Promise<MarkupNode> {
  return parseMarkup(await renderComponent(path, props, state));
}

function addresses(root: MarkupNode): number {
  return root.all("img").length + root.all("video").length + root.all("a").length;
}

before(async () => {
  installPage();
  const define = (name: string, value: unknown): void => void Object.defineProperty(globalThis, name, { configurable: true, writable: true, value });
  define("navigator", { onLine: true, userAgent: "", language: "fr", languages: ["fr"], platform: "" });
  define("matchMedia", () => ({ matches: false, addEventListener: () => undefined, removeEventListener: () => undefined }));
  define("fetch", async (url: string) => {
    called.push(new URL(url).pathname);
    return new Response("[]", { status: 200, headers: { "content-type": "application/json" } });
  });
  store = await sharedModule<Store>("lib/store");
  safetyKit = await sharedModule("lib/safety");
  veils = await sharedModule("lib/mediaVeil");
  actions = await sharedModule("lib/safetyActions");
  family = await sharedModule("lib/family");
  store.app.update(
    (state) =>
      ({
        ...state,
        user: ALICE,
        relationships: [{ kind: "friend", user: BOB }, { kind: "blocked", user: CAROL }],
      }) as never,
  );
});

test("an account that never chose anything keeps every picture, except those marked sensitive", () => {
  const usual = safetyKit.readSafety(undefined);
  assert.deepEqual(usual, { protected: false, age_confirmed: false, sensitive_media: "flagged", locked: false, linked_parents: 0 });
  assert.equal(veils.mediaVeil(usual, { flagged: false, own: false, stranger: true }), "none");
  assert.equal(veils.mediaVeil(usual, { flagged: true, own: false, stranger: false }), "hide");
});

test("each choice hides what it says, and nothing is shown before the choice is known", () => {
  const cases: [SensitiveChoice, boolean, boolean, boolean, string][] = [
    ["show", true, false, true, "none"],
    ["flagged", false, false, true, "none"],
    ["strangers", false, false, true, "hide"],
    ["strangers", false, false, false, "none"],
    ["strangers", true, false, false, "hide"],
    ["all", false, false, false, "hide"],
    ["all", false, true, false, "none"],
    ["all", true, true, false, "hide"],
  ];
  for (const [sensitive_media, flagged, own, stranger, expected] of cases) {
    const settings = { ...safetyKit.readSafety(null), sensitive_media };
    assert.equal(veils.mediaVeil(settings, { flagged, own, stranger }), expected, JSON.stringify([sensitive_media, flagged, own, stranger]));
  }
  assert.equal(veils.mediaVeil(null, { flagged: false, own: true, stranger: false }), "wait");
});

test("only a friend is not a stranger: neither someone blocked, nor a sender without an account", () => {
  const circle = { user: ALICE, relationships: [{ kind: "friend", user: BOB }, { kind: "blocked", user: CAROL }] };
  assert.equal(veils.stranger(circle, "1"), false);
  assert.equal(veils.stranger(circle, "2"), false);
  assert.equal(veils.stranger(circle, "3"), true);
  assert.equal(veils.stranger(circle, null), true);
});

test("a hidden picture or film leaves no address in the page before the click, then is drawn", async () => {
  choose({ sensitive_media: "flagged" });
  for (const file of [PICTURE, FILM]) {
    const props = { savedFiles: [], authorId: "2" };
    const hidden = await drawn("MessageAttachments", { ...props, attachments: [{ ...file, sensitive: true }] });
    assert.equal(hidden.all('[data-testid="sensitive-media"]').length, 1);
    assert.equal(addresses(hidden), 0, file.filename);
    assert.ok(!hidden.words().includes(file.filename));
    const adult = await drawn("MessageAttachments", { ...props, adult: true, attachments: [file] });
    assert.equal(addresses(adult), 0, `${file.filename} in an adults-only channel`);
    const opened = await drawn("MessageAttachments", { ...props, attachments: [{ ...file, sensitive: true }] }, { uncovered: { [file.id]: true } });
    assert.equal(opened.all('[data-testid="sensitive-media"]').length, 0);
    assert.ok(opened.all("img").length + opened.all("video").length > 0);
    const plain = await drawn("MessageAttachments", { ...props, attachments: [file] });
    assert.ok(plain.all("img").length + plain.all("video").length > 0, "an ordinary file is drawn as before");
  }
  choose(null);
  const early = await drawn("MessageAttachments", { savedFiles: [], authorId: "2", attachments: [PICTURE] });
  assert.equal(early.all('[data-testid="media-waiting"]').length, 1);
  assert.equal(addresses(early), 0);
});

test("the preview of a link follows the same choice as a file", async () => {
  const embed = { url: "https://exemple.fr/x", provider: null, title: "Titre", description: null, thumbnail: { url: "/api/v1/embeds/9/thumb", width: 400, height: 300 }, video: null };
  const props = { url: embed.url, host: "exemple.fr", path: "/x", embed };
  const hidden = await drawn("EmbedCard", { ...props, veil: "hide" });
  assert.equal(hidden.all("img").length, 0);
  assert.equal(hidden.all('[data-testid="sensitive-media"]').length, 1);
  const plain = await drawn("EmbedCard", { ...props, veil: "none" });
  assert.equal(plain.all("img").length, 1);
});

test("an adults-only channel asks for nothing before the answer, and reads its history after it", async () => {
  const room = { id: "20", guild_id: "7", name: "nuit", kind: "text", nsfw: true, position: 0 };
  store.app.update((state) => ({ ...state, channels: [room], activeGuildId: "7" }) as never);
  choose({});
  called.length = 0;
  await store.openChannel("20");
  assert.deepEqual(called, []);
  choose({ age_confirmed: true });
  await actions.enterRoom("20");
  assert.ok(called.includes("/api/v1/channels/20/messages"));
  assert.equal(safetyKit.gated(room, null), true);
  assert.equal(safetyKit.gated({ nsfw: false }, null), false);
});

test("a room opened before the choice was known is read as soon as the answer arrives, once", async () => {
  const room = { id: "20", guild_id: "7", name: "nuit", kind: "text", nsfw: true, position: 0 };
  store.app.update((state) => ({ ...state, channels: [room], activeGuildId: "7" }) as never);
  choose(null);
  await store.openChannel("20");
  const settled = (): Promise<void> => new Promise((done) => setTimeout(done, 20));
  const read = (): number => called.filter((path) => path === "/api/v1/channels/20/messages").length;
  called.length = 0;
  store.adoptSafety({ age_confirmed: false });
  await settled();
  assert.equal(read(), 0);
  store.adoptSafety({ age_confirmed: true });
  await settled();
  assert.equal(read(), 1);
  store.adoptSafety({ age_confirmed: true, sensitive_media: "all" });
  await settled();
  assert.equal(read(), 1);
});

test("the question about age says that it checks nothing and keeps no birth date", async () => {
  choose({});
  const gate = await drawn("AgeGate", { channelId: "20" });
  assert.match(gate.words(), /rcord ne vérifie pas votre âge/);
  assert.match(gate.words(), /jamais une date de naissance/);
  assert.equal(gate.all('[data-testid="age-gate-confirm"]').length, 1);
  assert.equal(gate.all('[data-testid="age-gate-back"]').length, 1);
});

test("a protected account cannot show everything, sees why it is locked, and is not offered the adults-only answer", async () => {
  choose({ protected: true, locked: true, linked_parents: 1, sensitive_media: "all" });
  const page = await drawn("settings/SafetySettings", { onfamily: () => undefined });
  assert.equal(page.all('[data-testid="sensitive-show"]').length, 0);
  assert.equal(page.all('[data-testid="protected-locked"]').length, 1);
  assert.equal(page.all('[data-testid="age-confirm"]').length, 0);
  assert.equal(page.all('[data-testid="age-closed"]').length, 1);
  assert.match(page.words(), /ne demande jamais votre date de naissance/);
  choose({});
  const usual = await drawn("settings/SafetySettings", {});
  assert.equal(usual.all('[data-testid="sensitive-show"]').length, 1);
  assert.equal(usual.all('[data-testid="protected-locked"]').length, 0);
  assert.equal(usual.all('[data-testid="age-confirm"]').length, 1);
});

test("a link that leaves the server is recognised whatever its writing, and one of the server is not", () => {
  const own = ["https://rcord.exemple.fr"];
  assert.equal(actions.leadsOutside("https://ailleurs.exemple/x", own), true);
  assert.equal(actions.leadsOutside("https://rcord.exemple.fr.ailleurs.exemple/", own), true);
  assert.equal(actions.leadsOutside("https://rcord.exemple.fr/invite/abc", own), false);
  assert.equal(actions.leadsOutside("blob:https://rcord.exemple.fr/1", own), false);
  assert.equal(actions.leadsOutside("pas une adresse", own), false);
});

test("a family code is accepted grouped, dashed or scanned, and refused when a character is missing", () => {
  const code = "0123456789abcdef".repeat(4);
  assert.equal(family.codeIssue(family.groupedCode(code)), null);
  assert.equal(family.codeIssue(`rcord-famille:${code}`), null);
  assert.equal(family.codeIssue(code.toUpperCase()), null);
  assert.match(family.codeIssue(code.slice(1)) ?? "", /64/);
  assert.match(family.codeIssue("  ") ?? "", /Collez/);
});

test("the calls are told as two numbers", () => {
  assert.equal(family.callsLine(0, 0), "aucun appel vocal, aucun appel vidéo");
  assert.equal(family.callsLine(1, 2), "1 appel vocal, 2 appels vidéo");
  assert.equal(family.callsLine(3, 1), "3 appels vocaux, 1 appel vidéo");
});

test("the youth reads the whole list before answering, and the limit of the lock is written as it is", async () => {
  choose({ protected: true });
  const asking: FamilyLink = { id: "5", role: "youth", other: CAROL as never, created_at: 1, accepted_at: null, locked: false };
  const page = await drawn("settings/FamilySettings", {}, { links: [asking] });
  const words = page.words();
  for (const line of [...family.SHARED, ...family.NEVER_SHARED]) {
    assert.ok(words.includes(line), line);
  }
  assert.ok(words.includes(family.LOCK_LIMIT));
  assert.ok(words.includes(family.SHARED_PACE), "the pace is read before the answer");
  assert.match(family.LOCK_LIMIT, /rompre le lien à tout moment/);
  assert.equal(page.all('[data-testid="family-accept"]').length, 1);
  assert.equal(page.all('[data-testid="family-refuse"]').length, 1);
  const active = await drawn("settings/FamilySettings", {}, { links: [{ ...asking, accepted_at: 2 }] });
  assert.equal(active.all('[data-testid="family-end"]').length, 1);
  assert.equal(active.all('[data-testid="family-lock"]').length, 0, "only the parent locks");
});

test("the summary is drawn by one component for both, without knowing who reads it", async () => {
  const view: FamilyOverview = {
    link_id: "5",
    youth_id: "1",
    accepted_at: 1,
    days: 7,
    protected: true,
    locked: true,
    new_friends: [{ name: "bob", day: "2027-01-15" }],
    new_guilds: [{ name: "Atelier", day: "2027-01-14" }],
    voice_calls: 2,
    video_calls: 1,
    setting_changes: [{ setting: "password", day: "2027-01-13" }],
  };
  const page = await drawn("settings/FamilyOverview", { linkId: "5" }, { view });
  for (const words of ["bob", "Atelier", "2 appels vocaux, 1 appel vidéo", "Mot de passe changé", "protection verrouillée", family.SHARED_PACE]) {
    assert.ok(page.words().includes(words), words);
  }
  assert.match(family.SHARED_PACE, /tout de suite.*relit souvent.*appels d'aujourd'hui sont comptés demain.*heure universelle/);
  assert.deepEqual(page.all("time").map((entry) => entry.getAttribute("datetime")), ["2027-01-15", "2027-01-14", "2027-01-13"]);
  for (const day of ["15/01/2027", "14/01/2027", "13/01/2027"]) {
    assert.ok(page.words().includes(day), day);
  }
  const source = readFileSync(new URL("../src/components/settings/FamilyOverview.svelte", import.meta.url), "utf8");
  assert.match(source, /type Props = \{ linkId: Id \};/);
  const host = readFileSync(new URL("../src/components/settings/FamilySettings.svelte", import.meta.url), "utf8");
  assert.equal(host.match(/<FamilyOverview linkId=\{link\.id\} \/>/g)?.length, 2);
});

test("the age question empties the room only once it is mounted, so that its own write never removes it", () => {
  const gate = readFileSync(new URL("../src/components/AgeGate.svelte", import.meta.url), "utf8");
  assert.match(gate, /onMount\(\(\) => \{\s*const timer = setTimeout\(emptyGatedRoom\);\s*return \(\) => clearTimeout\(timer\);/);
  assert.doesNotMatch(gate, /onMount\(emptyGatedRoom\)/);
});

test("closing an adults-only room takes its search results off the screen, and no others", () => {
  const before = store.app;
  const hit = (id: string, channel: string): unknown => ({ message: { id, channel_id: channel }, snippet: "" });
  before.update(
    (state) =>
      ({
        ...state,
        channels: [{ id: "20", nsfw: true }, { id: "21" }],
        search: { ...state.search, open: true, total: 2, hits: [hit("1", "20"), hit("2", "21")] },
      }) as never,
  );
  const left = (): string[] => {
    let ids: string[] = [];
    before.subscribe((state) => (ids = state.search.hits.map((entry) => entry.message.id)))();
    return ids;
  };
  choose({ age_confirmed: true });
  actions.emptyGatedRoom();
  assert.deepEqual(left(), ["1", "2"]);
  choose({ age_confirmed: false });
  actions.emptyGatedRoom();
  assert.deepEqual(left(), ["2"]);
  before.subscribe((state) => assert.equal(state.search.total, 1))();
});
