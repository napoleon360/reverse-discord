import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import {
  INACTIVE_DAY_CHOICES,
  LEAVE_GROUPS_MAX,
  LEAVE_REASONS,
  ONLINE_ALERTS_MAX,
  STATE_NOTES,
  SUMMARY_TUNING_BOUNDS,
  alertText,
  batches,
  countLabel,
  groupTitle,
  inactivityLabel,
  onlineAlertsFull,
  periodLabel,
  remainingGroups,
  tuningValid,
} from "../src/lib/socialText.ts";
import { missedAnchor, summarizedChannel } from "../src/lib/summaryRules.ts";
import type { Channel, Guild, User } from "../src/lib/api.ts";

const DAY = 86_400_000;

function user(id: string, username: string, display: string | null = null): User {
  return { id, username, display_name: display } as User;
}

function channel(patch: Partial<Channel> = {}): Channel {
  return { id: "10", guild_id: "1", name: "général", kind: "text", parent_id: null, position: 0, ...patch };
}

const ENABLED: Guild[] = [{ id: "1", name: "Résumés", owner_id: "5", summaries_enabled: true }];

test("a channel is summarized only in an enabled guild, as a plain text channel", () => {
  assert.equal(summarizedChannel(channel(), ENABLED), true);
  assert.equal(summarizedChannel(null, ENABLED), false);
  assert.equal(summarizedChannel(channel(), [{ ...ENABLED[0], summaries_enabled: false }]), false);
  assert.equal(summarizedChannel(channel(), [{ id: "2", name: "Autre", owner_id: "5", summaries_enabled: true }]), false);
  assert.equal(summarizedChannel(channel({ summaries_disabled: true }), ENABLED), false);
  assert.equal(summarizedChannel(channel({ default_spoiler: true }), ENABLED), false);
  for (const kind of ["voice", "forum", "media", "category"] as const) {
    assert.equal(summarizedChannel(channel({ kind }), ENABLED), false, kind);
  }
});

test("the missed banner needs a summarized channel, the setting and a real read marker", () => {
  assert.equal(missedAnchor(true, true, "123"), "123");
  assert.equal(missedAnchor(false, true, "123"), null);
  assert.equal(missedAnchor(true, false, "123"), null);
  assert.equal(missedAnchor(true, true, null), null);
  assert.equal(missedAnchor(true, true, "0"), null);
});

test("friend alerts group simultaneous connections into one notification", () => {
  assert.deepEqual(alertText(["Bob"]), {
    title: "Bob est en ligne",
    body: "Vous avez demandé à être averti de sa connexion.",
  });
  assert.equal(alertText(["Bob", "Carole"]).title, "Bob et Carole sont en ligne");
  assert.deepEqual(alertText(["Bob", "Carole", "Dan"]), {
    title: "3 amis viennent de se connecter",
    body: "Bob, Carole et Dan sont en ligne.",
  });
  assert.equal(alertText(["A", "B", "C", "D", "E"]).body, "A, B et 3 autres sont en ligne.");
  assert.equal(alertText([]).title, "Un ami est en ligne");
});

test("the watch list stops at its ceiling but keeps friends already watched", () => {
  const full = Array.from({ length: ONLINE_ALERTS_MAX }, (_, index) => String(index + 1));
  assert.equal(onlineAlertsFull(full, "999"), true);
  assert.equal(onlineAlertsFull(full, "7"), false);
  assert.equal(onlineAlertsFull(full.slice(1), "999"), false);
});

test("summary tuning bounds match the server", () => {
  const good = { summary_window_minutes: 60, summary_burst_messages: 25, summary_retention_days: 30 };
  assert.equal(tuningValid(good), true);
  assert.deepEqual(SUMMARY_TUNING_BOUNDS, {
    summary_window_minutes: [10, 1440],
    summary_burst_messages: [10, 500],
    summary_retention_days: [1, 365],
  });
  for (const broken of [
    { ...good, summary_window_minutes: 9 },
    { ...good, summary_window_minutes: 1441 },
    { ...good, summary_burst_messages: 501 },
    { ...good, summary_retention_days: 0 },
    { ...good, summary_retention_days: 2.5 },
    { ...good, summary_burst_messages: Number.NaN },
  ]) {
    assert.equal(tuningValid(broken), false, JSON.stringify(broken));
  }
});

test("periods, counts and inactivity read naturally in French", () => {
  const now = new Date(2026, 11, 13, 18, 0);
  const sameDay = periodLabel(new Date(2026, 11, 13, 14, 2).getTime(), new Date(2026, 11, 13, 14, 37).getTime(), "fr-FR", now);
  assert.equal(sameDay, "Aujourd'hui, 14:02 – 14:37");
  const overnight = periodLabel(new Date(2026, 11, 12, 23, 40).getTime(), new Date(2026, 11, 13, 0, 20).getTime(), "fr-FR", now);
  assert.match(overnight, /^12 déc\.?, 23:40 – aujourd'hui, 00:20$/);
  const lastYear = periodLabel(new Date(2025, 5, 1, 9, 0).getTime(), new Date(2025, 5, 1, 9, 30).getTime(), "fr-FR", now);
  assert.match(lastYear, /2025/);
  assert.equal(countLabel(1, "message", "messages"), "1 message");
  assert.equal(countLabel(1200, "message", "messages").replace(/\s/g, " "), "1 200 messages");
  const end = Date.UTC(2026, 11, 13);
  assert.equal(inactivityLabel(end - 3 * 60 * 60 * 1000, end), "aujourd'hui");
  assert.equal(inactivityLabel(end - DAY, end), "il y a 1 jour");
  assert.equal(inactivityLabel(end - 45 * DAY, end), "il y a 45 jours");
  assert.equal(inactivityLabel(end - 95 * DAY, end), "il y a 3 mois");
  assert.equal(inactivityLabel(end - 400 * DAY, end), "il y a 1 an");
  assert.equal(inactivityLabel(end - 800 * DAY, end), "il y a 2 ans");
  assert.equal(inactivityLabel(end + DAY, end), "aujourd'hui");
});

test("group titles fall back to the other members and never show the viewer", () => {
  const members = [user("1", "alice"), user("2", "bob", "Bob"), user("3", "carole")];
  assert.equal(groupTitle({ name: "Projet", recipients: members }, "1"), "Projet");
  assert.equal(groupTitle({ name: "  ", recipients: members }, "1"), "Bob, carole");
  assert.equal(groupTitle({ name: null, recipients: [user("1", "alice")] }, "1"), "Groupe sans autre membre");
});

test("bulk leave is split into calls of one hundred groups at most", () => {
  const ids = Array.from({ length: 250 }, (_, index) => String(index));
  const split = batches(ids, LEAVE_GROUPS_MAX);
  assert.deepEqual(split.map((batch) => batch.length), [100, 100, 50]);
  assert.deepEqual(split.flat(), ids);
  assert.deepEqual(batches([], LEAVE_GROUPS_MAX), []);
  assert.equal(remainingGroups(12, 5), 7);
  assert.equal(remainingGroups(3, 5), 0);
  assert.deepEqual([...INACTIVE_DAY_CHOICES], [30, 60, 90]);
});

test("every refusal and state has a French explanation using vous", () => {
  assert.deepEqual(Object.keys(STATE_NOTES).sort(), ["channel_off", "guild_off", "spoiler", "unavailable", "unsupported"]);
  assert.deepEqual(Object.keys(LEAVE_REASONS).sort(), ["failed", "not_found", "not_group"]);
  for (const text of [...Object.values(STATE_NOTES), ...Object.values(LEAVE_REASONS)]) {
    assert.doesNotMatch(text, /\btu\b|\bton\b|\bta\b|\btes\b/i, text);
    assert.doesNotMatch(text, /undefined|NaN/, text);
  }
});

const read = (path: string): string => readFileSync(new URL(path, import.meta.url), "utf8");

test("new screens stay out of the startup chunk", () => {
  const app = read("../src/App.svelte");
  assert.match(app, /import\("\.\/components\/TopicsPanel\.svelte"\)/);
  assert.match(app, /import\("\.\/components\/MissedTopics\.svelte"\)/);
  assert.doesNotMatch(app, /^\s*import \w+ from "\.\/components\/(TopicsPanel|MissedTopics|InactiveGroupsModal)\.svelte"/m);
  const layers = read("../src/components/GlobalLayers.svelte");
  assert.match(layers, /import\("\.\/InactiveGroupsModal\.svelte"\)/);
  const settings = read("../src/components/AccountSettings.svelte");
  assert.match(settings, /import\("\.\/OnlineAlertsSettings\.svelte"\)/);
  const guild = read("../src/components/GuildSettings.svelte");
  assert.match(guild, /import\("\.\/GuildSummaries\.svelte"\)/);
  const store = read("../src/lib/store.ts");
  assert.match(store, /import\("\.\/friendAlerts"\)/);
  const menus = read("../src/lib/menus.ts");
  assert.match(menus, /M'avertir quand cette personne se connecte/);
  assert.match(menus, /import\("\.\/onlineAlerts"\)/);
  assert.match(menus, /Quitter sans prévenir le groupe/);
});

test("leave notices never count as unread nor notify", () => {
  const store = read("../src/lib/store.ts");
  const branch = store.indexOf("if (message.group_event !== undefined) {");
  const notify = store.indexOf("const decision = notificationAlert(", branch);
  const unread = store.indexOf("mark.unreadCount += 1;", branch);
  assert.ok(branch > 0 && notify > branch && unread > branch);
  assert.match(store.slice(branch, unread), /return;\n {2}\}/);
  const conversation = read("../src/components/DmConversation.svelte");
  assert.match(conversation, /a quitté le groupe\./);
});
