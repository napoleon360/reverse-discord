import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { before, test } from "node:test";
import type { InstallPreview } from "../src/lib/appTypes.ts";
import type { Channel, Guild } from "../src/lib/api.ts";
import { summarizedChannel } from "../src/lib/summaryRules.ts";
import { installPage } from "./support/dom.ts";
import { parseMarkup } from "./support/markup.ts";
import type { MarkupNode } from "./support/markup.ts";
import { renderComponent, sharedModule } from "./support/render.ts";

type Store = typeof import("../src/lib/store.ts");
type Outdated = typeof import("../src/lib/outdated.ts");
type Steady = typeof import("../src/lib/steady.ts");

const VIEWER = "1";
const PREVIEW: InstallPreview = {
  id: "5",
  name: "Carnet",
  description: "Des notes",
  icon_url: null,
  verified: false,
  bot: { id: "90", username: "carnet", display_name: "Carnet", avatar_url: null, bot: true } as never,
  guilds: [{ id: "7", name: "Atelier", icon_url: null } as never],
  integration_types: ["guild_install"],
};
const INVITE = { code: "abc", guild_id: "7", guild_name: "Atelier", member_count: 3, online_count: 1, inviter_name: null };

let store: Store;
let steady: Steady;

before(async () => {
  installPage("https://rcord.test/bot-invite/5?permissions=2048");
  Object.defineProperty(globalThis, "navigator", { configurable: true, writable: true, value: { onLine: true, userAgent: "", language: "fr", languages: ["fr"], platform: "" } });
  store = await sharedModule<Store>("lib/store");
  steady = await sharedModule<Steady>("lib/steady");
  store.app.update((state) => ({ ...state, user: { id: VIEWER, username: "nora", display_name: "Nora", avatar_url: null } }) as never);
  store.inviteLanding.set({ code: "abc", stage: "card", error: null } as never);
});

const shut = (node: MarkupNode): boolean => node.attributes.has("disabled");
const source = (path: string): string => readFileSync(new URL(`../src/${path}`, import.meta.url), "utf8");

test("the buttons of an invitation wait a second and say why to a screen reader", async () => {
  for (const [preview, button] of [
    [INVITE, "invite-landing-accept"],
    [{ ...INVITE, applications: true }, "invite-landing-apply"],
  ] as const) {
    const view = { status: "ready", preview };
    const early = parseMarkup(await renderComponent("InviteLanding", {}, { view }));
    assert.equal(shut(early.one(button)), true, button);
    assert.equal(early.one(button).attributes.get("aria-describedby"), "invite-landing-wait");
    assert.ok(early.words().includes(steady.STEADY_REASON));
    const late = parseMarkup(await renderComponent("InviteLanding", {}, { view, steady: true }));
    assert.equal(shut(late.one(button)), false, button);
    assert.ok(!late.words().includes(steady.STEADY_REASON));
  }
});

test("every agreement says why its button is not ready yet", () => {
  for (const [screen, id] of [
    ["OAuth2AuthorizeView", "oauth-wait"],
    ["BotInvite", "bot-invite-wait"],
    ["PersonalInstall", "personal-wait-"],
    ["EmbeddedActivityFrame", "activity-consent-wait"],
    ["InviteLanding", "invite-landing-wait"],
  ]) {
    const text = source(`components/${screen}.svelte`);
    assert.match(text, new RegExp(`aria-describedby=[{"\`]+${id}`), screen);
    assert.match(text, new RegExp(`id=[{"\`]+${id}[^>]*>\\{steady \\? "" : STEADY_REASON\\}`), screen);
  }
});

test("adding a robot sends what the screen showed, with its mark", async () => {
  const page = parseMarkup(await renderComponent("BotInvite", { onclose: () => undefined }, { preview: PREVIEW, steady: true }));
  assert.match(page.one("bot-invite-unverified").words(), /Non vérifiée/);
  assert.equal(shut(page.one("bot-invite-authorize")), false);
  const seen = parseMarkup(await renderComponent("BotInvite", { onclose: () => undefined }, { preview: { ...PREVIEW, verified: true } }));
  assert.match(seen.one("bot-invite-verified").words(), /Vérifiée par l'administration/);
  const sent: unknown[] = [];
  const direct = globalThis.fetch;
  globalThis.fetch = (async (_url: string, init: { body?: string }) => {
    sent.push(JSON.parse(String(init.body)));
    return new Response("{}", { status: 200, headers: { "content-type": "application/json" } });
  }) as never;
  try {
    const { installApplication } = await sharedModule<typeof import("../src/lib/botsApi.ts")>("lib/botsApi");
    await installApplication("5", "7", 2048, PREVIEW);
    await installApplication("5", "7", 2048, { ...PREVIEW, verified: undefined });
  } finally {
    globalThis.fetch = direct;
  }
  assert.deepEqual(sent, [
    { guild_id: "7", permissions: 2048, shown: { name: "Carnet", icon_url: null, verified: false } },
    { guild_id: "7", permissions: 2048 },
  ]);
});

test("an answer to a button names the gesture and never the technical identifier", async () => {
  const caption = async (interaction: Record<string, unknown>): Promise<string> =>
    (await renderComponent("InteractionCaption", { message: { app: { interaction: { id: "8", user_id: VIEWER, ...interaction } } } }))
      .replace(/<!--.*?-->|<[^>]+>/g, "")
      .replace(/\s+/g, " ")
      .trim();
  assert.equal(await caption({ name: "menu:part", control: "button" }), "Nora a utilisé un bouton");
  assert.equal(await caption({ name: "menu", control: "menu" }), "Nora a utilisé un menu");
  assert.equal(await caption({ name: "avis", control: "form" }), "Nora a utilisé un formulaire");
  assert.equal(await caption({ name: "menu:part" }), "Nora a utilisé un bouton ou un menu");
  assert.equal(await caption({ name: "role-menu creer" }), "Nora a utilisé /role-menu creer");
  assert.equal(await caption({ name: "Citer !", context_menu: true }), "Nora a utilisé Citer !");
  assert.equal(await caption({ name: "note", personal: true, control: "button" }), "Utilisé par Nora : un bouton");
});

test("the icon of the recent topics leaves an adult room that is not summarized", () => {
  const room = (nsfw: boolean, adult_summaries?: boolean): Channel => ({ id: "10", guild_id: "1", name: "général", kind: "text", parent_id: null, position: 0, nsfw, adult_summaries });
  const guild = (summaries_enabled: boolean): Guild[] => [{ id: "1", name: "Atelier", owner_id: "5", summaries_enabled }];
  assert.equal(summarizedChannel(room(true), guild(true)), false);
  assert.equal(summarizedChannel(room(true, true), guild(true)), true);
  assert.equal(summarizedChannel(room(true, true), guild(false)), false);
  assert.equal(summarizedChannel(room(false), guild(true)), true);
});

test("a page says it is out of date only when the server serves another one", async () => {
  const page = await sharedModule<Outdated>("lib/outdated");
  const html = (entry: string): string => `<head><script type="module" crossorigin src="${entry}"></script></head>`;
  assert.equal(page.entryOf(html("/assets/index-b.js")), "/assets/index-b.js");
  assert.equal(page.entryOf("<p>404</p>"), null);
  const shown = globalThis.document as unknown as { querySelector: unknown };
  const [asked, direct] = [shown.querySelector, globalThis.fetch];
  shown.querySelector = () => ({ getAttribute: () => "/assets/index-a.js" });
  let late = false;
  const stop = page.outdated.subscribe((value) => (late = value));
  try {
    for (const [reply, expected] of [
      [() => Promise.reject(new TypeError("offline")), false],
      [() => Promise.resolve(new Response("", { status: 502 })), false],
      [() => Promise.resolve(new Response("<p>maintenance</p>")), false],
      [() => Promise.resolve(new Response(html("/assets/index-a.js"))), false],
      [() => Promise.resolve(new Response(html("/assets/index-b.js"))), true],
    ] as const) {
      globalThis.fetch = reply as never;
      page.lookForNewVersion();
      await new Promise((done) => setTimeout(done, 5));
      assert.equal(late, expected);
    }
  } finally {
    stop();
    shown.querySelector = asked;
    globalThis.fetch = direct;
  }
  const banner = source("components/ConnectionBanner.svelte");
  assert.match(banner, /data-testid="outdated-reload" onclick=\{\(\) => window\.location\.reload\(\)\}/);
  const shell = source("components/SettingsShell.svelte");
  assert.match(shell, /\{#if \$outdated\}[\s\S]*?data-testid="settings-outdated"[\s\S]*?window\.location\.reload\(\)[\s\S]*?\{\/if\}/, "the settings cover the banner, so they say it too");
  assert.equal([...source("lib/outdated.ts").matchAll(/reload\(/g)].length, 0, "a page never reloads by itself");
});
