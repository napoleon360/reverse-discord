import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import test from "node:test";
import { inspect } from "node:util";
import {
  BuilderError,
  CHANNEL_SCOPED_PERMISSIONS,
  ContextMenuCommandBuilder,
  Interaction,
  OAuthClient,
  OAuthError,
  Permissions,
  RcordBot,
  SlashCommandBuilder,
  commandProblem,
  pkcePair,
  sameSecret,
  validateCommands,
} from "../src/index.ts";
import type { CommandSpec, FetchLike, InteractionPayload } from "../src/index.ts";
import { runExample } from "./documented.ts";

const BASE = "http://127.0.0.1:9";
const REDIRECT = "http://127.0.0.1:8/retour";
const SECRET = "secret-client-de-test-0123456789";

type Sent = { method: string; url: string; headers: Record<string, string>; body: string };

function client(answer: FetchLike | null = null, secret: string | undefined = SECRET): OAuthClient {
  return new OAuthClient({
    baseUrl: BASE,
    clientId: "20",
    redirectUri: REDIRECT,
    ...(secret === undefined ? {} : { clientSecret: secret }),
    ...(answer === null ? {} : { fetch: answer }),
  });
}

function reply(status: number, body: unknown, headers: Record<string, string> = {}): Response {
  return new Response(JSON.stringify(body), { status, headers: { "content-type": "application/json", ...headers } });
}

class Instance {
  readonly sent: Sent[] = [];
  readonly alive = new Set<string>();
  #challenge = "";
  #round = 0;

  accept(url: string): string {
    const asked = new URL(url).searchParams;
    this.#challenge = asked.get("code_challenge") ?? "";
    assert.equal(asked.get("code_challenge_method"), "S256");
    return `${asked.get("redirect_uri")}?code=code-unique&state=${encodeURIComponent(asked.get("state") ?? "")}`;
  }

  fetch: FetchLike = async (url, init) => {
    const body = String(init?.body ?? "");
    const headers = init?.headers as Record<string, string>;
    this.sent.push({ method: init?.method ?? "GET", url, headers, body });
    const path = url.replace(`${BASE}/api/v1`, "");
    const fields = new URLSearchParams(body);
    if (path === "/oauth2/users/@me") {
      return reply(200, { id: "50", username: "alice", display_name: null, avatar_url: null, banner_url: null });
    }
    if (headers.Authorization !== `Basic ${Buffer.from(`20:${SECRET}`).toString("base64")}`) {
      return reply(401, { error: "invalid_client" });
    }
    if (path === "/oauth2/token/revoke") {
      this.alive.delete(fields.get("token") ?? "");
      return reply(200, {});
    }
    assert.equal(path, "/oauth2/token");
    const proof = createHash("sha256").update(fields.get("code_verifier") ?? "").digest("base64url");
    const good = fields.get("grant_type") === "refresh_token" ? this.alive.delete(fields.get("refresh_token") ?? "") : fields.get("code") === "code-unique" && proof === this.#challenge;
    if (!good) {
      return reply(400, { error: "invalid_grant", error_description: "refused" });
    }
    this.#round += 1;
    this.alive.add(`renouvellement-${this.#round}`);
    return reply(200, { token_type: "Bearer", access_token: `acces-${this.#round}`, refresh_token: `renouvellement-${this.#round}`, expires_in: 604_800, scope: "identify" });
  };
}

test("a PKCE pair follows RFC 7636 and only uses S256", async () => {
  const known = await pkcePair("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk");
  assert.deepEqual(known, { verifier: "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk", challenge: "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM", method: "S256" });
  const [first, second] = [await pkcePair(), await pkcePair()];
  assert.notEqual(first.verifier, second.verifier);
  assert.match(first.verifier, /^[A-Za-z0-9\-._~]{43,128}$/);
  await assert.rejects(pkcePair("trop-court"), BuilderError);
  assert.throws(
    () => client().authorizeUrl({ scopes: ["identify"], state: "s", codeChallenge: known.challenge, codeChallengeMethod: "plain" as "S256" }),
    /never plain/,
  );
});

test("the authorize address asks for what a sign in or an installation needs, and nothing by accident", async () => {
  const started = await client().start({ scopes: ["identify", "guilds", "identify"], guildId: "30", lockGuild: true });
  const asked = new URL(started.url);
  assert.equal(`${asked.origin}${asked.pathname}`, `${BASE}/oauth2/authorize`);
  assert.equal(asked.searchParams.get("scope"), "identify guilds");
  assert.equal(asked.searchParams.get("response_type"), "code");
  assert.equal(asked.searchParams.get("redirect_uri"), REDIRECT);
  assert.equal(asked.searchParams.get("state"), started.state);
  assert.equal(asked.searchParams.get("code_challenge"), createHash("sha256").update(started.codeVerifier).digest("base64url"));
  assert.equal(asked.searchParams.get("disable_guild_select"), "true");
  assert.ok(!started.url.includes(started.codeVerifier) && !started.url.includes(SECRET));
  const install = new URL(client().authorizeUrl({ scopes: ["applications.commands"] }));
  assert.deepEqual([...install.searchParams.keys()].sort(), ["client_id", "scope"]);
  assert.throws(() => client().authorizeUrl({ scopes: [] }), BuilderError);
  assert.throws(() => client().authorizeUrl({ scopes: ["messages.read" as "identify"], state: "s" }), /messages\.read/);
  assert.throws(() => client().authorizeUrl({ scopes: ["identify"] }), /state/);
  const open = new OAuthClient({ baseUrl: BASE, clientId: "20", redirectUri: REDIRECT });
  assert.equal(open.isPublic, true);
  assert.throws(() => open.authorizeUrl({ scopes: ["identify"], state: "s" }), /PKCE/);
  await assert.rejects(client().start({ scopes: ["applications.commands"] }), BuilderError);
  assert.throws(() => new OAuthClient({ baseUrl: "http://rcord.example.org", clientId: "20" }), /https/);
  assert.throws(() => new OAuthClient({ baseUrl: BASE, clientId: "20&scope=bot" }), BuilderError);
});

test("the answer of a sign in is read only when it belongs to the request", () => {
  const site = client();
  assert.equal(site.readCallback(`${REDIRECT}?code=abc&state=xyz`, "xyz"), "abc");
  assert.equal(site.readCallback("/retour?code=abc&state=xyz", "xyz"), "abc");
  for (const [address, expected] of [
    [`${REDIRECT}?code=abc&state=autre`, "xyz"],
    [`${REDIRECT}?code=abc`, "xyz"],
    [`${REDIRECT}?code=abc&state=`, ""],
  ] as const) {
    assert.throws(() => site.readCallback(address, expected), (error) => error instanceof OAuthError && error.error === "invalid_state");
  }
  assert.throws(() => site.readCallback(`${REDIRECT}?error=access_denied&state=xyz`, "xyz"), (error) => error instanceof OAuthError && error.error === "access_denied");
  assert.throws(() => site.readCallback(`${REDIRECT}?state=xyz`, "xyz"), OAuthError);
  assert.ok(sameSecret("abc", "abc") && !sameSecret("abc", "abd") && !sameSecret("abc", "ab") && !sameSecret("", "a") && !sameSecret("a", ""));
});

test("the documented sign in runs as written against an instance that checks the proof", async () => {
  const instance = new Instance();
  const original = globalThis.fetch;
  globalThis.fetch = ((input: string, init?: RequestInit) => instance.fetch(input, init)) as typeof globalThis.fetch;
  try {
    const waitForReturn = async (url: string): Promise<string> => instance.accept(url);
    const logged = await runExample("sign-in", { baseUrl: BASE, clientId: "20", clientSecret: SECRET, redirectUri: REDIRECT, waitForReturn });
    assert.deepEqual(logged, ["Bienvenue alice"]);
  } finally {
    globalThis.fetch = original;
  }
  assert.deepEqual(instance.sent.map((call) => `${call.method} ${call.url.replace(`${BASE}/api/v1`, "")}`), ["POST /oauth2/token", "GET /oauth2/users/@me", "POST /oauth2/token", "POST /oauth2/token/revoke"]);
  assert.equal(instance.alive.size, 0, "the renewed token was revoked and the first one was spent");
  assert.ok(instance.sent.every((call) => !call.body.includes(SECRET) && !call.url.includes("acces-")));
  assert.equal(instance.sent[1]?.headers.Authorization, "Bearer acces-1");
});

test("the secret and the tokens never reach a log, an error or a copy of the client", async () => {
  const repeated = client(async () => reply(400, { error: "invalid_grant", error_description: `le secret ${SECRET} et le jeton renouvellement-tres-secret` }));
  assert.ok(![inspect(repeated, { depth: 9, showHidden: true }), JSON.stringify(repeated), String(repeated), Object.keys(repeated).join()].some((shown) => shown.includes(SECRET)));
  await assert.rejects(repeated.refresh("renouvellement-tres-secret"), (error) => {
    assert.ok(error instanceof OAuthError);
    assert.equal(error.error, "invalid_grant");
    const shown = `${error.message} ${error.stack ?? ""} ${inspect(error, { depth: 9 })}`;
    assert.ok(!shown.includes(SECRET) && !shown.includes("renouvellement-tres-secret"), shown);
    return true;
  });
  const cut = client(async () => Promise.reject(new TypeError(`fetch failed for ${SECRET}`)));
  await assert.rejects(cut.revoke("jeton-de-test"), (error) => error instanceof OAuthError && error.error === "unreachable" && !inspect(error).includes(SECRET));
  const slowed = client(async () => reply(429, { error: "temporarily_unavailable" }, { "Retry-After": "7" }));
  await assert.rejects(slowed.exchangeCode("code"), (error) => error instanceof OAuthError && error.status === 429 && error.retryAfterMs === 7_000);
  const strange = client(async () => new Response("<html>", { status: 200 }));
  await assert.rejects(strange.exchangeCode("code"), (error) => error instanceof OAuthError && error.error === "invalid_response");
});

test("a public application proves itself with its identifier and the verifier only", async () => {
  const sent: Sent[] = [];
  const open = new OAuthClient({
    baseUrl: BASE,
    clientId: "20",
    redirectUri: REDIRECT,
    fetch: async (url, init) => {
      sent.push({ method: init?.method ?? "GET", url, headers: init?.headers as Record<string, string>, body: String(init?.body) });
      return reply(200, { token_type: "Bearer", access_token: "a", refresh_token: "r", expires_in: 60, scope: "identify email" });
    },
  });
  const before = Date.now();
  const tokens = await open.exchangeCode("abc", "v".repeat(43));
  assert.deepEqual(tokens.scopes, ["identify", "email"]);
  assert.ok(tokens.expiresAt >= before + 60_000 && tokens.expiresAt <= Date.now() + 60_000);
  assert.equal(sent[0]?.headers.Authorization, undefined);
  assert.deepEqual(Object.fromEntries(new URLSearchParams(sent[0]?.body)), { client_id: "20", grant_type: "authorization_code", code: "abc", redirect_uri: REDIRECT, code_verifier: "v".repeat(43) });
});

test("a command says who installs it and where it runs, and a contradiction never leaves the program", () => {
  const slash = new SlashCommandBuilder().setName("memo").setDescription("Note").setIntegrationTypes("user_install").setContexts("guild", "private_channel").toJSON();
  assert.deepEqual(slash.integration_types, ["user_install"]);
  assert.deepEqual(slash.contexts, ["guild", "private_channel"]);
  const menu = ContextMenuCommandBuilder.message("Traduire").setIntegrationTypes("guild_install", "user_install").setContexts("private_channel").toJSON();
  assert.deepEqual([menu.type, menu.integration_types, menu.contexts], [3, ["guild_install", "user_install"], ["private_channel"]]);
  const plain = new SlashCommandBuilder().setName("simple").setDescription("Sans réglage").toJSON();
  assert.ok(!("contexts" in plain) && !("integration_types" in plain));
  validateCommands([slash, menu, plain]);
  const wrong = (changes: Partial<CommandSpec>): string | null => commandProblem({ name: "memo", description: "Note", ...changes });
  for (const changes of [
    { contexts: [] },
    { integration_types: [] },
    { contexts: ["guild", "guild"] },
    { contexts: ["everywhere"] },
    { integration_types: ["user"] },
    { integration_types: ["guild_install"], contexts: ["private_channel"] },
    { type: 2, description: "", contexts: ["bot_dm"] },
  ]) {
    assert.notEqual(wrong(changes as Partial<CommandSpec>), null, JSON.stringify(changes));
  }
  assert.throws(() => ContextMenuCommandBuilder.user("Fiche").setContexts("bot_dm").toJSON(), BuilderError);
  assert.equal(Permissions.USE_EXTERNAL_APPS, 1 << 24);
  assert.equal(CHANNEL_SCOPED_PERMISSIONS & Permissions.USE_EXTERNAL_APPS, Permissions.USE_EXTERNAL_APPS);
});

test("the documented personal command runs as written in a server and in a private conversation", async () => {
  const answers: Array<{ url: string; body: Record<string, any> }> = [];
  const bot = new RcordBot({
    token: "secret",
    baseUrl: BASE,
    fetch: async (url, init) => {
      answers.push({ url, body: JSON.parse(String(init?.body)) as Record<string, any> });
      return reply(200, { id: "1", channel_id: "40", author_id: "20", content: "" });
    },
  });
  await runExample("personal-app", { bot });
  const spec = bot.commands.specs().get(null)?.[0];
  assert.deepEqual([spec?.name, spec?.integration_types, spec?.contexts], ["memo", ["guild_install", "user_install"], ["guild", "private_channel"]]);
  const sent = (changes: Partial<InteractionPayload>): Interaction =>
    new Interaction(
      {
        id: "10",
        token: "jeton",
        application_id: "20",
        channel_id: "40",
        integration_type: "user_install",
        locale: "fr",
        app_permissions: 0,
        user: { id: "50", username: "alice" },
        data: { type: "command", command_id: "9", name: "memo", options: [{ name: "note", type: "string", value: "pain" }] },
        ...changes,
      },
      bot.rest,
    );
  const quiet = { logger: { error: (message: string) => assert.fail(message), warn: (message: string) => assert.fail(message) } };
  const open = sent({ guild_id: "30", context: "guild" });
  await bot.commands.dispatch(open, bot, quiet);
  const closed = sent({ dm_id: "40", context: "private_channel" });
  await bot.commands.dispatch(closed, bot, quiet);
  assert.deepEqual(answers.map((answer) => answer.body.data.content), ["Mémo de ce salon : pain", "Mémo de cette conversation : pain"]);
  assert.deepEqual([open.isPersonal, open.inPrivateChannel, open.guildId, open.dmId, open.locale], [true, false, "30", null, "fr"]);
  assert.deepEqual([closed.isPersonal, closed.inPrivateChannel, closed.guildId, closed.dmId], [true, true, "", "40"]);
  const usual = new Interaction({ id: "10", token: "jeton", application_id: "20", guild_id: "30", channel_id: "40", user: { id: "50", username: "alice" }, data: { type: "command", command_id: "9", name: "memo", options: [] } }, bot.rest);
  assert.deepEqual([usual.isPersonal, usual.context, usual.integrationType, usual.locale], [false, "guild", "guild_install", null]);
});
