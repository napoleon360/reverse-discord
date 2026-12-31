import assert from "node:assert/strict";
import test from "node:test";
import * as sdk from "../src/index.ts";
import { Permissions } from "../src/index.ts";
import { runExample } from "./documented.ts";
import { Harness } from "./harness.ts";
import type { Account, App, Json } from "./harness.ts";

const REDIRECT = "http://127.0.0.1:8/retour";

async function installForOneself(harness: Harness, person: Account, app: App): Promise<void> {
  const shown = await harness.ok("GET", `/applications/${app.id}/install`, person.auth);
  await harness.ok("POST", "/users/@me/applications", person.auth, {
    application_id: app.id,
    account_id: person.id,
    shown: { name: shown.name, icon_url: shown.icon_url, verified: shown.personal.verified === true },
  });
}

async function consent(harness: Harness, person: Account, url: string): Promise<string> {
  const asked = Object.fromEntries(new URL(url).searchParams);
  const preview = await harness.ok("POST", "/oauth2/authorize/preview", person.auth, asked);
  assert.equal(preview.fault ?? null, null);
  const decided = await harness.ok("POST", "/oauth2/authorize", person.auth, {
    ...asked,
    account_id: person.id,
    accepted: true,
    shown: { name: preview.name, icon_url: preview.icon_url, verified: preview.verified },
  });
  return decided.location as string;
}

test("J66b: the documented examples of the SDK 0.4 against rcord-server", { timeout: 300_000 }, async (context) => {
  const harness = new Harness("j66b-sdk", false);
  let bot: sdk.RcordBot | null = null;
  try {
    await harness.start();
    const owner = await harness.register("sdk4chef");
    const bob = await harness.register("sdk4bob");
    const alice = await harness.register("sdk4alice");
    const home = await harness.guild(owner, "SDK 0.4");
    const away = await harness.guild(bob, "Chez Bob");
    const app = await harness.application(owner, home.id, "Bloc-notes", Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES);
    await harness.ok("PATCH", `/applications/${app.id}`, owner.auth, { integration_types: ["guild_install", "user_install"] });
    const received: sdk.InteractionPayload[] = [];
    bot = new sdk.RcordBot({ token: app.token, baseUrl: harness.base, logger: sdk.silentLogger });
    await runExample("personal-app", { bot });
    bot.on("INTERACTION_CREATE", (payload: sdk.InteractionPayload) => {
      received.push(payload);
    });
    await bot.start();
    await bot.syncCommands();
    await installForOneself(harness, bob, app);
    const launch = async (route: string, channelId: string, event: string): Promise<Json> => {
      const listed = (await harness.ok("GET", route, bob.auth)) as Json[];
      const command = listed.find((entry) => entry.application_id === app.id);
      assert.ok(command !== undefined, `${route} offers the personal command`);
      const accepted = await harness.interact(bob, { type: "command", channel_id: channelId, command_id: command.id, options: [{ name: "note", value: "pain" }] });
      assert.equal(accepted.personal, true);
      const seen = await bob.watcher.seek(event, (data) => (data.message ?? data).app?.interaction?.id === accepted.id);
      return (seen.message ?? seen) as Json;
    };

    await context.test("personal-app in a server where the robot never was", async () => {
      const answer = await launch(`/guilds/${away.id}/commands`, away.text, "MESSAGE_CREATE");
      assert.equal(answer.content, "Mémo de ce salon : pain");
      assert.equal(answer.app.interaction.personal, true);
      const payload = received.at(-1) as sdk.InteractionPayload;
      assert.deepEqual(Object.keys(payload).sort(), ["app_permissions", "application_id", "channel_id", "data", "guild_id", "id", "integration_type", "locale", "token", "user"]);
      assert.deepEqual([payload.integration_type, payload.guild_id, payload.locale], ["user_install", away.id, "fr"]);
      const refused = await harness.api("GET", `/channels/${away.text}/messages`, `Bot ${app.token}`);
      assert.ok(refused.status === 403 || refused.status === 404, `the robot reads nothing there: ${refused.status}`);
    });

    await context.test("personal-app in a private conversation", async () => {
      await harness.ok("POST", "/friends", bob.auth, { user_id: alice.id });
      await harness.ok("PUT", `/friends/${bob.id}`, alice.auth, {});
      const opened = await harness.ok("POST", "/dms", bob.auth, { recipient_ids: [alice.id] });
      const dmId = opened.id as string;
      const launched = await launch(`/dms/${dmId}/commands`, dmId, "DM_MESSAGE_CREATE");
      assert.equal(launched.content, "Mémo de cette conversation : pain");
      const seen = await alice.watcher.seek("DM_MESSAGE_CREATE", (data) => data.message?.id === launched.id);
      assert.equal(seen.message.content, "Mémo de cette conversation : pain");
    });

    await context.test("sign-in from the authorize address to the revocation", async () => {
      const path = `/applications/${app.id}/oauth2`;
      const saved = await harness.ok("PUT", path, owner.auth, { redirect_uris: [REDIRECT], public_client: false, version: 0 });
      const secret = (await harness.ok("POST", `${path}/reset-secret`, owner.auth, { version: saved.version })).client_secret as string;
      const waitForReturn = (url: string): Promise<string> => consent(harness, bob, url);
      const context_ = { baseUrl: harness.base, clientId: app.id, clientSecret: secret, redirectUri: REDIRECT, waitForReturn };
      assert.deepEqual(await runExample("sign-in", context_), [`Bienvenue ${bob.name}`]);
      const client = new sdk.OAuthClient({ baseUrl: harness.base, clientId: app.id, clientSecret: secret, redirectUri: REDIRECT });
      const started = await client.start({ scopes: ["identify"] });
      const code = client.readCallback(await waitForReturn(started.url), started.state);
      await assert.rejects(client.exchangeCode(code, "v".repeat(43)), (error) => error instanceof sdk.OAuthError && error.error === "invalid_grant");
      const wrong = new sdk.OAuthClient({ baseUrl: harness.base, clientId: app.id, clientSecret: `${secret.slice(0, -4)}0000`, redirectUri: REDIRECT });
      await assert.rejects(wrong.refresh("jeton-inconnu"), (error) => error instanceof sdk.OAuthError && error.error === "invalid_client" && !String(error).includes(secret));
    });
  } catch (error) {
    console.error(harness.output.join(""));
    throw error;
  } finally {
    bot?.stop();
    await harness.stop();
  }
});
