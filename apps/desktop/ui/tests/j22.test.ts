import assert from "node:assert/strict";
import { test } from "node:test";
import { alertSound, notificationDecision } from "../src/lib/notifyRule.ts";
import type { NotifyContext } from "../src/lib/notifyRule.ts";
import type { NotificationSetting, UserSettings } from "../src/lib/api.ts";
import {
  DEFAULT_SOUNDFX,
  ENVELOPE_RELEASE,
  LOOP_EVENTS,
  SOUND_EVENTS,
  SOUND_LABELS,
  SOUND_PROFILES,
  fadeOut,
  loopRunning,
  normalizeSoundFx,
  patchSoundFx,
  playSound,
  readSoundFx,
  scheduleRecipe,
  soundRecipe,
  soundSignature,
  startLoop,
  stopLoop,
  volumeGain,
} from "../src/lib/soundfx.ts";
import type { ToneContext } from "../src/lib/soundfx.ts";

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
  assert.equal(alertSound(vip), "vip_alert");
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
  assert.equal(alertSound("normal"), "message_in");
  assert.equal(alertSound("silent"), null);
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

test("every sound event has a label, a recipe in each profile and a unique signature", () => {
  assert.equal(SOUND_EVENTS.length, 16);
  assert.equal(new Set(SOUND_EVENTS).size, 16);
  for (const event of SOUND_EVENTS) {
    assert.ok(SOUND_LABELS[event].length > 0, event);
  }
  for (const profile of SOUND_PROFILES) {
    const signatures = SOUND_EVENTS.map((event) => soundSignature(profile, event));
    assert.equal(new Set(signatures).size, SOUND_EVENTS.length, profile);
    for (const event of SOUND_EVENTS) {
      const recipe = soundRecipe(profile, event);
      assert.ok(recipe.voices.length > 0, `${profile} ${event}`);
      for (const voice of recipe.voices) {
        assert.ok(voice.attack > 0 && voice.attack < voice.end - voice.start, `${profile} ${event}`);
        assert.ok(voice.peak > 0 && voice.peak < 0.2, `${profile} ${event}`);
        assert.ok(voice.frequency > 100 && voice.frequency < 5000, `${profile} ${event}`);
        assert.ok(voice.end + ENVELOPE_RELEASE <= recipe.length + 1e-9, `${profile} ${event}`);
      }
    }
  }
});

test("profiles reshape the same motifs: crystal adds a partial, soft is lower, minimal is shorter", () => {
  const crystal = soundRecipe("crystal", "voice_join");
  const soft = soundRecipe("soft", "voice_join");
  const minimal = soundRecipe("minimal", "voice_join");
  assert.equal(crystal.voices.length, 4);
  assert.equal(soft.voices.length, 2);
  assert.equal(minimal.voices.length, 2);
  assert.ok(soft.voices[0].frequency < crystal.voices[0].frequency);
  assert.equal(soft.voices[0].wave, "triangle");
  assert.ok(minimal.length < crystal.length && crystal.length < soft.length);
  assert.ok(soundSignature("crystal", "vip_alert") !== soundSignature("crystal", "message_in"));
  for (const loop of LOOP_EVENTS) {
    for (const profile of SOUND_PROFILES) {
      const recipe = soundRecipe(profile, loop);
      assert.ok(recipe.period !== null && recipe.period > recipe.length, `${profile} ${loop}`);
    }
  }
  assert.equal(soundRecipe("crystal", "message_in").period, null);
});

type Call = [string, number, number];

function fakeContext(): { context: ToneContext; params: Call[][]; stops: number[]; gains: Call[][] } {
  const params: Call[][] = [];
  const gains: Call[][] = [];
  const stops: number[] = [];
  const param = (log: Call[], initial = 0) => ({
    value: initial,
    setValueAtTime: (value: number, time: number) => log.push(["set", value, time]),
    linearRampToValueAtTime: (value: number, time: number) => log.push(["linear", value, time]),
    exponentialRampToValueAtTime: (value: number, time: number) => log.push(["exp", value, time]),
    cancelScheduledValues: (time: number) => log.push(["cancel", 0, time]),
  });
  const node = () => ({ connect: () => undefined, disconnect: () => undefined });
  const context: ToneContext = {
    currentTime: 10,
    destination: {},
    createOscillator: () => {
      const log: Call[] = [];
      params.push(log);
      return {
        ...node(),
        type: "sine",
        frequency: param(log),
        start: () => undefined,
        stop: (when: number) => stops.push(when),
        onended: null,
      };
    },
    createGain: () => {
      const log: Call[] = [];
      gains.push(log);
      return { ...node(), gain: param(log, 1) };
    },
  };
  return { context, params, stops, gains };
}

test("scheduled voices rise from silence and fall back to zero before they stop", () => {
  const { context, params, stops, gains } = fakeContext();
  const recipe = soundRecipe("crystal", "peer_join");
  const play = scheduleRecipe(context, recipe, volumeGain(50), 10.02);
  assert.equal(play.oscillators.length, recipe.voices.length);
  assert.deepEqual(gains[0], [["set", 0.25, 10.02]]);
  recipe.voices.forEach((voice, index) => {
    const envelope = gains[index + 1];
    const start = 10.02 + voice.start;
    const end = 10.02 + voice.end;
    assert.deepEqual(envelope[0], ["set", 0, start]);
    assert.equal(envelope[1][0], "linear");
    assert.equal(envelope[1][1], voice.peak);
    assert.ok(Math.abs(envelope[1][2] - (start + voice.attack)) < 1e-9);
    assert.equal(envelope[2][0], "exp");
    assert.ok(envelope[2][1] > 0 && envelope[2][1] < voice.peak / 100);
    assert.ok(Math.abs(envelope[2][2] - end) < 1e-9);
    assert.deepEqual(envelope[3], ["linear", 0, end + ENVELOPE_RELEASE]);
    assert.ok(stops[index] > end + ENVELOPE_RELEASE);
    assert.deepEqual(params[index][0], ["set", voice.frequency, start]);
  });
  assert.ok(play.end >= Math.max(...stops) - 1e-9);
  fadeOut(context, play);
  const master = gains[0];
  assert.deepEqual(master.slice(1).map((call) => call[0]), ["cancel", "set", "linear"]);
  assert.equal(master[master.length - 1][1], 0);
  assert.ok(stops.slice(recipe.voices.length).every((when) => when > 10 && when < 10.1));
});

test("the push-to-talk tick glides instead of jumping", () => {
  const { context, params } = fakeContext();
  scheduleRecipe(context, soundRecipe("minimal", "ptt_on"), 1, 0);
  assert.equal(params[0][1][0], "exp");
  assert.ok(params[0][1][1] > params[0][0][1]);
});

test("volume follows a perceptual curve and preferences are bounded and migrated", () => {
  assert.equal(volumeGain(0), 0);
  assert.equal(volumeGain(100), 1);
  assert.equal(volumeGain(50), 0.25);
  assert.equal(volumeGain(250), 1);
  assert.equal(volumeGain(-3), 0);
  assert.deepEqual(readSoundFx(null, null), DEFAULT_SOUNDFX);
  assert.equal(DEFAULT_SOUNDFX.profile, "crystal");
  assert.ok(SOUND_EVENTS.every((event) => DEFAULT_SOUNDFX.enabled[event]));
  const migrated = readSoundFx(null, JSON.stringify({ sounds: { voice: false, mute: true, deafen: false } }));
  assert.equal(migrated.enabled.voice_join, false);
  assert.equal(migrated.enabled.peer_leave, false);
  assert.equal(migrated.enabled.mute, true);
  assert.equal(migrated.enabled.undeafen, false);
  assert.equal(migrated.enabled.message_in, true);
  assert.deepEqual(readSoundFx("{broken", null), DEFAULT_SOUNDFX);
  const read = normalizeSoundFx({ profile: "loud", volume: 140, enabled: { ptt_on: false, bogus: false, mute: "no" } });
  assert.equal(read.profile, "crystal");
  assert.equal(read.volume, 100);
  assert.equal(read.enabled.ptt_on, false);
  assert.equal(read.enabled.mute, true);
  const patched = patchSoundFx(read, { profile: "soft", volume: 37.6, enabled: { vip_alert: false } });
  assert.equal(patched.profile, "soft");
  assert.equal(patched.volume, 38);
  assert.equal(patched.enabled.ptt_on, false);
  assert.equal(patched.enabled.vip_alert, false);
  assert.deepEqual(readSoundFx(JSON.stringify(patched), null), patched);
});

test("disabled sounds and a zero volume never play, and loops start and stop cleanly", () => {
  assert.equal(playSound("mute", patchSoundFx(DEFAULT_SOUNDFX, { enabled: { mute: false } })), false);
  assert.equal(playSound("unmute", patchSoundFx(DEFAULT_SOUNDFX, { volume: 0 })), false);
  for (const loop of LOOP_EVENTS) {
    assert.equal(loopRunning(loop), false);
    startLoop(loop, () => DEFAULT_SOUNDFX);
    startLoop(loop, () => DEFAULT_SOUNDFX);
    assert.equal(loopRunning(loop), true);
    stopLoop(loop);
    stopLoop(loop);
    assert.equal(loopRunning(loop), false);
  }
});
