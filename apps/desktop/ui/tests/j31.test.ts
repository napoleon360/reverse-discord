import assert from "node:assert/strict";
import test from "node:test";
import type { AvailableCommand } from "../src/lib/appTypes.ts";
import {
  INTENT_FLAGS,
  INTENT_GUILDS,
  INTENT_GUILD_MESSAGES,
  INTENT_MESSAGE_CONTENT,
  SLASH_SUGGESTION_LIMIT,
  botInviteLink,
  botInvitePath,
  commandOptions,
  embedColor,
  findCommand,
  optionLabel,
  parseInvitePath,
  slashInput,
  slashSuggestions,
  toggledBit,
} from "../src/lib/botKit.ts";
import { EMPTY_DIRECTORY, tokenizeMentions } from "../src/lib/markdown.ts";
import { ALL_PERMISSIONS, MANAGE_WEBHOOKS } from "../src/lib/permissions.ts";
import { PERMISSION_FLAGS } from "../src/lib/permissionFlags.ts";

function command(name: string, options: AvailableCommand["options"] = []): AvailableCommand {
  return {
    id: `id-${name}`,
    application_id: "7",
    guild_id: null,
    name,
    description: `Commande ${name}`,
    options,
    application_name: "EchoBot",
    application_icon_url: null,
  };
}

const echo = command("echo", [{ name: "text", description: "Texte", type: "string", required: true }]);
const roll = command("roll", [
  { name: "faces", description: "Faces", type: "integer", required: true },
  { name: "secret", description: "Caché", type: "boolean" },
  { name: "cible", description: "Membre", type: "user" },
]);

test("bot invite links carry the application and the permission mask", () => {
  assert.equal(botInvitePath("123", 3), "/bot-invite/123?permissions=3");
  assert.equal(botInviteLink("https://chat.example.org/", "123", 8195), "https://chat.example.org/bot-invite/123?permissions=8195");
  assert.deepEqual(parseInvitePath("/bot-invite/123", "?permissions=8195"), { applicationId: "123", permissions: 8195 });
  assert.deepEqual(parseInvitePath("/bot-invite/123/", ""), { applicationId: "123", permissions: 0 });
  assert.deepEqual(parseInvitePath("/bot-invite/123", "?permissions=-4"), { applicationId: "123", permissions: 0 });
  assert.equal(parseInvitePath("/bot-invite/abc", ""), null);
  assert.equal(parseInvitePath("/invite/123", ""), null);
});

test("slash suggestions follow the typed prefix and stop at the first space", () => {
  const listed = [roll, echo, command("emoji")];
  assert.deepEqual(slashSuggestions(listed, "/").map((entry) => entry.name), ["echo", "emoji", "roll"]);
  assert.deepEqual(slashSuggestions(listed, "/e").map((entry) => entry.name), ["echo", "emoji"]);
  assert.deepEqual(slashSuggestions(listed, "/echo ").map((entry) => entry.name), []);
  assert.deepEqual(slashSuggestions(listed, "bonjour /e"), []);
  const many = Array.from({ length: 12 }, (_, index) => command(`c${String(index).padStart(2, "0")}`));
  assert.equal(slashSuggestions(many, "/c").length, SLASH_SUGGESTION_LIMIT);
  assert.deepEqual(slashInput("/echo bonjour"), { name: "echo", rest: "bonjour" });
  assert.equal(slashInput("echo"), null);
  assert.equal(findCommand(listed, "/echo bonjour")?.name, "echo");
  assert.equal(findCommand(listed, "/inconnue"), null);
  assert.equal(findCommand(listed, "/"), null);
});

test("command options are read from the rest of the line", () => {
  assert.deepEqual(commandOptions(echo, "bonjour tout le monde"), {
    ok: true,
    options: [{ name: "text", value: "bonjour tout le monde" }],
  });
  assert.deepEqual(commandOptions(echo, "text: salut"), { ok: true, options: [{ name: "text", value: "salut" }] });
  assert.equal(commandOptions(echo, "   ").ok, false);
  assert.deepEqual(commandOptions(roll, "faces:20 secret:oui cible:<@42>"), {
    ok: true,
    options: [
      { name: "faces", value: 20 },
      { name: "secret", value: true },
      { name: "cible", value: "42" },
    ],
  });
  assert.deepEqual(commandOptions(roll, "6"), { ok: true, options: [{ name: "faces", value: 6 }] });
  const invalid = commandOptions(roll, "faces:six");
  assert.equal(invalid.ok, false);
  assert.match(invalid.ok ? "" : invalid.error, /faces/);
  const missing = commandOptions(roll, "secret:non");
  assert.equal(missing.ok, false);
  assert.equal(optionLabel("integer"), "entier");
  assert.equal(optionLabel("string"), "texte");
});

test("embed colors, intents and permission bits match the server", () => {
  assert.equal(embedColor({ title: "t", color: 0x5865f2 }), "#5865f2");
  assert.equal(embedColor({ title: "t", color: 0 }), "#000000");
  assert.equal(embedColor({ title: "t" }), null);
  assert.equal(embedColor({ title: "t", color: 0x1000000 }), null);
  assert.equal(toggledBit(INTENT_GUILDS, INTENT_MESSAGE_CONTENT, true), INTENT_GUILDS | INTENT_MESSAGE_CONTENT);
  assert.equal(toggledBit(INTENT_GUILDS | INTENT_GUILD_MESSAGES, INTENT_GUILDS, false), INTENT_GUILD_MESSAGES);
  assert.deepEqual(
    INTENT_FLAGS.map((flag) => flag.bit).sort((left, right) => left - right),
    [1, 2, 128, 512, 1024, 4096, 32768],
  );
  assert.equal(INTENT_GUILDS | INTENT_GUILD_MESSAGES, 513);
  assert.equal(MANAGE_WEBHOOKS, 1_048_576);
  assert.equal(ALL_PERMISSIONS & MANAGE_WEBHOOKS, MANAGE_WEBHOOKS);
  assert.ok(PERMISSION_FLAGS.some((flag) => flag.key === "MANAGE_WEBHOOKS"));
});

test("a bot is mentioned by its whole name, mark included", () => {
  const directory = {
    ...EMPTY_DIRECTORY,
    users: [
      { id: "13", username: "EchoBot~123456", label: "EchoBot" },
      { id: "10", username: "alice", label: "Alice" },
    ],
    roles: [{ id: "20", name: "EchoBot", color: null }],
  };
  assert.equal(tokenizeMentions("merci @EchoBot~123456 !", directory), "merci <@13> !");
  assert.equal(tokenizeMentions("@alice~ et @EchoBot~123456", directory), "<@10>~ et <@13>");
  assert.equal(tokenizeMentions("@EchoBot seul", directory), "<@&20> seul");
});
