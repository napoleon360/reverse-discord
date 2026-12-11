import assert from "node:assert/strict";
import test from "node:test";
import type { AvailableCommand } from "../src/lib/appTypes.ts";
import { isSlashCommand } from "../src/lib/appTypes.ts";
import { contextCommands } from "../src/lib/botKit.ts";
import { attachmentAlt, embeddedFileUrls, visibleAttachments } from "../src/lib/embeddedFiles.ts";
import {
  ALL_PERMISSIONS,
  MANAGE_ROLES,
} from "../src/lib/permissions.ts";
import { CHANNEL_PERMISSION_FLAGS, PERMISSION_FLAGS } from "../src/lib/permissionFlags.ts";
import {
  CUSTOM_DURATION,
  TIMEOUT_MAX_SECONDS,
  TIMEOUT_PRESETS,
  customDuration,
  durationLabel,
} from "../src/lib/timeoutDurations.ts";

function command(id: string, name: string, application: string, type?: number): AvailableCommand {
  return {
    id,
    application_id: `app-${application}`,
    name,
    description: "",
    application_name: application,
    type,
  };
}

test("context menus are split from slash commands and sorted by application then name", () => {
  const listed = [
    command("1", "ping", "Zébulon"),
    command("2", "Voir le profil", "Zébulon", 2),
    command("3", "Bannir", "Arbitre", 2),
    command("4", "Avertir", "Arbitre", 2),
    command("5", "Citer", "Arbitre", 3),
    command("6", "écho", "Zébulon", 1),
  ];
  assert.deepEqual(
    listed.filter(isSlashCommand).map((entry) => entry.name),
    ["ping", "écho"],
  );
  assert.deepEqual(
    contextCommands(listed, "user").map((entry) => entry.name),
    ["Avertir", "Bannir", "Voir le profil"],
  );
  assert.deepEqual(
    contextCommands(listed, "message").map((entry) => entry.id),
    ["5"],
  );
  assert.deepEqual(contextCommands([command("7", "ping", "Solo")], "user"), []);
});

test("timeout presets match Discord and custom durations stay between 10 seconds and 28 days", () => {
  assert.deepEqual(
    TIMEOUT_PRESETS.map((preset) => preset.seconds),
    [60, 300, 600, 3_600, 86_400, 604_800],
  );
  assert.equal(CUSTOM_DURATION < 0, true);
  assert.deepEqual(customDuration("15", "seconds"), { ok: true, seconds: 15 });
  assert.deepEqual(customDuration(" 3 ", "days"), { ok: true, seconds: 259_200 });
  assert.deepEqual(customDuration("28", "days"), { ok: true, seconds: TIMEOUT_MAX_SECONDS });
  assert.equal(customDuration("29", "days").ok, false);
  assert.equal(customDuration("9", "seconds").ok, false);
  assert.equal(customDuration("1,5", "hours").ok, false);
  assert.equal(customDuration("", "minutes").ok, false);
  assert.equal(durationLabel(300), "5 minutes");
  assert.equal(durationLabel(7_200), "2 heures");
  assert.equal(durationLabel(86_400), "1 jour");
  assert.equal(durationLabel(90), "90 secondes");
});

test("files shown inside an embed are not listed twice and keep their alt text", () => {
  const chat = { url: "/api/v1/attachments/1/download?sig=a", filename: "chat.png", description: " Un chat roux " };
  const plan = { url: "/api/v1/attachments/2/download?sig=b", filename: "plan.png", description: null };
  const embeds = [{ image: { url: chat.url } }, { thumbnail: { url: "/api/v1/app-media/x.jpg?sig=c" } }];
  assert.deepEqual(embeddedFileUrls(embeds), [chat.url]);
  assert.deepEqual(visibleAttachments([chat, plan], embeds), [plan]);
  assert.deepEqual(visibleAttachments([chat, plan], undefined), [chat, plan]);
  assert.equal(attachmentAlt(chat), "Un chat roux");
  assert.equal(attachmentAlt(plan), "plan.png");
});

test("manage roles is the channel scoped right that edits overwrites", () => {
  assert.equal(MANAGE_ROLES, 4_194_304);
  assert.equal(ALL_PERMISSIONS & MANAGE_ROLES, MANAGE_ROLES);
  assert.ok(PERMISSION_FLAGS.some((flag) => flag.bit === MANAGE_ROLES && flag.label === "Gérer les permissions"));
  assert.ok(CHANNEL_PERMISSION_FLAGS.some((flag) => flag.bit === MANAGE_ROLES));
});
