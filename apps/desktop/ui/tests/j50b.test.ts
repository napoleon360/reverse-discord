import assert from "node:assert/strict";
import test from "node:test";
import { CLOSE_CODES, GATEWAY_OPCODES, MIGRATION_04_STEPS, MIGRATION_05_STEPS, MIGRATION_STEPS, REST_ROUTES, SDK_EXAMPLES, SDK_FEATURES, sdkExample } from "../src/lib/devDocs.ts";

test("every SDK 0.3 function has a short example in TypeScript and in Python", () => {
  assert.deepEqual(
    SDK_EXAMPLES.map((example) => example.id),
    ["context-menu", "defer", "expired", "files", "reply-files", "dm", "permissions", "timeout", "audit-log", "voice-guilds", "bulk-delete", "voice-channels", "errors", "helpers", "personal-app", "sign-in", "layout", "shards", "shards-split"],
  );
  for (const example of SDK_EXAMPLES) {
    assert.ok(example.title !== "" && example.hint !== "", example.id);
    assert.ok(example.ts.trim() !== "" && example.python.trim() !== "", example.id);
    for (const code of [example.ts, example.python]) {
      assert.doesNotMatch(code, /\\$\{|undefined|(?<!attachment:)\/\/|^\s*#/m, example.id);
      assert.ok(code.split("\n").length <= 12, `${example.id} stays short`);
    }
    assert.equal(sdkExample(example.id, "ts"), example.ts);
    assert.equal(sdkExample(example.id, "python"), example.python);
  }
  assert.throws(() => sdkExample("inconnu", "ts"), RangeError);
  const typescript = SDK_EXAMPLES.map((example) => example.ts).join("\n");
  for (const call of ["userCommand(", "messageCommand(", "targetMember", "targetMessage", "autoDefer", "InteractionExpiredError", "AttachmentBuilder(", "files:", "EphemeralFilesError", "sendDm(", "DmClosedError", "DmBlockedError", "DmNoSharedGuildError", "setPermissions(", "removePermissions(", "permissionOverwrites(", "timeout(", "untimeout(", "auditLogs(", "joinVoice(", "bulkDelete(", "createCategory(", "createVoiceChannel(", "editChannel(", "deleteChannel(", "ForbiddenError", "parseDuration(", "formatDuration(", "formatTimestamp(", "memberChannelPermissions("]) {
    assert.ok(typescript.includes(call), `${call} is shown in TypeScript`);
  }
  const python = SDK_EXAMPLES.map((example) => example.python).join("\n");
  for (const call of ["@bot.user_command(", "@bot.message_command(", "target_member", "target_message", "auto_defer=True", "InteractionExpiredError", "AttachmentBuilder(", "files=", "EphemeralFilesError", "send_dm(", "set_permissions(", "remove_permissions(", "permission_overwrites(", "untimeout(", "audit_logs(", "join_voice(", "bulk_delete(", "create_category(", "create_voice_channel(", "edit_channel(", "delete_channel(", "parse_duration(", "format_timestamp(", "member_channel_permissions("]) {
    assert.ok(python.includes(call), `${call} is shown in Python`);
  }
});

test("the 0.2 to 0.3 migration guide pairs before and after for both languages", () => {
  assert.ok(MIGRATION_STEPS.length >= 5);
  for (const step of MIGRATION_STEPS) {
    for (const language of ["ts", "python"] as const) {
      assert.equal(step.before[language] === "", step.after[language] === "", `${step.title} ${language}`);
    }
  }
  assert.ok(MIGRATION_STEPS.some((step) => step.after.ts.includes("untimeout(")));
  assert.ok(MIGRATION_STEPS.some((step) => step.after.python.includes("set_permissions(")));
});

test("the 0.3 to 0.4 migration guide and the two new examples say what an application of a person receives", () => {
  assert.ok(MIGRATION_04_STEPS.length >= 3);
  for (const step of MIGRATION_04_STEPS) {
    assert.ok(step.title !== "" && step.detail !== "");
    for (const language of ["ts", "python"] as const) {
      assert.equal(step.before[language] === "", step.after[language] === "", `${step.title} ${language}`);
    }
  }
  assert.deepEqual(
    SDK_EXAMPLES.filter((example) => example.since === "0.4").map((example) => example.id),
    ["personal-app", "sign-in"],
  );
  assert.ok(REST_ROUTES.some((route) => route.path === "/users/@me/applications[/{id}]"));
  assert.ok(REST_ROUTES.some((route) => route.summary.includes("window.opener")));
  assert.match(SDK_FEATURES.find((row) => row.name === "Applications personnelles")?.detail ?? "", /Ni historique, ni membres/);
  assert.match(SDK_FEATURES.find((row) => row.name === "OAuth 2.0")?.detail ?? "", /plain est refusé/);
});

test("the 0.4 to 0.5 guide and the docs of several connections name the route, the shard and the close codes", () => {
  assert.ok(MIGRATION_05_STEPS.length >= 3);
  for (const step of MIGRATION_05_STEPS) {
    assert.ok(step.title !== "" && step.detail !== "");
    for (const language of ["ts", "python"] as const) {
      assert.equal(step.before[language] === "", step.after[language] === "", `${step.title} ${language}`);
    }
  }
  assert.deepEqual(
    SDK_EXAMPLES.filter((example) => example.since === "0.5").map((example) => example.id),
    ["layout", "shards", "shards-split"],
  );
  assert.ok(REST_ROUTES.some((route) => route.path === "/gateway/bot" && route.who === "Robot"));
  assert.match(GATEWAY_OPCODES.find((row) => row.name === "2 Identify")?.detail ?? "", /guild_id >> 22/);
  assert.match(CLOSE_CODES.find((row) => row.name === "4017")?.detail ?? "", /retry_after/);
});

test("the developer docs list the J50a routes and the 0.3 behaviours", () => {
  for (const path of ["/channels/{id}/permissions/{target_id}", "/users/@me/channels"]) {
    assert.ok(REST_ROUTES.some((route) => route.path === path), path);
  }
  assert.ok(REST_ROUTES.some((route) => route.summary.includes("X-Audit-Log-Reason")));
  assert.ok(REST_ROUTES.some((route) => route.summary.includes("3 pour un menu contextuel")));
  assert.match(SDK_FEATURES.find((row) => row.name === "Voix")?.detail ?? "", /Une connexion par serveur/);
  assert.match(SDK_FEATURES.find((row) => row.name === "Erreurs")?.detail ?? "", /InteractionExpiredError/);
});
