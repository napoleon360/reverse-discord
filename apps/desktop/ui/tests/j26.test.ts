import assert from "node:assert/strict";
import { test } from "node:test";
import {
  NO_RICH,
  activeStatus,
  activityLabel,
  presenceLine,
  readActivities,
  readCustomStatus,
  readRich,
  statusLine,
} from "../src/lib/richPresence.ts";
import type { UserActivity } from "../src/lib/richPresence.ts";
import { draftStatus, expiryLabel, statusDraftIssue, statusExpiry } from "../src/lib/statusChoices.ts";
import {
  activityHeading,
  activityIcon,
  activitySubtitle,
  activityTitle,
  elapsedLabel,
  formatClock,
  progressOf,
} from "../src/lib/activityView.ts";
import {
  beginSession,
  planSession,
  readSavedSession,
  restorePlan,
  sessionSummary,
} from "../src/lib/gameSessionPlan.ts";
import type { SessionKnobs } from "../src/lib/gameSessionPlan.ts";
import {
  DEFAULT_ACTIVITY,
  DEFAULT_SESSION,
  GAME_PRESETS,
  addGame,
  normalizeActivity,
  onActivityPrefs,
  presetChoices,
  storeActivity,
  watchedGames,
} from "../src/lib/activityPrefs.ts";

const NOW_MS = 1_800_000_000_000;

function track(overrides: Partial<UserActivity> = {}): UserActivity {
  return {
    kind: "listening",
    name: "Spotify",
    details: "Song 2",
    state: "Blur",
    started_at: NOW_MS - 30_000,
    ends_at: NOW_MS + 92_000,
    app_icon_hint: "spotify",
    ...overrides,
  };
}

function knobs(overrides: Partial<SessionKnobs> = {}): SessionKnobs {
  return {
    status: "online",
    dndAllowCloseFriends: false,
    overlayEnabled: false,
    soundVolume: 100,
    inputProfile: null,
    pttEnabled: false,
    pushToTalk: false,
    ...overrides,
  };
}

const EVERYTHING = { ...DEFAULT_SESSION, enabled: true, pushToTalk: true };

test("presence frames are read defensively and offline hides everything", () => {
  const rich = readRich({
    status: "online",
    custom_status: { text: "  En raid  ", emoji: "🎮", expires_at: 1_800_000_600 },
    activities: [
      { kind: "playing", name: "Elden Ring", started_at: NOW_MS - 60_000, app_icon_hint: "game" },
      { kind: "competing", name: "Inconnu" },
      { kind: "listening", name: "Spotify", app_icon_hint: "https://evil.example/i.png" },
      { kind: "watching" },
    ],
  });
  assert.equal(rich.customStatus?.text, "En raid");
  assert.equal(rich.customStatus?.emoji, "🎮");
  assert.deepEqual(
    rich.activities.map((activity) => [activity.kind, activity.name, activity.app_icon_hint]),
    [
      ["playing", "Elden Ring", "game"],
      ["listening", "Spotify", null],
    ],
  );
  assert.equal(readRich({ status: "offline", custom_status: { text: "caché" } }), NO_RICH);
  assert.equal(readRich({ status: "online" }), NO_RICH);
  assert.equal(readRich(null), NO_RICH);
  assert.equal(readCustomStatus({ text: " ", emoji: "" }), null);
  assert.equal(readCustomStatus({ text: "a".repeat(200) })?.text?.length, 128);
  assert.equal(readActivities(Array.from({ length: 9 }, () => ({ kind: "playing", name: "Jeu" }))).length, 4);
  assert.deepEqual(readActivities("pas une liste"), []);
});

test("the member line prefers the activity, then an unexpired custom status", () => {
  const status = { text: "En raid", emoji: "🎮", expires_at: 1_800_000_600 };
  assert.equal(statusLine(status), "🎮 En raid");
  assert.equal(statusLine({ text: null, emoji: "🎧", expires_at: null }), "🎧");
  assert.equal(activeStatus(status, 1_800_000_599), status);
  assert.equal(activeStatus(status, 1_800_000_600), null);
  assert.equal(activeStatus(undefined, 0), null);
  assert.equal(presenceLine({ customStatus: status, activities: [] }, 1_800_000_000), "🎮 En raid");
  assert.equal(presenceLine({ customStatus: status, activities: [] }, 1_800_000_700), null);
  assert.equal(presenceLine({ customStatus: status, activities: [track()] }, 0), "Écoute Spotify");
  assert.equal(activityLabel({ ...track(), kind: "playing", name: "Hades" }), "Joue à Hades");
  assert.equal(activityLabel({ ...track(), kind: "watching", name: "VLC" }), "Regarde VLC");
  assert.equal(activityLabel({ ...track(), kind: "streaming", name: "Twitch" }), "En direct sur Twitch");
  assert.equal(activityLabel({ ...track(), kind: "custom", name: "Révise" }), "Révise");
  assert.equal(presenceLine(undefined, 0), null);
});

test("custom status durations end at the right time and today ends at local midnight", () => {
  const now = new Date(2026, 10, 23, 15, 20, 0);
  const seconds = Math.floor(now.getTime() / 1000);
  assert.equal(statusExpiry("never", now), null);
  assert.equal(statusExpiry("30m", now), seconds + 1_800);
  assert.equal(statusExpiry("1h", now), seconds + 3_600);
  assert.equal(statusExpiry("4h", now), seconds + 14_400);
  assert.equal(statusExpiry("today", now), Math.floor(new Date(2026, 10, 24, 0, 0, 0).getTime() / 1000));
  const late = new Date(2026, 10, 23, 23, 59, 30);
  assert.equal(statusExpiry("today", late), Math.floor(late.getTime() / 1000) + 60);
  assert.equal(expiryLabel(null, now), "Sans limite");
  assert.equal(expiryLabel(statusExpiry("today", now), now), "Jusqu'à minuit");
  assert.match(expiryLabel(statusExpiry("30m", now), now), /^Jusqu'à 15:50$/);
  assert.deepEqual(draftStatus("  En raid ", " 🎮 ", "1h", now), {
    text: "En raid",
    emoji: "🎮",
    expires_at: seconds + 3_600,
  });
  assert.deepEqual(draftStatus("", "🎧", "never", now), { text: null, emoji: "🎧", expires_at: null });
});

test("status drafts are checked like the server does", () => {
  assert.equal(statusDraftIssue("En raid", "🎮"), null);
  assert.equal(statusDraftIssue("", "🎧"), null);
  assert.match(statusDraftIssue(" ", " ") ?? "", /statut ou choisissez/);
  assert.match(statusDraftIssue("a".repeat(129), "") ?? "", /128/);
  assert.equal(statusDraftIssue("é".repeat(128), ""), null);
  assert.match(statusDraftIssue("Pause", "🎮 🎧") ?? "", /sans espace/);
  assert.match(statusDraftIssue("Pause", "x".repeat(33)) ?? "", /sans espace/);
  assert.match(statusDraftIssue("ligne\u0007", "") ?? "", /non autorisés/);
});

test("the activity card shows a live progress bar for music and elapsed time for games", () => {
  const song = track();
  const progress = progressOf(song, NOW_MS);
  assert.deepEqual(progress, { elapsedMs: 30_000, totalMs: 122_000, ratio: 30_000 / 122_000 });
  assert.equal(progressOf(song, NOW_MS + 500_000)?.ratio, 1);
  assert.equal(progressOf(song, NOW_MS - 60_000)?.elapsedMs, 0);
  assert.equal(progressOf({ ...song, ends_at: null }, NOW_MS), null);
  assert.equal(progressOf({ ...song, ends_at: song.started_at }, NOW_MS), null);
  assert.equal(activityHeading(song), "Écoute Spotify");
  assert.equal(activityTitle(song), "Song 2");
  assert.equal(activitySubtitle(song), "par Blur");
  assert.equal(activityIcon(song), "music");
  const game = track({ kind: "playing", name: "Elden Ring", details: null, state: null, ends_at: null, started_at: NOW_MS - 3_725_000 });
  assert.equal(activityHeading(game), "Joue à");
  assert.equal(activityTitle(game), "Elden Ring");
  assert.equal(activitySubtitle(game), null);
  assert.equal(activityIcon(game), "gamepad");
  assert.equal(elapsedLabel(game, NOW_MS), "1:02:05 écoulées");
  assert.equal(elapsedLabel(song, NOW_MS), null);
  assert.equal(formatClock(65_400), "1:05");
  assert.equal(formatClock(-5), "0:00");
  assert.equal(activityIcon(track({ kind: "watching" })), "play");
  assert.equal(activityIcon(track({ kind: "streaming" })), "radio");
});

test("a game session switches to do not disturb, keeps close friends and lowers sounds", () => {
  const { apply, saved } = beginSession(knobs(), EVERYTHING, "Elden Ring", 42, "7");
  assert.deepEqual(apply, {
    status: "dnd",
    dndAllowCloseFriends: true,
    overlayEnabled: true,
    soundVolume: 40,
    inputProfile: "custom",
    pttEnabled: true,
  });
  assert.deepEqual(saved.before, {
    status: "online",
    dndAllowCloseFriends: false,
    overlayEnabled: false,
    soundVolume: 100,
    inputProfile: null,
    pttEnabled: false,
  });
  assert.equal(saved.game, "Elden Ring");
  assert.deepEqual(sessionSummary(apply), [
    "Ne pas déranger",
    "Mini-overlay vocal",
    "Effets sonores à 40 %",
    "Appuyer-pour-parler",
  ]);
  assert.deepEqual(
    planSession(knobs({ status: "offline", dndAllowCloseFriends: false }), EVERYTHING).status,
    undefined,
  );
  assert.equal(planSession(knobs({ status: "offline" }), EVERYTHING).dndAllowCloseFriends, undefined);
  assert.equal(planSession(knobs({ soundVolume: 25 }), EVERYTHING).soundVolume, undefined);
  assert.equal(planSession(knobs({ overlayEnabled: null }), EVERYTHING).overlayEnabled, undefined);
  assert.deepEqual(planSession(knobs({ pushToTalk: true, inputProfile: "custom", pttEnabled: true }), EVERYTHING).pttEnabled, undefined);
  assert.deepEqual(
    planSession(knobs({ status: "dnd", dndAllowCloseFriends: true, overlayEnabled: true, soundVolume: 10 }), {
      ...DEFAULT_SESSION,
      enabled: true,
    }),
    {},
  );
});

test("ending a game session restores exactly what it changed and nothing the user touched since", () => {
  const before = knobs();
  const { apply, saved } = beginSession(before, EVERYTHING, "Elden Ring", 42, "7");
  const during: SessionKnobs = { ...before, ...apply, pushToTalk: true };
  assert.deepEqual(restorePlan(saved, during), saved.before);
  const touched: SessionKnobs = { ...during, status: "offline", soundVolume: 70 };
  assert.deepEqual(restorePlan(saved, touched), {
    dndAllowCloseFriends: false,
    overlayEnabled: false,
    inputProfile: null,
    pttEnabled: false,
  });
  const stored = readSavedSession(JSON.stringify(saved));
  assert.deepEqual(stored, saved);
  assert.equal(readSavedSession(null), null);
  assert.equal(readSavedSession("{cassé"), null);
  assert.equal(readSavedSession(JSON.stringify({ userId: "7", game: 3, startedAt: 1 })), null);
  assert.equal(readSavedSession(JSON.stringify({ game: "Hades", startedAt: 1 })), null);
  assert.equal(saved.userId, "7");
  assert.deepEqual(
    readSavedSession(
      JSON.stringify({ userId: "7", game: "Hades", startedAt: 1, before: { status: "away", soundVolume: 900 }, applied: {} }),
    ),
    { userId: "7", game: "Hades", startedAt: 1, before: {}, applied: {} },
  );
});

test("activity preferences keep the session settings bounded and list only detectable games", () => {
  assert.equal(DEFAULT_ACTIVITY.shareActivity, false);
  assert.equal(DEFAULT_ACTIVITY.detectGames, false);
  assert.equal(DEFAULT_ACTIVITY.mediaFilter, "spotify");
  assert.deepEqual(normalizeActivity({}).session, DEFAULT_SESSION);
  const odd = normalizeActivity({
    detectMedia: true,
    mediaFilter: "winamp",
    session: { enabled: true, soundVolume: 400, dnd: false, pushToTalk: "oui" },
  });
  assert.equal(odd.detectMedia, true);
  assert.equal(odd.mediaFilter, "spotify");
  assert.deepEqual(odd.session, { ...DEFAULT_SESSION, enabled: true, soundVolume: 100, dnd: false });
  assert.equal(normalizeActivity({ session: { soundVolume: -3 } }).session.soundVolume, 0);
  let prefs = normalizeActivity({ mediaFilter: "all" });
  assert.equal(prefs.mediaFilter, "all");
  const manual = addGame(prefs, "Jeu maison", null, "a1", 1);
  assert.ok(manual.ok);
  prefs = manual.prefs;
  const elden = addGame(prefs, "Elden Ring", "EldenRing.exe", "a2", 2);
  assert.ok(elden.ok);
  prefs = elden.prefs;
  assert.deepEqual(watchedGames(prefs), [{ name: "Elden Ring", executable: "eldenring.exe" }]);
  assert.ok(!presetChoices(prefs).some((preset) => preset.executable === "eldenring.exe"));
  assert.equal(presetChoices(prefs).length, GAME_PRESETS.length - 1);
  assert.ok(GAME_PRESETS.every((preset) => /^[a-z0-9 ._()-]+\.exe$/.test(preset.executable)));
  const seen: boolean[] = [];
  const stop = onActivityPrefs((next) => seen.push(next.detectGames));
  storeActivity({ ...prefs, detectGames: true });
  stop();
  storeActivity({ ...prefs, detectGames: false });
  assert.deepEqual(seen, [true]);
});
