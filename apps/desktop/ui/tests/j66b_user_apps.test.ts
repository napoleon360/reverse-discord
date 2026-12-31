import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { before, test } from "node:test";
import { get } from "svelte/store";
import type { AvailableCommand, InstallPreview } from "../src/lib/appTypes.ts";
import { installPage } from "./support/dom.ts";
import { parseMarkup } from "./support/markup.ts";
import type { MarkupNode } from "./support/markup.ts";
import { renderComponent, sharedModule } from "./support/render.ts";

type Store = typeof import("../src/lib/store.ts");
type Oauth = typeof import("../src/lib/oauth.ts");
type Kit = typeof import("../src/lib/botKit.ts");
type Personal = typeof import("../src/lib/personalApps.ts");
type Api = typeof import("../src/lib/api.ts");
type Shared = typeof import("../src/lib/sharedActions.ts");

const nothing = (): void => undefined;
const LAUNCHER = "2";
const VIEWER = "1";
const ROBOT = "90";
const PREVIEW: InstallPreview = {
  id: "5",
  name: "Carnet",
  description: "Des notes",
  icon_url: null,
  bot: { id: ROBOT, username: "carnet", display_name: "Carnet", avatar_url: null, bot: true } as never,
  guilds: [],
  integration_types: ["user_install"],
  personal: { account_id: VIEWER, verified: false },
};

let store: Store;
let oauth: Oauth;
let kit: Kit;
let personal: Personal;
let api: Api;
let shared: Shared;

before(async () => {
  installPage("https://rcord.test/oauth2/authorize?client_id=5&scope=applications.commands");
  Object.defineProperty(globalThis, "navigator", { configurable: true, writable: true, value: { onLine: true, userAgent: "", language: "fr", languages: ["fr"], platform: "" } });
  store = await sharedModule<Store>("lib/store");
  oauth = await sharedModule<Oauth>("lib/oauth");
  kit = await sharedModule<Kit>("lib/botKit");
  personal = await sharedModule<Personal>("lib/personalApps");
  api = await sharedModule<Api>("lib/api");
  shared = await sharedModule<Shared>("lib/sharedActions");
  store.app.update((state) => ({ ...state, user: { id: VIEWER, username: "nora", display_name: "Nora", avatar_url: null } }) as never);
});

function command(id: string, name: string, own: boolean): AvailableCommand {
  return { id, name, application_id: "5", application_name: "Carnet", description: "", ...(own ? { personal: true } : {}) };
}

function answer(launcher: string | null): { id: string; channel_id: string; author_id: string; app: Record<string, unknown> } {
  return {
    id: "700",
    channel_id: "30",
    author_id: ROBOT,
    app: {
      interaction: { id: "8", name: "note", user_id: launcher ?? LAUNCHER, ...(launcher === null ? {} : { personal: true }) },
      components: [
        {
          components: [
            { type: "button", style: "primary", label: "Suite", custom_id: "suite" },
            { type: "button", style: "link", label: "Site", url: "https://site.example/" },
          ],
        },
      ],
    },
  };
}

function shut(node: MarkupNode): boolean {
  return node.getAttribute("disabled") !== null;
}

test("the command that was picked runs, even when the server and an own application share its name", () => {
  const listed = [command("10", "note", false), command("11", "note", true)];
  assert.equal(kit.findCommand(listed, "/note bonjour")?.id, "10", "the server comes first");
  assert.equal(kit.findCommand(listed, "/note bonjour", "11")?.id, "11");
  assert.equal(kit.findCommand(listed, "/note bonjour", "99")?.id, "10");
  assert.equal(kit.findCommand(listed, "/autre", "11"), null, "a pick says nothing about another word");
});

test("the answer of an application is folded with the person who ran it, ignored or blocked, and with its robot", () => {
  const state = (changes: Record<string, unknown>): never => ({ ignoredUsers: [], relationships: [], ...changes }) as never;
  const own = answer(LAUNCHER) as never;
  const served = answer(null) as never;
  assert.equal(store.launcherOf(own), LAUNCHER);
  assert.equal(store.launcherOf(served), null, "a command of the server has no launcher to answer for it");
  assert.equal(store.hushed(state({}), own), false);
  assert.equal(store.hushed(state({ ignoredUsers: [LAUNCHER] }), own), true);
  assert.equal(store.hushed(state({ ignoredUsers: [ROBOT] }), own), true);
  assert.equal(store.hushed(state({ relationships: [{ kind: "blocked", user: { id: LAUNCHER } }] }), own), true);
  assert.equal(store.hushed(state({ relationships: [{ kind: "blocked", user: { id: ROBOT } }] }), own), true);
  assert.equal(store.hushed(state({ relationships: [{ kind: "friend", user: { id: LAUNCHER } }] }), own), false);
  assert.equal(store.hushed(state({ ignoredUsers: [LAUNCHER] }), served), false);
});

test("an application that borrows the name of a person is still said to be one, everywhere it is read", async () => {
  const known = { id: ROBOT, username: "carnet", display_name: "Alice", avatar_url: null, bot: true };
  const person = { id: LAUNCHER, username: "alice", display_name: "Alice", avatar_url: null };
  const own = answer(LAUNCHER) as never;
  const state = (directory: Record<string, unknown>): never => ({ ...get(store.app), directory }) as never;
  const both = state({ [ROBOT]: known, [LAUNCHER]: person });
  assert.equal(store.authorBadge(state({}), own), "APP", "even before the robot is known");
  assert.equal(store.authorBadge(both, { author_id: ROBOT }), "APP");
  assert.equal(store.authorBadge(both, { author_id: LAUNCHER }), null);
  assert.equal(store.authorBadge(both, { author_id: LAUNCHER, app: { webhook_id: "4" } } as never), "WEBHOOK");
  assert.equal(store.writerName(both, own), "Alice (application), utilisée par Alice");
  assert.equal(store.writerName(state({ [LAUNCHER]: person }), own), "Application, utilisée par Alice");
  assert.equal(store.writerName(both, { author_id: LAUNCHER }), "Alice");
  const reminder = (author: string): never => ({ id: "1", message_id: "2", dm_id: "3", remind_at: 0, fired: true, created_at: 0, preview: { author_id: author, excerpt: "à ce soir" } }) as never;
  assert.equal(store.reminderSummary(both, reminder(ROBOT)), "Alice (application) : à ce soir");
  assert.equal(store.reminderSummary(both, reminder(LAUNCHER)), "Alice : à ce soir");

  const context = { users: new Map(), roles: new Map(), channels: new Map(), everyone: false, selfId: null, selfRoleIds: new Set() };
  const forwarded = { kind: "dm", channel_id: "3", message_id: "2", author_id: ROBOT, author_name: "Alice", content: "à ce soir", attachment_count: 0 };
  const shown = async (reply: string | null, relayed: boolean): Promise<MarkupNode> =>
    parseMarkup(
      await renderComponent("RichMessage", {
        id: "700",
        content: "",
        authorName: "Bob",
        context,
        reply: { author: "Alice", content: "à ce soir", badge: reply },
        forwarded: relayed ? { ...forwarded, author_bot: true } : forwarded,
      }),
    );
  const marked = await shown("APP", true);
  assert.equal(marked.one("reply-badge").words(), "APP");
  assert.equal(marked.one("forward-badge").words(), "APP");
  const plain = await shown(null, false);
  assert.equal(plain.all('[data-testid="reply-badge"]').length + plain.all('[data-testid="forward-badge"]').length, 0);
  for (const name of ["DmConversation", "GuildMessage", "DmSearchResults", "SavedMessages", "InboxPopover", "ReplyBanner", "ForwardMessageModal", "ReminderModal"]) {
    const source = readFileSync(new URL(`../src/components/${name}.svelte`, import.meta.url), "utf8");
    assert.ok(source.includes("authorBadge($app, "), name);
  }
});

test("a moderator can ban the robot of a personal application, which is not a member", () => {
  const guild = { id: "20", name: "Maison", owner_id: VIEWER };
  const state = (directory: Record<string, unknown>, owner = VIEWER): never =>
    ({ ...get(store.app), user: { id: VIEWER, username: "nora" }, mode: "guild", activeGuildId: "20", guilds: [{ ...guild, owner_id: owner }], members: [], roles: [], directory }) as never;
  const robot = { [ROBOT]: { id: ROBOT, username: "carnet", bot: true } };
  assert.deepEqual(shared.memberModerationRights(state(robot), ROBOT), { kick: false, ban: true, timeout: false, untimeout: false });
  assert.equal(shared.memberModerationRights(state(robot, "3"), ROBOT).ban, false, "the permission is still needed");
  assert.equal(shared.memberModerationRights({ ...(state(robot) as object), mode: "home" } as never, ROBOT).ban, false, "a private message bans nobody from the last server");
  assert.equal(shared.memberModerationRights(state({ [ROBOT]: { id: ROBOT, username: "parti" } }), ROBOT).ban, false, "a person who left is not offered here");
});

test("others read the buttons of an answer but only the person who ran the command can press them", async () => {
  const theirs = parseMarkup(await renderComponent("AppMessageParts", { message: answer(LAUNCHER) }));
  assert.equal(theirs.all('[data-testid="interaction-caption"]').length, 0, "the caption stands above the text, once");
  const above = parseMarkup(await renderComponent("InteractionCaption", { message: answer(LAUNCHER) }));
  assert.match(above.one("interaction-caption").words(), /^Utilisé par .*Utilisateur 2 \/note$/);
  assert.equal(shut(theirs.one("component-button-suite")), true);
  assert.equal(theirs.all('[data-testid="component-link"]').length, 1, "a link stays a link");
  assert.match(theirs.one("components-reserved").words(), /Seule la personne qui a lancé la commande/);
  const mine = parseMarkup(await renderComponent("AppMessageParts", { message: answer(VIEWER) }));
  assert.equal(shut(mine.one("component-button-suite")), false);
  assert.equal(mine.all('[data-testid="components-reserved"]').length, 0);
  const served = parseMarkup(await renderComponent("AppMessageParts", { message: answer(null) }));
  assert.match(served.one("interaction-caption").words(), /a utilisé .*\/note$/);
  assert.doesNotMatch(served.one("interaction-caption").words(), /Utilisé par/);
  assert.equal(shut(served.one("component-button-suite")), false);
});

test("the person learns why their answer was not published, with the rule but never the words of the server", () => {
  assert.equal(personal.refusedAnswer({}), null);
  const blocked = personal.refusedAnswer({ interaction_id: "8", reason: "automod", detail: 'message blocked by automod rule "Insultes"' });
  assert.deepEqual(blocked, { interactionId: "8", text: "AutoMod a bloqué cette réponse. Règle : « Insultes »." });
  for (const reason of ["permissions", "timed_out", "slowmode", "participation", "conversation", "files", "demain", undefined]) {
    const told = personal.refusedAnswer({ interaction_id: "8", reason });
    assert.match(told?.text ?? "", /^[A-ZÀ-Ÿ].+\.$/, String(reason));
  }
});

test("the install screen says what leaves, waits for a quiet second, and says so once it is done", async () => {
  const props = { preview: PREVIEW, onread: nothing, ongone: nothing };
  const early = parseMarkup(await renderComponent("PersonalInstall", props));
  assert.equal(shut(early.one("personal-install-accept")), true, "a click meant for something else installs nothing");
  for (const line of [...personal.RECEIVED, personal.NEVER_RECEIVED]) {
    assert.ok(early.words().includes(line), line);
  }
  const steady = parseMarkup(await renderComponent("PersonalInstall", props, { steady: true }));
  assert.equal(shut(steady.one("personal-install-accept")), false);
  const done = parseMarkup(await renderComponent("PersonalInstall", { ...props, preview: { ...PREVIEW, personal: { account_id: VIEWER, verified: false, installed: true } } }));
  assert.equal(done.all('[data-testid="personal-install-accept"]').length, 0);
  assert.match(done.one("personal-installed").words(), /Connexions & Applications autorisées/);
});

test("each refusal of an installation has its own words", () => {
  const refused = (code: number, status = 403): string => personal.installRefusal(new api.ApiError(status, code, "english")).kind;
  assert.deepEqual([refused(40183), refused(40194), refused(40197), refused(40198), refused(40004, 404)], ["changed", "account", "gone", "other", "gone"]);
  assert.match(personal.installRefusal(new api.ApiError(403, 40198, "english")).text, /50 applications/);
  assert.match(personal.installRefusal(new TypeError("offline")).text, /connexion/);
});

test("a site that asks for the commands alone installs the application for the person, without a server", async () => {
  const link = new URL(oauth.authorizeLink("https://rcord.test", { clientId: "5", redirectUri: null, scopes: ["applications.commands"], permissions: 8, publicClient: false }));
  assert.deepEqual([...link.searchParams.entries()], [["client_id", "5"], ["scope", "applications.commands"]]);
  const preview = { account_id: VIEWER, application_id: "5", name: "Carnet", description: "", icon_url: null, verified: false, scopes: ["applications.commands"], sheltered: false, personal: { account_id: VIEWER, verified: false } };
  const page = parseMarkup(await renderComponent("OAuth2AuthorizeView", { onclose: nothing }, { preview, steady: true }));
  const block = page.one("oauth-personal").words();
  assert.ok(personal.RECEIVED.every((line) => block.includes(line)) && block.includes(personal.NEVER_RECEIVED));
  assert.equal(shut(page.one("oauth-accept")), false);
  assert.equal(page.all('[data-testid="oauth-guild"]').length, 0);
  const after = parseMarkup(await renderComponent("OAuth2AuthorizeView", { onclose: nothing }, { preview, carried: true }));
  assert.match(after.one("oauth-carried").words(), /installée pour vous/);
});

test("the last commands chosen come first in the menu, per account and only while they can run here", async () => {
  const { RECENT_KEPT, RECENT_SHOWN, recentAmong, recentCommands, rememberCommand } = await sharedModule<typeof import("../src/lib/recentCommands.ts")>("lib/recentCommands");
  const kept = new Map<string, string>();
  Object.defineProperty(globalThis, "localStorage", {
    configurable: true,
    value: { getItem: (key: string) => kept.get(key) ?? null, setItem: (key: string, value: string) => void kept.set(key, value) },
  });
  assert.deepEqual(recentCommands(VIEWER), []);
  for (const id of ["11", "12", "13", "11"]) {
    rememberCommand(VIEWER, id);
  }
  assert.deepEqual(recentCommands(VIEWER), ["11", "13", "12"]);
  assert.deepEqual(recentCommands(LAUNCHER), []);
  const here = [command("12", "note", true), command("14", "autre", false), command("11", "note", false)];
  assert.deepEqual(recentAmong(here, recentCommands(VIEWER)).map((entry) => entry.id), ["11", "12"]);
  for (let id = 20; id < 40; id += 1) {
    rememberCommand(VIEWER, String(id));
  }
  assert.equal(recentCommands(VIEWER).length, RECENT_KEPT);
  assert.equal(recentAmong(recentCommands(VIEWER).map((id) => ({ id })), recentCommands(VIEWER)).length, RECENT_SHOWN);
  for (const broken of ["{", "null", '{"a":1}', '["<b>", 4, null]']) {
    kept.set(`rcord.recentCommands.v1:${VIEWER}`, broken);
    assert.deepEqual(recentCommands(VIEWER), [], broken);
  }
});

test("the agreement promises nothing a personal application could belie", () => {
  const site = oauth.forbiddenTo(false);
  const own = oauth.forbiddenTo(true);
  assert.equal(site[0], "Lire ou envoyer des messages en votre nom, privés compris");
  assert.ok(!own.includes(site[0]));
  assert.deepEqual(own.slice(2), site.slice(1));
  assert.match(own[0], /que vous ne lui envoyez pas/);
  assert.match(own[1], /sans une commande de votre part/);
});
