import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import {
  AttachmentBuilder,
  BuilderError,
  CHANNEL_SCOPED_PERMISSIONS,
  ContextMenuCommandBuilder,
  ContextMenuLimitError,
  DmBlockedError,
  DmClosedError,
  DmNoSharedGuildError,
  EmbedBuilder,
  EphemeralFilesError,
  ErrorCodes,
  ForbiddenError,
  Interaction,
  InteractionExpiredError,
  InteractionRouter,
  NotFoundError,
  OverwriteRoleAboveError,
  Permissions,
  RcordApiError,
  RestClient,
  ServerError,
  SlashCommandBuilder,
  apiError,
  auditReasonHeader,
  channelPermissions,
  formatDuration,
  formatTimestamp,
  layeredOverwrites,
  multipartBody,
  parseDuration,
  permissionNames,
  prepareFiles,
  timeoutSeconds,
  validateCommands,
} from "../src/index.ts";
import type { InteractionPayload } from "../src/index.ts";

const here = dirname(fileURLToPath(import.meta.url));
const protoSources = resolve(here, "..", "..", "..", "crates", "rcord-proto", "src");

type Call = { method: string; url: string; headers: Record<string, string>; body: unknown };

function recordingRest(calls: Call[]): RestClient {
  return new RestClient({
    baseUrl: "http://127.0.0.1:9",
    token: "secret",
    rateLimit: false,
    maxRetries: 0,
    fetch: async (input, init) => {
      calls.push({ method: init?.method ?? "GET", url: input, headers: (init?.headers ?? {}) as Record<string, string>, body: init?.body });
      return new Response(JSON.stringify({ id: "1", channel_id: "2", author_id: "3", content: "" }), { status: 200, headers: { "content-type": "application/json" } });
    },
  });
}

function payload(data: InteractionPayload["data"]): InteractionPayload {
  return { id: "10", token: "jeton", application_id: "20", guild_id: "30", channel_id: "40", user: { id: "50", username: "alice" }, data };
}

test("durations read 10s, 5m, 2h, 7d and mixes, and timeouts stay between 10 seconds and 28 days", () => {
  assert.equal(parseDuration("10s"), 10);
  assert.equal(parseDuration("5m"), 300);
  assert.equal(parseDuration("2h"), 7_200);
  assert.equal(parseDuration("7d"), 604_800);
  assert.equal(parseDuration(" 1h 30m "), 5_400);
  assert.equal(parseDuration("90"), 90);
  assert.equal(parseDuration(45), 45);
  for (const wrong of ["", "3 ans", "10x", "-5m", "1.5h"]) {
    assert.throws(() => parseDuration(wrong), BuilderError, wrong);
  }
  assert.equal(timeoutSeconds("28d"), 2_419_200);
  assert.throws(() => timeoutSeconds("9s"), BuilderError);
  assert.throws(() => timeoutSeconds("28d1s"), BuilderError);
  assert.equal(formatDuration(86_400), "1 j");
  assert.equal(formatDuration(5_400), "1 h 30 min");
  assert.equal(formatDuration(90), "1 min 30 s");
  assert.equal(formatDuration(0), "0 s");
  assert.equal(formatTimestamp(1_767_225_600_500, "R"), "<t:1767225600:R>");
  assert.equal(formatTimestamp(new Date(1_000)), "<t:1>");
  assert.throws(() => formatTimestamp(Number.NaN), BuilderError);
});

test("the audit log reason is URL-encoded, trimmed and capped at 512 characters", () => {
  assert.equal(auditReasonHeader("Spam répété : ça suffit"), "Spam%20r%C3%A9p%C3%A9t%C3%A9%20%3A%20%C3%A7a%20suffit");
  assert.equal(auditReasonHeader("   "), null);
  assert.equal(auditReasonHeader(undefined), null);
  assert.equal(auditReasonHeader("é".repeat(512))?.length, 512 * 6);
  assert.throws(() => auditReasonHeader("x".repeat(513)), BuilderError);
});

test("the REST client sends the reason header and a multipart body that round-trips", async () => {
  const calls: Call[] = [];
  const rest = recordingRest(calls);
  const files = await prepareFiles([new AttachmentBuilder(new TextEncoder().encode("bonjour"), { name: "note.txt", description: "Une note" }), { source: new Uint8Array([1, 2, 3]), name: "data.bin", spoiler: true }]);
  await rest.post("/channels/2/messages", { content: "Pièces", attachments: [{ id: 0, filename: "note.txt" }] }, { files, reason: "Rapport mensuel" });
  const call = calls[0] as Call;
  assert.equal(call.headers["X-Audit-Log-Reason"], "Rapport%20mensuel");
  assert.equal(call.headers["Content-Type"], undefined, "fetch sets the multipart boundary itself");
  const form = await new Response(call.body as FormData).formData();
  assert.deepEqual(JSON.parse(String(form.get("payload_json"))), { content: "Pièces", attachments: [{ id: 0, filename: "note.txt" }] });
  const first = form.get("files[0]") as File;
  assert.equal(first.name, "note.txt");
  assert.equal(first.type, "text/plain");
  assert.equal(await first.text(), "bonjour");
  assert.deepEqual([...new Uint8Array(await (form.get("files[1]") as File).arrayBuffer())], [1, 2, 3]);
  const raw = await new Response(multipartBody({ a: 1 }, files)).text();
  assert.match(raw, /name="payload_json"/);
  assert.match(raw, /name="files\[1\]"; filename="data.bin"/);
});

test("attachments take a path, bytes or a stream, need a name and give an attachment:// url", async () => {
  const fromPath = new AttachmentBuilder(join(here, "..", "examples", "assets", "melody.opus"));
  assert.equal(fromPath.name, "melody.opus");
  assert.equal(fromPath.url, "attachment://melody.opus");
  assert.ok((await fromPath.prepare()).data.length > 1_000);
  const streamed = new AttachmentBuilder(
    new ReadableStream<Uint8Array>({
      start(controller) {
        controller.enqueue(new TextEncoder().encode("a"));
        controller.enqueue(new TextEncoder().encode("b"));
        controller.close();
      },
    }),
    { name: "flux.txt" },
  );
  assert.equal(new TextDecoder().decode((await streamed.prepare()).data), "ab");
  assert.throws(() => new AttachmentBuilder(new Uint8Array([1])).name, BuilderError);
  for (const name of ["", " a.txt", "a/b.txt", "a\nb"]) {
    assert.throws(() => new AttachmentBuilder(new Uint8Array([1]), { name }), BuilderError, JSON.stringify(name));
  }
  assert.throws(() => new AttachmentBuilder(new Uint8Array([1]), { name: "a.txt", description: "x".repeat(1_025) }), BuilderError);
  await assert.rejects(prepareFiles([{ source: new Uint8Array([1]), name: "a.txt" }, { source: new Uint8Array([2]), name: "a.txt" }]), BuilderError);
  await assert.rejects(new AttachmentBuilder(new Uint8Array(0), { name: "vide.txt" }).prepare(), BuilderError);
  assert.equal(new EmbedBuilder().setImage("attachment://courbe.png").toJSON().image?.url, "attachment://courbe.png");
  assert.throws(() => new EmbedBuilder().setImage("attachment://"), BuilderError);
  assert.throws(() => new EmbedBuilder().setThumbnail("attachment://a/b.png"), BuilderError);
});

test("context menus are validated by type: names, no description, 5 of each kind, distinct from slash commands", () => {
  const user = ContextMenuCommandBuilder.user("Profil rapide").setDefaultMemberPermissions(Permissions.MODERATE_MEMBERS);
  assert.deepEqual(user.toJSON(), { name: "Profil rapide", description: "", type: 2, default_member_permissions: Permissions.MODERATE_MEMBERS });
  assert.deepEqual(new ContextMenuCommandBuilder("message").setName("Signaler").toJSON(), { name: "Signaler", description: "", type: 3 });
  assert.throws(() => ContextMenuCommandBuilder.user(" espace"), BuilderError);
  assert.throws(() => ContextMenuCommandBuilder.user("x".repeat(33)), BuilderError);
  assert.throws(() => new ContextMenuCommandBuilder("message").toJSON(), BuilderError);
  const slash = new SlashCommandBuilder().setName("signaler").setDescription("Signale").setDefaultMemberPermissions(0).toJSON();
  assert.equal(slash.default_member_permissions, 0);
  assert.equal(validateCommands([slash, ContextMenuCommandBuilder.message("signaler").toJSON()]).length, 2);
  assert.throws(() => validateCommands([user.toJSON(), user.toJSON()]), /declared twice/);
  assert.throws(() => validateCommands(Array.from({ length: 6 }, (_, index) => ContextMenuCommandBuilder.message(`Menu ${index}`).toJSON())), /at most 5 message context menus/);
  assert.throws(() => validateCommands([{ name: "Menu", description: "décrit", type: 2 }]), /neither a description nor options/);
  assert.equal(
    validateCommands([
      ...Array.from({ length: 50 }, (_, index) => ({ name: `c${index}`, description: "Commande" })),
      ...Array.from({ length: 5 }, (_, index) => ContextMenuCommandBuilder.user(`U ${index}`).toJSON()),
      ...Array.from({ length: 5 }, (_, index) => ContextMenuCommandBuilder.message(`M ${index}`).toJSON()),
    ]).length,
    60,
  );
});

test("every server refusal becomes a typed error with its code, its name and an explanation", () => {
  const blocked = apiError(403, ErrorCodes.BOT_DM_BLOCKED, "the member blocked you", null, { method: "POST", path: "/users/@me/channels" });
  assert.ok(blocked instanceof DmBlockedError && blocked instanceof ForbiddenError && blocked instanceof RcordApiError);
  assert.equal(blocked.codeName, "BOT_DM_BLOCKED");
  assert.equal(blocked.serverMessage, "the member blocked you");
  assert.match(blocked.message, /^the member blocked the bot, or the bot blocked the member \[40107 BOT_DM_BLOCKED\] on POST \/users\/@me\/channels \(server: the member blocked you\)$/);
  assert.ok(apiError(403, 40106, "x") instanceof DmNoSharedGuildError);
  assert.ok(apiError(403, 40108, "x") instanceof DmClosedError);
  assert.ok(apiError(400, 40111, "x") instanceof EphemeralFilesError);
  assert.ok(apiError(400, 40105, "x") instanceof ContextMenuLimitError);
  assert.ok(apiError(403, 40114, "x") instanceof OverwriteRoleAboveError);
  assert.ok(apiError(404, 40004, "unknown resource") instanceof NotFoundError);
  assert.ok(apiError(503, 50003, "down") instanceof ServerError);
  const unread = apiError(503, 50005, "x");
  assert.ok(unread instanceof ServerError);
  assert.equal(unread.codeName, "VOICE_RIGHTS_UNREADABLE");
  const unknown = apiError(418, 49999, "teapot");
  assert.equal(unknown.constructor, RcordApiError);
  assert.equal(unknown.message, "teapot [49999]");
});

function protoConstants(pattern: RegExp): Map<string, number> {
  const found = new Map<string, number>();
  for (const file of readdirSync(protoSources).filter((name) => name.endsWith(".rs"))) {
    for (const match of readFileSync(join(protoSources, file), "utf8").matchAll(pattern)) {
      found.set(match[1] as string, Number(match[2]));
    }
  }
  return found;
}

test("permission bits and error codes are the ones of rcord-proto", () => {
  const permissions = readFileSync(join(protoSources, "permissions.rs"), "utf8");
  const bits = new Map([...permissions.matchAll(/const (\w+)\s*= 1 << (\d+);/g)].map((match) => [match[1] as string, 1 << Number(match[2])]));
  assert.deepEqual(new Map(Object.entries(Permissions)), bits);
  const scoped = /pub fn channel_scoped\(\) -> Self \{([^}]*)\}/.exec(permissions)?.[1] ?? "";
  const scopedBits = [...scoped.matchAll(/Self::(\w+)/g)].reduce((all, match) => all | (bits.get(match[1] as string) ?? 0), 0);
  assert.equal(CHANNEL_SCOPED_PERMISSIONS, scopedBits);
  const codes = protoConstants(/pub const (\w+)_CODE: i32 = (\d+);/g);
  assert.ok(codes.size > 80);
  for (const [name, code] of codes) {
    assert.equal((ErrorCodes as Record<string, number>)[name], code, `${name} = ${code}`);
  }
  assert.deepEqual(Object.fromEntries(Object.entries(ErrorCodes).sort()), Object.fromEntries([...codes].sort()));
  assert.equal(new Set(codes.values()).size, codes.size);
});

test("effective channel permissions follow the server: category first, then @everyone, roles and the member", () => {
  const base = Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES | Permissions.ADD_REACTIONS;
  const access = { guildId: "1", userId: "9", roleIds: ["5"], base };
  const category = [{ id: "1", type: 0 as const, allow: 0, deny: Permissions.SEND_MESSAGES }];
  const own = [
    { id: "5", type: 0 as const, allow: Permissions.SEND_MESSAGES, deny: 0 },
    { id: "9", type: 1 as const, allow: 0, deny: Permissions.ADD_REACTIONS },
  ];
  const layered = layeredOverwrites(category, own);
  assert.equal(channelPermissions(access, layered), Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES);
  assert.equal(channelPermissions({ ...access, roleIds: [] }, layered), Permissions.VIEW_CHANNEL);
  assert.equal(channelPermissions(access, [{ id: "1", type: "role", allow: 0, deny: Permissions.VIEW_CHANNEL }]), 0);
  assert.equal(channelPermissions({ ...access, base: base | Permissions.ADMINISTRATOR }, [{ id: "1", type: "role", allow: 0, deny: Permissions.VIEW_CHANNEL }]) & Permissions.SEND_MESSAGES, Permissions.SEND_MESSAGES);
  assert.equal(channelPermissions(access, [{ id: "1", type: "role", allow: Permissions.MANAGE_GUILD, deny: 0 }]) & Permissions.MANAGE_GUILD, 0, "only channel bits move");
  assert.deepEqual(permissionNames(Permissions.SEND_MESSAGES | Permissions.MANAGE_ROLES), ["SEND_MESSAGES", "MANAGE_ROLES"]);
});

test("a context menu exposes its resolved target and has 3 seconds, a slash command 5", () => {
  const rest = recordingRest([]);
  const menu = new Interaction(
    payload({
      type: "user_command",
      command_id: "7",
      name: "Profil",
      target_id: "60",
      resolved: { users: { "60": { id: "60", username: "bob" } }, members: { "60": { role_ids: ["4"], permissions: 3, nick: "Bobby" } } },
    }),
    rest,
    { clock: () => 1_000 },
  );
  assert.equal(menu.isUserCommand, true);
  assert.equal(menu.commandName, "Profil");
  assert.equal(menu.commandType, 2);
  assert.equal(menu.targetUser?.username, "bob");
  assert.deepEqual(menu.targetMember, { role_ids: ["4"], permissions: 3, nick: "Bobby", user: { id: "60", username: "bob" } });
  assert.equal(menu.deadlineMs, 3_000);
  const message = new Interaction(
    payload({ type: "message_command", command_id: "8", name: "Signaler", target_id: "70", resolved: { messages: { "70": { id: "70", channel_id: "40", author_id: "60", content: "Salut" } }, users: { "60": { id: "60", username: "bob" } } } }),
    rest,
  );
  assert.equal(message.targetMessage?.content, "Salut");
  assert.equal(message.targetUser?.username, "bob");
  assert.equal(message.targetMember, null);
  assert.equal(new Interaction(payload({ type: "command", command_id: "9", name: "ping", options: [] }), rest).deadlineMs, 5_000);
});

test("expired responses and tokens fail before anything is sent, and a server 404 becomes the same error", async () => {
  const calls: Call[] = [];
  let now = 0;
  const late = new Interaction(payload({ type: "user_command", command_id: "7", name: "Profil", target_id: "60", resolved: {} }), recordingRest(calls), { clock: () => now });
  now = 3_001;
  await assert.rejects(late.reply("Trop tard"), (error: unknown) => error instanceof InteractionExpiredError && error.phase === "response");
  assert.equal(calls.length, 0);
  const answered = new Interaction(payload({ type: "command", command_id: "9", name: "ping", options: [] }), recordingRest(calls), { clock: () => now });
  await answered.reply("Bonjour");
  now += 15 * 60_000 + 1;
  await assert.rejects(answered.followUp("Encore"), (error: unknown) => error instanceof InteractionExpiredError && error.phase === "token");
  await assert.rejects(answered.editReply("Encore"), InteractionExpiredError);
  assert.equal(calls.length, 1);
  const gone = new Interaction(
    payload({ type: "command", command_id: "9", name: "ping", options: [] }),
    new RestClient({
      baseUrl: "http://127.0.0.1:9",
      token: "secret",
      rateLimit: false,
      maxRetries: 0,
      fetch: async () => new Response(JSON.stringify({ code: 40004, message: "unknown resource" }), { status: 404, headers: { "content-type": "application/json" } }),
    }),
  );
  await assert.rejects(gone.reply("Bonjour"), (error: unknown) => error instanceof InteractionExpiredError && error.cause instanceof NotFoundError);
});

test("ephemeral answers refuse files on the client, as the server would with 40111", async () => {
  const calls: Call[] = [];
  const interaction = new Interaction(payload({ type: "command", command_id: "9", name: "ping", options: [] }), recordingRest(calls));
  const files = [{ source: new Uint8Array([1]), name: "a.txt" }];
  await assert.rejects(interaction.replyEphemeral({ content: "x", files }), EphemeralFilesError);
  await interaction.defer({ ephemeral: true });
  await assert.rejects(interaction.editReply({ files }), EphemeralFilesError);
  await assert.rejects(interaction.followUp({ files }, { ephemeral: true }), EphemeralFilesError);
  assert.equal(calls.length, 1);
});

test("autoDefer answers before the deadline and a later reply completes the deferred message", async () => {
  const calls: Call[] = [];
  let now = 0;
  const interaction = new Interaction(payload({ type: "user_command", command_id: "7", name: "Profil", target_id: "60", resolved: {} }), recordingRest(calls), { clock: () => now });
  now = 2_000;
  interaction.autoDefer({ ephemeral: true });
  await until(() => calls.length === 1);
  assert.match(calls[0]?.url ?? "", /\/interactions\/10\/jeton\/callback$/);
  assert.deepEqual(JSON.parse(String(calls[0]?.body)), { type: "deferred_channel_message", data: { ephemeral: true } });
  assert.equal(interaction.autoDeferred, true);
  await interaction.replyEphemeral("Terminé");
  assert.equal(calls[1]?.method, "PATCH");
  assert.match(calls[1]?.url ?? "", /messages\/@original$/);
  const quick: Call[] = [];
  const fast = new Interaction(payload({ type: "command", command_id: "9", name: "ping", options: [] }), recordingRest(quick));
  fast.autoDefer();
  await fast.reply("Tout de suite");
  await new Promise((done) => setTimeout(done, 20));
  assert.equal(quick.length, 1);
  assert.equal(JSON.parse(String(quick[0]?.body)).type, "channel_message");
});

async function until(condition: () => boolean): Promise<void> {
  for (let attempt = 0; attempt < 200 && !condition(); attempt += 1) {
    await new Promise((done) => setTimeout(done, 5));
  }
  assert.ok(condition());
}

test("the router keys commands by type and name and arms autoDefer for the command that asks for it", async () => {
  const router = new InteractionRouter<null>();
  router.command({ data: new SlashCommandBuilder().setName("signaler").setDescription("Signale"), run: () => undefined });
  router.messageCommand("signaler", () => undefined);
  router.userCommand("Profil", () => undefined, { autoDefer: true, defaultMemberPermissions: Permissions.KICK_MEMBERS });
  assert.throws(() => router.userCommand("Profil", () => undefined), /already registered/);
  assert.throws(() => router.messageCommand(ContextMenuCommandBuilder.user("Autre"), () => undefined), /not a message context menu/);
  const specs = router.specs().get(null) ?? [];
  assert.deepEqual(
    specs.map((spec) => [spec.name, spec.type ?? 1, spec.default_member_permissions]),
    [
      ["signaler", 1, undefined],
      ["signaler", 3, undefined],
      ["Profil", 2, Permissions.KICK_MEMBERS],
    ],
  );
  const calls: Call[] = [];
  let now = 0;
  const interaction = new Interaction(payload({ type: "user_command", command_id: "7", name: "Profil", target_id: "60", resolved: {} }), recordingRest(calls), { clock: () => now });
  assert.equal(router.handles(interaction), true);
  now = 2_500;
  const slow = new InteractionRouter<null>().userCommand("Profil", () => new Promise((done) => setTimeout(done, 50)), { autoDefer: true });
  await slow.dispatch(interaction, null, { logger: { error: () => undefined, warn: () => undefined } });
  assert.equal(JSON.parse(String(calls[0]?.body)).type, "deferred_channel_message");
});
