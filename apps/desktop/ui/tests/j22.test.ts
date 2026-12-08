import assert from "node:assert/strict";
import { test } from "node:test";
import { alertSound, notificationDecision } from "../src/lib/notifyRule.ts";
import type { NotifyContext } from "../src/lib/notifyRule.ts";
import type { NotificationSetting, UserSettings } from "../src/lib/api.ts";

const NOW = 1_800_000_000;

function settings(allow: boolean, notifications: NotificationSetting[] = []): UserSettings {
  return {
    ui: {
      theme: "dark",
      font_scale: 100,
      ptt_enabled: false,
      ptt_key: "Backquote",
      ptt_release_ms: 200,
      vad_threshold: 0.02,
      dnd_allow_close_friends: allow,
      updated_at: null,
    },
    notifications,
  };
}

function mention(personal: boolean, role = false, everyone = false): NotifyContext {
  return { kind: "channel", guildId: "100", channelId: "110", personal, role, everyone };
}

const DM: NotifyContext = { kind: "dm" };

test("do not disturb silences an ordinary friend but lets a close friend ring and notify", () => {
  const allowed = settings(true);
  assert.equal(notificationDecision(allowed, "dnd", DM, NOW, false), "silent");
  assert.equal(notificationDecision(allowed, "dnd", mention(true), NOW, false), "silent");
  assert.equal(alertSound(notificationDecision(allowed, "dnd", DM, NOW, false)), null);

  const vip = notificationDecision(allowed, "dnd", DM, NOW, true);
  assert.equal(vip, "vip");
  assert.equal(alertSound(vip), "chat.vip");
  assert.equal(notificationDecision(allowed, "dnd", mention(true), NOW, true), "vip");

  assert.equal(notificationDecision(allowed, "dnd", mention(false, true), NOW, true), "silent");
  assert.equal(notificationDecision(allowed, "dnd", mention(false, false, true), NOW, true), "silent");
  assert.equal(notificationDecision(allowed, "dnd", mention(false), NOW, true), "silent");
});

test("switching the close friends exception off brings back full silence", () => {
  const closed = settings(false);
  assert.equal(notificationDecision(closed, "dnd", DM, NOW, true), "silent");
  assert.equal(notificationDecision(closed, "dnd", mention(true), NOW, true), "silent");
  const legacy = settings(true);
  delete (legacy.ui as { dnd_allow_close_friends?: boolean }).dnd_allow_close_friends;
  assert.equal(notificationDecision(legacy, "dnd", DM, NOW, true), "vip");
});

test("outside do not disturb everyone follows the usual rule and plays the message sound", () => {
  const allowed = settings(true);
  for (const status of ["online", "idle", "offline"] as const) {
    assert.equal(notificationDecision(allowed, status, DM, NOW, false), "normal");
    assert.equal(notificationDecision(allowed, status, DM, NOW, true), "normal");
    assert.equal(notificationDecision(allowed, status, mention(false), NOW, true), "silent");
  }
  assert.equal(alertSound("normal"), "chat.message");
  assert.equal(alertSound("normal", true), "chat.mention");
  assert.equal(alertSound("vip", true), "chat.vip");
  assert.equal(alertSound("silent"), null);
  assert.equal(alertSound("silent", true), null);
});

test("explicit mutes and the nothing level still apply to close friends", () => {
  const muted = settings(true, [
    { scope: "channel", scope_id: "110", level: "mentions", muted_until: NOW + 60, suppress_everyone: false },
  ]);
  assert.equal(notificationDecision(muted, "dnd", mention(true), NOW, true), "silent");
  assert.equal(notificationDecision(muted, "dnd", DM, NOW, true), "vip");
  const nothing = settings(true, [
    { scope: "global", scope_id: null, level: "nothing", muted_until: null, suppress_everyone: false },
  ]);
  assert.equal(notificationDecision(nothing, "dnd", DM, NOW, true), "silent");
  const pause = settings(true, [
    { scope: "global", scope_id: null, level: "all", muted_until: NOW + 5, suppress_everyone: false },
  ]);
  assert.equal(notificationDecision(pause, "dnd", DM, NOW, true), "silent");
  assert.equal(notificationDecision(pause, "dnd", DM, NOW + 10, true), "vip");
});
