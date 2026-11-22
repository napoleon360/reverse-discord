import assert from "node:assert/strict";
import { test } from "node:test";
import { notificationDecision, reminderDecision } from "../src/lib/notifyRule.ts";
import type { NotifyContext } from "../src/lib/notifyRule.ts";
import type { NotificationSetting, UserSettings } from "../src/lib/api.ts";
import {
  EPHEMERAL_CHOICES,
  badgeLabel,
  inboxCount,
  isEphemeralTtl,
  remainingLabel,
  remainingTitle,
  stripSilentPrefix,
  unseenReminders,
} from "../src/lib/signature.ts";
import {
  REMINDER_HORIZON_SECS,
  localInputValue,
  parseLocalInput,
  reminderPresets,
  reminderTimeIssue,
  sortReminders,
  tomorrowAtNine,
  whenLabel,
} from "../src/lib/reminderTimes.ts";
import { SOUND_EVENTS, SOUND_LABELS, soundSignature } from "../src/lib/soundfx.ts";

const NOW = 1_800_000_000;

function settings(notifications: NotificationSetting[] = []): UserSettings {
  return {
    ui: {
      theme: "dark",
      font_scale: 100,
      ptt_enabled: false,
      ptt_key: "Backquote",
      ptt_release_ms: 200,
      vad_threshold: 0.02,
      dnd_allow_close_friends: true,
      updated_at: null,
    },
    notifications,
  } as UserSettings;
}

const MENTION: NotifyContext = {
  kind: "channel",
  guildId: "1",
  channelId: "2",
  personal: true,
  role: false,
  everyone: false,
};

test("the @silent prefix is recognised at the start only, in any case, and stripped", () => {
  assert.deepEqual(stripSilentPrefix("@silent chut"), { text: "chut", silent: true });
  assert.deepEqual(stripSilentPrefix("  @SILENT   chut  "), { text: "chut  ", silent: true });
  assert.deepEqual(stripSilentPrefix("@silent"), { text: "", silent: true });
  assert.deepEqual(stripSilentPrefix("@silent\nligne"), { text: "ligne", silent: true });
  assert.deepEqual(stripSilentPrefix("@silently"), { text: "@silently", silent: false });
  assert.deepEqual(stripSilentPrefix("salut @silent"), { text: "salut @silent", silent: false });
  assert.deepEqual(stripSilentPrefix("@sil"), { text: "@sil", silent: false });
});

test("silent messages never alert, not even a close friend in do not disturb", () => {
  const quiet: NotifyContext = { ...MENTION, silent: true };
  assert.equal(notificationDecision(settings(), "online", MENTION, NOW, false), "normal");
  assert.equal(notificationDecision(settings(), "online", quiet, NOW, false), "silent");
  assert.equal(notificationDecision(settings(), "dnd", MENTION, NOW, true), "vip");
  assert.equal(notificationDecision(settings(), "dnd", quiet, NOW, true), "silent");
  assert.equal(notificationDecision(settings(), "dnd", { kind: "dm" }, NOW, true), "vip");
  assert.equal(notificationDecision(settings(), "dnd", { kind: "dm", silent: true }, NOW, true), "silent");
  assert.equal(notificationDecision(settings(), "idle", { kind: "dm", silent: true }, NOW, false), "silent");
});

test("reminders ring unless do not disturb or a global pause is on", () => {
  assert.equal(reminderDecision(settings(), "online", NOW), "normal");
  assert.equal(reminderDecision(settings(), "idle", NOW), "normal");
  assert.equal(reminderDecision(settings(), "dnd", NOW), "silent");
  const paused = settings([
    { scope: "global", scope_id: null, level: "all", muted_until: NOW + 60, suppress_everyone: false },
  ]);
  assert.equal(reminderDecision(paused, "online", NOW), "silent");
  assert.equal(reminderDecision(paused, "online", NOW + 61), "normal");
  const channelMuted = settings([
    { scope: "channel", scope_id: "2", level: "nothing", muted_until: NOW + 60, suppress_everyone: false },
  ]);
  assert.equal(reminderDecision(channelMuted, "online", NOW), "normal");
});

test("disappearing delays are the three allowed ones and their countdown reads naturally", () => {
  assert.deepEqual(
    EPHEMERAL_CHOICES.map((choice) => choice.secs),
    [300, 3600, 86400],
  );
  assert.ok(EPHEMERAL_CHOICES.every((choice) => isEphemeralTtl(choice.secs)));
  assert.equal(isEphemeralTtl(60), false);
  assert.equal(isEphemeralTtl("300"), false);
  assert.equal(remainingLabel(NOW + 10, NOW), "moins d'une minute");
  assert.equal(remainingLabel(NOW - 10, NOW), "moins d'une minute");
  assert.equal(remainingLabel(NOW + 300, NOW), "5 min");
  assert.equal(remainingLabel(NOW + 61, NOW), "2 min");
  assert.equal(remainingLabel(NOW + 3600, NOW), "1 h");
  assert.equal(remainingLabel(NOW + 3600 + 30 * 60, NOW), "1 h 30");
  assert.equal(remainingLabel(NOW + 2 * 3600 - 20, NOW), "2 h");
  assert.equal(remainingLabel(NOW + 86400, NOW), "24 h");
  assert.match(remainingTitle(NOW + 300, NOW), /disparaît dans 5 min/u);
});

test("quick reminder times land in the future and tomorrow means nine in the morning", () => {
  const morning = new Date(2026, 10, 22, 16, 45, 30).getTime();
  const presets = reminderPresets(morning);
  const now = Math.floor(morning / 1000);
  assert.deepEqual(
    presets.map((preset) => preset.key),
    ["15m", "1h", "3h", "tomorrow"],
  );
  assert.equal(presets[0].at, now + 900);
  assert.equal(presets[1].at, now + 3600);
  assert.equal(presets[2].at, now + 10800);
  const tomorrow = new Date(tomorrowAtNine(morning) * 1000);
  assert.equal(tomorrow.getDate(), 23);
  assert.equal(tomorrow.getHours(), 9);
  assert.equal(tomorrow.getMinutes(), 0);
  const endOfMonth = new Date(tomorrowAtNine(new Date(2026, 10, 30, 23, 30).getTime()) * 1000);
  assert.equal(endOfMonth.getMonth(), 11);
  assert.equal(endOfMonth.getDate(), 1);
  for (const preset of presets) {
    assert.equal(reminderTimeIssue(preset.at, now), null);
  }
  assert.notEqual(reminderTimeIssue(now, now), null);
  assert.notEqual(reminderTimeIssue(now - 5, now), null);
  assert.notEqual(reminderTimeIssue(now + REMINDER_HORIZON_SECS + 1, now), null);
  assert.notEqual(reminderTimeIssue(Number.NaN, now), null);
});

test("custom times round trip through the datetime field and read in French", () => {
  const at = Math.floor(new Date(2026, 10, 23, 9, 5).getTime() / 1000);
  assert.equal(localInputValue(at), "2026-11-23T09:05");
  assert.equal(parseLocalInput("2026-11-23T09:05"), at);
  assert.equal(parseLocalInput("demain"), null);
  assert.equal(parseLocalInput(""), null);
  const today = new Date(2026, 10, 22, 12, 0).getTime();
  assert.match(whenLabel(at, today), /^demain à 09:05$/u);
  assert.match(whenLabel(Math.floor(new Date(2026, 10, 22, 18, 30).getTime() / 1000), today), /^aujourd'hui à 18:30$/u);
  assert.match(whenLabel(Math.floor(new Date(2026, 10, 21, 8, 0).getTime() / 1000), today), /^hier à 08:00$/u);
  assert.match(whenLabel(Math.floor(new Date(2026, 11, 25, 8, 0).getTime() / 1000), today), /^le 25 décembre à 08:00$/u);
});

test("the inbox lists fired reminders first and counts mentions, direct messages and fresh reminders", () => {
  const listed = [
    { id: "1", fired: false, remind_at: NOW + 500 },
    { id: "2", fired: true, remind_at: NOW - 100 },
    { id: "3", fired: false, remind_at: NOW + 100 },
    { id: "4", fired: true, remind_at: NOW - 10 },
  ];
  assert.deepEqual(
    sortReminders(listed).map((reminder) => reminder.id),
    ["4", "2", "3", "1"],
  );
  assert.equal(unseenReminders(listed, 0), 2);
  assert.equal(unseenReminders(listed, NOW - 50), 1);
  assert.equal(unseenReminders(listed, NOW), 0);
  const marks = {
    "10": { mentionCount: 2, unreadCount: 0 },
    "11": { mentionCount: 0, unreadCount: 7 },
    "40": { mentionCount: 0, unreadCount: 3 },
  };
  assert.equal(inboxCount(marks, new Set(["40"]), listed, NOW - 50), 2 + 3 + 1);
  assert.equal(inboxCount({}, new Set(), [], 0), 0);
  assert.equal(badgeLabel(7), "7");
  assert.equal(badgeLabel(100), "99+");
});

test("the reminder chime is a seventeenth sound with its own signature", () => {
  assert.ok(SOUND_EVENTS.includes("reminder"));
  assert.ok(SOUND_LABELS.reminder.length > 0);
  const signatures = SOUND_EVENTS.map((event) => soundSignature("crystal", event));
  assert.equal(new Set(signatures).size, SOUND_EVENTS.length);
});
