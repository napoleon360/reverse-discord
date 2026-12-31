import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { before, mock, test } from "node:test";
import type { AuthorizationPreview, OauthScope } from "../src/lib/oauth.ts";
import { installPage } from "./support/dom.ts";
import { parseMarkup } from "./support/markup.ts";
import type { MarkupNode } from "./support/markup.ts";
import { renderComponent, sharedModule } from "./support/render.ts";

type Store = typeof import("../src/lib/store.ts");
type Oauth = typeof import("../src/lib/oauth.ts");

const nothing = (): void => undefined;
const RETURN = "https://site.example/retour";
const SEARCH = `?client_id=5&redirect_uri=${encodeURIComponent(RETURN)}&response_type=code&scope=identify%20email%20guilds%20guilds.members.read&state=a%20b%2B%26`;
const PREVIEW: AuthorizationPreview = {
  account_id: "1",
  application_id: "5",
  name: "Tableau",
  description: "Un site",
  icon_url: null,
  verified: false,
  scopes: ["identify", "email", "guilds", "guilds.members.read"],
  returns_to: { uri: RETURN, host: "site.example", local: false },
  email: "nora@example.org",
  sheltered: false,
};

let oauth: Oauth;

function source(path: string): string {
  return readFileSync(new URL(path, import.meta.url), "utf8");
}

before(async () => {
  installPage(`https://rcord.test/oauth2/authorize${SEARCH}`);
  Object.defineProperty(globalThis, "navigator", { configurable: true, writable: true, value: { onLine: true, userAgent: "", language: "fr", languages: ["fr"], platform: "" } });
  oauth = await sharedModule<Oauth>("lib/oauth");
  const { app } = await sharedModule<Store>("lib/store");
  app.update((state) => ({ ...state, user: { id: "1", username: "nora", display_name: "Nora", avatar_url: null } }) as never);
});

async function consent(state: Record<string, unknown>): Promise<MarkupNode> {
  return parseMarkup(await renderComponent("OAuth2AuthorizeView", { onclose: nothing }, state));
}

function off(node: MarkupNode): boolean {
  return node.getAttribute("disabled") !== null;
}

test("the request is read as the site wrote it, and a doubled, unknown or oversized value is never guessed", () => {
  const read = oauth.readRequest(SEARCH);
  assert.deepEqual(read, {
    query: { client_id: "5", scope: "identify email guilds guilds.members.read", redirect_uri: RETURN, response_type: "code" },
    state: "a b+&",
    guildId: null,
    onlyThatGuild: false,
    permissions: 0,
  });
  assert.equal(oauth.readRequest("?client_id=5&scope=bot&permissions=8195&guild_id=7")?.permissions, 8195);
  assert.equal(oauth.readRequest("?client_id=5&scope=bot&permissions=2147485696")?.permissions, 2048, "a permission that rcord cannot name is never sent");
  assert.equal(oauth.readRequest(`?client_id=5&scope=bot&permissions=${2n ** 64n - 1n}`)?.permissions, 2 ** 25 - 1);
  assert.equal(oauth.readRequest("?client_id=5&scope=bot&guild_id=7")?.guildId, "7");
  assert.equal(oauth.readRequest("?client_id=5&scope=bot&guild_id=7&disable_guild_select=true")?.onlyThatGuild, true);
  assert.equal(oauth.readRequest("?client_id=5&scope=bot&disable_guild_select=true")?.onlyThatGuild, false);
  assert.equal(oauth.readRequest(`?client_id=5&state=${"é".repeat(1024)}`)?.state?.length, 1024);
  for (const refused of ["", "?client_id=abc", "?client_id=5&client_id=6", `${SEARCH}&redirect_uri=x`, `${SEARCH}&state=2`, `?client_id=5&state=${"a".repeat(1025)}`, "?client_id=5&state=a%0Ab"]) {
    assert.equal(oauth.readRequest(refused), null, refused);
  }
});

test("the screen names the account, the site, the exact address, each right and what stays closed, before any click", async () => {
  const early = await consent({ preview: PREVIEW });
  assert.ok(off(early.one("oauth-accept")) && !off(early.one("oauth-refuse")), "a click meant for something else grants nothing");
  const page = await consent({ preview: PREVIEW, shareEmail: true, shareGuilds: true, steady: true });
  assert.match(page.one("oauth-account").words(), /Nora\s*@nora/);
  assert.equal(page.one("oauth-host").words(), "site.example");
  assert.equal(page.one("oauth-address").words(), RETURN);
  assert.match(page.one("oauth-unverified").words(), /Non vérifiée/);
  assert.equal(page.one("oauth-email").words(), "nora@example.org");
  assert.equal(page.one("oauth-email").getAttribute("data-rcord-sensitive"), "personal", "hidden for a streamer");
  for (const box of ["oauth-share-email", "oauth-share-guilds"]) {
    assert.equal(page.one(box).getAttribute("aria-checked"), "true");
    assert.equal(off(page.one(box)), false);
  }
  const never = page.one("oauth-never").words();
  for (const said of [/messages en votre nom, privés compris/, /conversations secrètes/, /mot de passe/, /administration/]) {
    assert.match(never, said);
  }
  assert.ok(!off(page.one("oauth-accept")) && !off(page.one("oauth-refuse")));
  const local = await consent({ preview: { ...PREVIEW, returns_to: { uri: "http://127.0.0.1:5000/r", host: "127.0.0.1", local: true } } });
  assert.equal(local.one("oauth-host").words(), "une application sur cet appareil");
});

test("a protected account sees both boxes empty and locked, with the reason for that person alone", async () => {
  const page = await consent({ preview: { ...PREVIEW, email: undefined, sheltered: true } });
  for (const box of ["oauth-share-email", "oauth-share-guilds"]) {
    assert.equal(page.one(box).getAttribute("aria-checked"), "false");
    assert.equal(off(page.one(box)), true);
  }
  assert.match(page.one("oauth-sheltered").words(), /compte est protégé/);
  const unproven = await consent({ preview: { ...PREVIEW, email: undefined }, shareGuilds: true });
  assert.equal(off(unproven.one("oauth-share-email")), true);
  assert.equal(off(unproven.one("oauth-share-guilds")), false);
  assert.match(unproven.one("oauth-no-email").words(), /rien ne sera partagé/);
});

test("a request that cannot be honoured says so in rcord, and offers no agreement", async () => {
  const refused = await consent({ refused: "Cette application n'existe pas ou n'existe plus." });
  assert.match(refused.words(), /rcord n'a rien envoyé au site/);
  assert.equal(refused.all('[data-testid="oauth-accept"]').length, 0);
  const faulty = await consent({ preview: { ...PREVIEW, fault: "invalid_scope" } });
  assert.match(faulty.one("oauth-fault").words(), /un droit que rcord ne donne pas/);
  assert.equal(faulty.all('[data-testid="oauth-accept"]').length, 0);
  assert.equal(faulty.one("oauth-return").words(), "Retourner sur le site");
});

test("a robot is added to a chosen server with permissions that can be unticked, and nothing without a server", async () => {
  const scopes: OauthScope[] = ["bot", "applications.commands"];
  const preview = { ...PREVIEW, scopes, returns_to: undefined, email: undefined };
  const guilds = [{ id: "7", name: "Atelier" }, { id: "8", name: "Pris", installed: true }];
  const address = window.location;
  Object.defineProperty(window, "location", { configurable: true, writable: true, value: { ...address, search: "?client_id=5&scope=bot&permissions=2048" } });
  const page = await consent({ preview, steady: true, robot: { id: "5", name: "Tableau", guilds, reads_messages: true } });
  Object.defineProperty(window, "location", { configurable: true, writable: true, value: address });
  assert.equal(off(page.one("oauth-accept")), false);
  assert.match(page.one("oauth-permissions").words(), /Administrateur/);
  assert.match(page.one("oauth-robot-reading").words(), /tous les messages/);
  assert.equal(page.all('[data-testid="oauth-identify"]').length, 0);
  const none = await consent({ preview, steady: true, robot: { id: "5", name: "Tableau", guilds: [guilds[1]] } });
  assert.equal(off(none.one("oauth-accept")), true);
  assert.match(none.one("oauth-no-guild").words(), /Aucun serveur possible/);
  const both = await consent({ preview: { ...preview, scopes: ["identify", "bot"] }, steady: true, robot: { id: "5", name: "Tableau", guilds: [guilds[1]] } });
  assert.equal(off(both.one("oauth-accept")), false, "a robot that is already there does not prevent the person from signing in");
  assert.match(both.one("oauth-robot-there").words(), /permissions ne changent pas/);
  assert.equal(both.all('[data-testid="oauth-permissions"]').length, 0);
  assert.match(source("../src/components/OAuth2AuthorizeView.svelte"), /permissions: accepted && asksRobot && !alreadyThere \? permissions : null/, "permissions that were not shown are never sent");
});

test("the screen keeps nothing on the device, always waits for a click and leaves only to the address given by rcord", () => {
  const screen = source("../src/components/OAuth2AuthorizeView.svelte");
  const kept = [screen, source("../src/lib/oauth.ts"), source("../src/lib/oauthApi.ts")].join("\n");
  assert.doesNotMatch(kept, /localStorage|sessionStorage|indexedDB|document\.cookie|console\./);
  assert.deepEqual([...screen.matchAll(/window\.location\.\w+\(([^)]*)\)/g)].map(([, to]) => to), ["outcome.location"]);
  assert.deepEqual([...screen.matchAll(/void answer\((true|false)\)/g)].map(([, yes]) => yes), ["false", "false", "true"]);
  assert.match(screen, /answerSignIn\(asking, preview, /);
  assert.match(source("../src/lib/oauthApi.ts"), /shown: \{ name: shown\.name, icon_url: shown\.icon_url, verified: shown\.verified \}/);
  assert.match(screen, /\(!same \|\| shareEmail\)[\s\S]*\(!same \|\| shareGuilds\)/, "a right that was unticked stays unticked when the request is read again");
  assert.match(screen, /picked = same && bot\?\.guilds\.some\(/, "the server that was chosen stays chosen");
  for (const agreement of [screen, source("../src/components/BotInvite.svelte"), source("../src/components/EmbeddedActivityFrame.svelte")]) {
    assert.match(agreement, /whenSteady\(\(ready\) => \(steady = ready\)\)/);
    assert.match(agreement, /disabled=\{!steady( \|\||\})/);
  }
  const shell = source("../src/App.svelte");
  assert.match(shell, /\{#if signInRequest && !signedOut\}\s+\{#await import\("\.\/components\/OAuth2AuthorizeView\.svelte"\) then loaded\}/);
});

test("an agreement waits until the page has been in front, alone and untouched for a second", async (context) => {
  const { STEADY_MS, whenSteady } = await sharedModule<typeof import("../src/lib/steady.ts")>("lib/steady");
  mock.timers.enable({ apis: ["setTimeout"] });
  context.after(() => mock.timers.reset());
  const page = document as unknown as EventTarget & { hasFocus: () => boolean; visibilityState: string };
  let focused = true;
  page.hasFocus = () => focused;
  let steady = false;
  const tell = (target: EventTarget, name: string): boolean => target.dispatchEvent(new Event(name));
  const stop = whenSteady((ready) => (steady = ready));
  mock.timers.tick(STEADY_MS - 1);
  assert.equal(steady, false, "the screen has just appeared");
  tell(window, "pointerdown");
  mock.timers.tick(STEADY_MS - 1);
  assert.equal(steady, false, "clicks that follow each other never reach the button");
  mock.timers.tick(1);
  assert.equal(steady, true);
  tell(window, "pointerdown");
  assert.equal(steady, true, "the click of the person counts");
  focused = false;
  tell(window, "blur");
  mock.timers.tick(STEADY_MS * 5);
  assert.equal(steady, false, "another window is in front");
  focused = true;
  tell(window, "focus");
  assert.equal(steady, false, "that window has just closed under the pointer");
  mock.timers.tick(STEADY_MS);
  assert.equal(steady, true);
  page.visibilityState = "hidden";
  tell(page, "visibilitychange");
  mock.timers.tick(STEADY_MS * 5);
  assert.equal(steady, false, "the tab is not shown");
  page.visibilityState = "visible";
  focused = false;
  tell(page, "visibilitychange");
  mock.timers.tick(STEADY_MS * 5);
  assert.equal(steady, false);
  tell(window, "pointerdown");
  mock.timers.tick(STEADY_MS);
  assert.equal(steady, true, "a browser that never says it has the focus is not locked out");
  stop();
  tell(window, "blur");
  assert.equal(steady, true, "nothing listens any more");
});

test("the link of the portal carries the rights that go together and never an address the site has not saved", () => {
  assert.deepEqual(oauth.neededScopes(["guilds"]), ["identify", "guilds"]);
  assert.deepEqual(oauth.neededScopes(["applications.commands"]), ["applications.commands"], "without a robot the application is installed for the person");
  assert.deepEqual(oauth.neededScopes(["applications.commands", "bot"]), ["bot", "applications.commands"]);
  const link = oauth.authorizeLink("https://rcord.test/", { clientId: "5", redirectUri: RETURN, scopes: ["email", "bot"], permissions: 8, publicClient: true });
  const read = new URL(link);
  assert.equal(read.origin + read.pathname, "https://rcord.test/oauth2/authorize");
  assert.equal(read.searchParams.get("scope"), "identify email bot");
  assert.equal(read.searchParams.get("redirect_uri"), RETURN);
  assert.equal(read.searchParams.get("code_challenge_method"), "S256");
  assert.equal(read.searchParams.get("permissions"), "8");
  assert.ok(oauth.readRequest(read.search) !== null);
  const robot = new URL(oauth.authorizeLink("https://rcord.test", { clientId: "5", redirectUri: null, scopes: ["bot"], permissions: 8, publicClient: false }));
  assert.deepEqual([...robot.searchParams.keys()], ["client_id", "scope", "permissions"]);
});

test("a return address is refused with its reason before it reaches the server", () => {
  for (const good of [RETURN, `${RETURN}?a=1`, "http://127.0.0.1/r", "http://[::1]/r", "http://localhost/r", "https://xn--caf-dma.example/"]) {
    assert.equal(oauth.redirectProblem(good), null, good);
  }
  for (const [bad, why] of [
    ["site.example", /adresse complète/],
    ["https://site.example/#a", /« # »/],
    ["https://moi:mdp@site.example/", /ni nom ni mot de passe/],
    ["http://site.example/", /https:\/\//],
    ["monapp://retour", /https:\/\//],
    ["https://site.example", /https:\/\/site\.example\/$/],
    ["https://café.example/", /https:\/\/xn--caf-dma\.example\/$/],
    [`https://site.example/${"a".repeat(512)}`, /512/],
  ] as const) {
    assert.match(oauth.redirectProblem(bad) ?? "", why, bad);
  }
});

test("the authorised applications show their rights and their last use, and ask before they lose the access", async () => {
  const app = { application_id: "5", name: "Tableau", icon_url: null, verified: true, scopes: ["identify", "guilds"], created_at: 1_700_000_000 };
  const page = parseMarkup(await renderComponent("settings/AuthorizedApps", {}, { apps: [app] }));
  const shown = page.one("authorized-app-5").words();
  assert.match(shown, /Tableau[\s\S]*Vérifiée[\s\S]*jamais utilisée[\s\S]*Voir la liste de vos serveurs/);
  const asked = parseMarkup(await renderComponent("settings/AuthorizedApps", {}, { apps: [app], confirming: "5" }));
  assert.match(asked.one("authorized-app-confirm").words(), /perdra l'accès à votre compte aussitôt/);
  const empty = parseMarkup(await renderComponent("settings/AuthorizedApps", {}, { apps: [] }));
  assert.match(empty.one("connections-apps-empty").words(), /Aucune application n'a accès/);
});
