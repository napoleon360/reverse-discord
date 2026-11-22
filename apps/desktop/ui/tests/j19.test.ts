import assert from "node:assert/strict";
import { test } from "node:test";
import {
  channelFull,
  layeredOverwrites,
  lockedChannelIds,
  occupancyLabel,
} from "../src/lib/channelAccess.ts";
import {
  SLOWMODE_CHOICES,
  SLOWMODE_MAX,
  USER_LIMIT_MAX,
  boundedSetting,
  formatCountdown,
  formatSlowmode,
  slowmodeLeft,
} from "../src/lib/channelSettings.ts";
import { MENU_MARGIN, placeMenu, placeSubmenu, stepIndex } from "../src/lib/menuLayout.ts";
import { messageLink, messageLinkTarget, messagePathTarget } from "../src/lib/messageLinks.ts";

const SERVER = "https://pi.tailnet.ts.net";
const VIEWPORT = { width: 1280, height: 720 };
const VIEW = 1;
const SEND = 2;

test("message links name the guild, the channel and the message", () => {
  assert.equal(messageLink(SERVER, "10", "20", "30"), `${SERVER}/channels/10/20/30`);
  assert.equal(messageLink(`${SERVER}//`, null, "20", "30"), `${SERVER}/channels/@me/20/30`);
  assert.deepEqual(messagePathTarget("/channels/10/20/30"), {
    guildId: "10",
    channelId: "20",
    messageId: "30",
  });
  assert.deepEqual(messagePathTarget("/channels/@me/20/30/"), {
    guildId: null,
    channelId: "20",
    messageId: "30",
  });
  for (const path of [
    "/",
    "/channels/10/20",
    "/channels/10/20/30/40",
    "/channels/abc/20/30",
    "/channels/10/20/3x",
    "/invite/abcdef",
    "/api/v1/channels/10/20/30",
    `/channels/10/20/${"9".repeat(21)}`,
  ]) {
    assert.equal(messagePathTarget(path), null, path);
  }
});

test("only links of the current server are followed inside the application", () => {
  assert.deepEqual(messageLinkTarget(`${SERVER}/channels/10/20/30`, SERVER), {
    guildId: "10",
    channelId: "20",
    messageId: "30",
  });
  assert.deepEqual(messageLinkTarget(`  ${SERVER}/channels/@me/20/30?x=1#y `, `${SERVER}/`), {
    guildId: null,
    channelId: "20",
    messageId: "30",
  });
  assert.equal(messageLinkTarget("https://evil.example/channels/10/20/30", SERVER), null);
  assert.equal(messageLinkTarget("http://pi.tailnet.ts.net/channels/10/20/30", SERVER), null);
  assert.equal(messageLinkTarget("javascript:alert(1)", SERVER), null);
  assert.equal(messageLinkTarget("pas un lien", SERVER), null);
  assert.equal(messageLinkTarget(`${SERVER}/channels/10/20/30`, "pas une adresse"), null);
  assert.equal(messageLinkTarget(`${SERVER}/invite/abcdef`, SERVER), null);
});

test("a menu opens at the pointer and flips to stay inside the viewport", () => {
  const menu = { width: 220, height: 300 };
  assert.deepEqual(placeMenu({ x: 100, y: 120 }, menu, VIEWPORT), { left: 100, top: 120 });
  assert.deepEqual(placeMenu({ x: 1200, y: 120 }, menu, VIEWPORT), { left: 980, top: 120 });
  assert.deepEqual(placeMenu({ x: 100, y: 600 }, menu, VIEWPORT), { left: 100, top: 300 });
  assert.deepEqual(placeMenu({ x: 1270, y: 715 }, menu, VIEWPORT), { left: 1050, top: 412 });
  assert.deepEqual(placeMenu({ x: 2, y: 3 }, menu, VIEWPORT), { left: MENU_MARGIN, top: MENU_MARGIN });
  const tall = placeMenu({ x: 100, y: 400 }, { width: 220, height: 900 }, VIEWPORT);
  assert.deepEqual(tall, { left: 100, top: MENU_MARGIN });
  const narrow = placeMenu({ x: 150, y: 10 }, menu, { width: 200, height: 720 });
  assert.equal(narrow.left, MENU_MARGIN);
});

test("a submenu opens beside its item, on the side that has room", () => {
  const menu = { width: 200, height: 240 };
  const item = { left: 100, top: 200, right: 320, bottom: 232 };
  assert.deepEqual(placeSubmenu(item, menu, VIEWPORT), { left: 320, top: 200 });
  const nearEdge = { left: 1000, top: 200, right: 1220, bottom: 232 };
  assert.deepEqual(placeSubmenu(nearEdge, menu, VIEWPORT), { left: 800, top: 200 });
  const low = { left: 100, top: 650, right: 320, bottom: 682 };
  assert.deepEqual(placeSubmenu(low, menu, VIEWPORT), { left: 320, top: 472 });
  const cramped = placeSubmenu({ left: 20, top: 10, right: 240, bottom: 42 }, menu, {
    width: 300,
    height: 720,
  });
  assert.equal(cramped.left, 92);
});

test("arrow keys cycle through the menu items", () => {
  assert.equal(stepIndex(4, -1, "ArrowDown"), 0);
  assert.equal(stepIndex(4, -1, "ArrowUp"), 3);
  assert.equal(stepIndex(4, 3, "ArrowDown"), 0);
  assert.equal(stepIndex(4, 0, "ArrowUp"), 3);
  assert.equal(stepIndex(4, 1, "ArrowDown"), 2);
  assert.equal(stepIndex(4, 2, "Home"), 0);
  assert.equal(stepIndex(4, 0, "End"), 3);
  assert.equal(stepIndex(4, 0, "Enter"), null);
  assert.equal(stepIndex(0, -1, "ArrowDown"), null);
});

test("slowmode durations and countdowns are readable", () => {
  assert.equal(SLOWMODE_CHOICES[0].seconds, 0);
  assert.equal(SLOWMODE_CHOICES[SLOWMODE_CHOICES.length - 1].seconds, SLOWMODE_MAX);
  assert.ok(SLOWMODE_CHOICES.every((choice, index) => index === 0 || choice.seconds > SLOWMODE_CHOICES[index - 1].seconds));
  assert.equal(formatSlowmode(0), "désactivé");
  assert.equal(formatSlowmode(5), "5 s");
  assert.equal(formatSlowmode(90), "1 min 30 s");
  assert.equal(formatSlowmode(21_600), "6 h");
  assert.equal(formatSlowmode(3_665), "1 h 1 min 5 s");
  assert.equal(slowmodeLeft(undefined, 1_000), 0);
  assert.equal(slowmodeLeft(900, 1_000), 0);
  assert.equal(slowmodeLeft(1_000, 1_000), 0);
  assert.equal(slowmodeLeft(1_001, 1_000), 1);
  assert.equal(slowmodeLeft(6_000, 1_000), 5);
  assert.equal(slowmodeLeft(5_200, 1_000), 5);
  assert.equal(formatCountdown(5), "0:05");
  assert.equal(formatCountdown(125), "2:05");
  assert.equal(formatCountdown(3_725), "1:02:05");
  assert.equal(formatCountdown(-3), "0:00");
});

test("channel settings are bounded and the voice counter shows only a real limit", () => {
  assert.equal(boundedSetting(12.9, USER_LIMIT_MAX), 12);
  assert.equal(boundedSetting(150, USER_LIMIT_MAX), USER_LIMIT_MAX);
  assert.equal(boundedSetting(-4, USER_LIMIT_MAX), 0);
  assert.equal(boundedSetting(Number.NaN, SLOWMODE_MAX), 0);
  assert.equal(boundedSetting(99_999, SLOWMODE_MAX), SLOWMODE_MAX);
  assert.equal(occupancyLabel(2, 5), "2/5");
  assert.equal(occupancyLabel(0, 5), "0/5");
  assert.equal(occupancyLabel(3, 0), null);
  assert.equal(occupancyLabel(3, undefined), null);
  assert.equal(channelFull(5, 5), true);
  assert.equal(channelFull(6, 5), true);
  assert.equal(channelFull(4, 5), false);
  assert.equal(channelFull(40, 0), false);
  assert.equal(channelFull(40, undefined), false);
});

test("a channel inherits the overwrites of its category and refines them per target", () => {
  const inherited = [
    { channel_id: "9", target_id: "1", allow: 0, deny: VIEW },
    { channel_id: "9", target_id: "30", allow: VIEW | SEND, deny: 0 },
  ];
  assert.deepEqual(layeredOverwrites("10", inherited, []), [
    { channel_id: "10", target_id: "1", allow: 0, deny: VIEW },
    { channel_id: "10", target_id: "30", allow: VIEW | SEND, deny: 0 },
  ]);
  const own = [
    { channel_id: "10", target_id: "30", allow: 0, deny: SEND },
    { channel_id: "10", target_id: "31", allow: SEND, deny: 0 },
  ];
  assert.deepEqual(layeredOverwrites("10", inherited, own), [
    { channel_id: "10", target_id: "1", allow: 0, deny: VIEW },
    { channel_id: "10", target_id: "30", allow: VIEW, deny: SEND },
    { channel_id: "10", target_id: "31", allow: SEND, deny: 0 },
  ]);
  assert.deepEqual(layeredOverwrites("10", [], own), own);
});

test("a private category locks its channels unless one reopens itself", () => {
  const channels = [
    { id: "9", parent_id: null },
    { id: "10", parent_id: "9" },
    { id: "11", parent_id: "9" },
    { id: "12", parent_id: null },
    { id: "13", parent_id: null },
  ];
  const overwrites = [
    { channel_id: "9", target_id: "1", allow: 0, deny: VIEW },
    { channel_id: "11", target_id: "1", allow: VIEW, deny: 0 },
    { channel_id: "13", target_id: "1", allow: 0, deny: VIEW | SEND },
    { channel_id: "12", target_id: "40", allow: 0, deny: VIEW },
  ];
  assert.deepEqual(lockedChannelIds("1", channels, overwrites), ["9", "10", "13"]);
  assert.deepEqual(lockedChannelIds("1", channels, []), []);
});
