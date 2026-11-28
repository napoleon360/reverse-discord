import assert from "node:assert/strict";
import test from "node:test";
import { channelPathTarget, messagePathTarget } from "../src/lib/messageLinks.ts";
import { placeMenu, placeSubmenu } from "../src/lib/menuLayout.ts";
import { MUTE_FOREVER_AT, muteEndText, muteUntilLabel } from "../src/lib/muteTimes.ts";
import { isMuted, notificationDecision } from "../src/lib/notifyRule.ts";
import type { NotificationSetting, UserSettings } from "../src/lib/api.ts";

const SETTINGS: UserSettings = {
  ui: {
    theme: "dark",
    font_scale: 100,
    ptt_enabled: false,
    ptt_key: "Backquote",
    ptt_release_ms: 200,
    vad_threshold: 0.02,
  } as UserSettings["ui"],
  notifications: [],
};

function dmMute(dmId: string, until: number | null): NotificationSetting {
  return { scope: "dm", scope_id: dmId, level: "mentions", muted_until: until, suppress_everyone: false };
}

function unix(year: number, month: number, day: number, hours: number, minutes: number): number {
  return Math.floor(new Date(year, month - 1, day, hours, minutes).getTime() / 1000);
}

test("a dm mute silences only its conversation and expires by itself", () => {
  const settings: UserSettings = { ...SETTINGS, notifications: [dmMute("40", 1_000)] };
  assert.equal(notificationDecision(settings, "online", { kind: "dm", dmId: "40" }, 900, false), "silent");
  assert.equal(notificationDecision(settings, "online", { kind: "dm", dmId: "41" }, 900, false), "normal");
  assert.equal(notificationDecision(settings, "online", { kind: "dm", dmId: "40" }, 1_000, false), "normal");
  assert.equal(notificationDecision(settings, "online", { kind: "dm" }, 900, false), "normal");
  assert.equal(isMuted(dmMute("40", null), 0), false);
  assert.equal(isMuted(dmMute("40", MUTE_FOREVER_AT), 1_800_000_000), true);
  const channel = {
    kind: "channel" as const,
    guildId: "10",
    channelId: "40",
    personal: true,
    role: false,
    everyone: false,
  };
  assert.equal(notificationDecision(settings, "online", channel, 900, false), "normal", "a dm row never mutes a channel");
});

test("mute ends read as a clock time, tomorrow, a date or until reactivation", () => {
  const now = unix(2026, 11, 28, 10, 5);
  assert.equal(muteEndText(unix(2026, 11, 28, 10, 20), now), "jusqu'à 10:20");
  assert.equal(muteEndText(unix(2026, 11, 29, 2, 5), now), "jusqu'à demain 02:05");
  assert.equal(muteEndText(unix(2026, 12, 3, 18, 0), now), "jusqu'au 03/12 à 18:00");
  assert.equal(muteEndText(MUTE_FOREVER_AT, now), "jusqu'à réactivation");
  assert.equal(muteUntilLabel(unix(2026, 11, 28, 11, 5), now), "Son coupé jusqu'à 11:05");
  assert.equal(muteUntilLabel(now, now), null, "an expired mute shows nothing");
  assert.equal(muteUntilLabel(null, now), null);
  assert.equal(muteUntilLabel(MUTE_FOREVER_AT, now), "Son coupé jusqu'à réactivation");
});

test("channel links have two segments and never shadow message links", () => {
  assert.deepEqual(channelPathTarget("/channels/10/20"), { guildId: "10", channelId: "20" });
  assert.deepEqual(channelPathTarget("/channels/10/20/"), { guildId: "10", channelId: "20" });
  for (const path of ["/channels/@me/20", "/channels/10/20/30", "/channels/10", "/channels/1x/20", "/"]) {
    assert.equal(channelPathTarget(path), null, path);
  }
  assert.equal(messagePathTarget("/channels/10/20"), null);
  assert.deepEqual(messagePathTarget("/channels/10/20/30"), { guildId: "10", channelId: "20", messageId: "30" });
});

test("menus and their submenus stay inside the viewport", () => {
  const viewport = { width: 800, height: 600 };
  const menu = { width: 220, height: 400 };
  for (const anchor of [
    { x: 790, y: 590 },
    { x: 0, y: 0 },
    { x: 400, y: 599 },
    { x: 799, y: 10 },
  ]) {
    const placed = placeMenu(anchor, menu, viewport);
    assert.ok(placed.left >= 8 && placed.left + menu.width <= viewport.width - 8, JSON.stringify(anchor));
    assert.ok(placed.top >= 8 && placed.top + menu.height <= viewport.height - 8, JSON.stringify(anchor));
  }
  const tall = placeMenu({ x: 100, y: 100 }, { width: 200, height: 900 }, viewport);
  assert.equal(tall.top, 8, "a menu taller than the viewport starts at the margin and scrolls");
  const branch = placeSubmenu({ left: 560, top: 500, right: 780, bottom: 532 }, { width: 200, height: 220 }, viewport);
  assert.ok(branch.left + 200 <= 792 && branch.left >= 8);
  assert.equal(branch.left, 360, "no room on the right: the submenu opens on the left");
  assert.ok(branch.top + 220 <= 592);
});
