import assert from "node:assert/strict";
import { test } from "node:test";
import { alertSound, notificationDecision } from "../src/lib/notifyRule.ts";
import type { NotifyContext } from "../src/lib/notifyRule.ts";
import type { NotificationSetting, UserSettings } from "../src/lib/api.ts";
import {
  CUTOFF_MAX,
  CUTOFF_MIN,
  DEFAULT_SOUNDFX,
  ENVELOPE_FLOOR,
  ENVELOPE_RELEASE,
  LOOP_EVENTS,
  ROOM_EVENTS,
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
  WARM_DETUNE,
  WARM_RATIO,
  soundRecipe,
  soundSignature,
  startLoop,
  stopLoop,
  volumeGain,
} from "../src/lib/soundfx.ts";
import type { SoundEvent, ToneContext } from "../src/lib/soundfx.ts";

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
  assert.equal(alertSound("normal", true), "mention");
  assert.equal(alertSound("vip", true), "vip_alert");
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

const CRYSTAL_SIGNATURES: Readonly<Record<string, number>> = {
  voice_join: 587.33,
  voice_leave: 830.61,
  peer_join: 659.25,
  peer_leave: 739.99,
  mute: 523.25,
  unmute: 415.3,
  deafen: 466.16,
  undeafen: 277.18,
  ptt_on: 1046.5,
  ptt_off: 932.33,
  stream_start: 440,
  stream_stop: 698.46,
  call_outgoing: 622.25,
  call_incoming: 783.99,
  message_in: 880,
  mention: 987.77,
  vip_alert: 1318.51,
  reminder: 493.88,
  whisper: 1244.51,
  timer: 1174.66,
};

const PAIRS: ReadonlyArray<readonly [SoundEvent, SoundEvent]> = [
  ["voice_join", "voice_leave"],
  ["peer_join", "peer_leave"],
  ["unmute", "mute"],
  ["undeafen", "deafen"],
  ["stream_start", "stream_stop"],
];

test("the twenty sound events follow the signature table and every envelope stays inside its note", () => {
  assert.equal(SOUND_EVENTS.length, 20);
  assert.equal(new Set(SOUND_EVENTS).size, 20);
  assert.deepEqual([...SOUND_EVENTS].sort(), Object.keys(CRYSTAL_SIGNATURES).sort());
  for (const event of SOUND_EVENTS) {
    assert.ok(SOUND_LABELS[event].length > 0, event);
    assert.equal(soundSignature("crystal", event), CRYSTAL_SIGNATURES[event], event);
  }
  for (const profile of SOUND_PROFILES) {
    const signatures = SOUND_EVENTS.map((event) => soundSignature(profile, event));
    assert.equal(new Set(signatures).size, SOUND_EVENTS.length, profile);
    for (const event of SOUND_EVENTS) {
      const recipe = soundRecipe(profile, event);
      assert.ok(recipe.voices.length > 0, `${profile} ${event}`);
      assert.ok(recipe.cutoff >= CUTOFF_MIN && recipe.cutoff <= CUTOFF_MAX, `${profile} ${event}`);
      for (const voice of recipe.voices) {
        assert.ok(voice.attack > 0 && voice.decay > 0, `${profile} ${event}`);
        assert.ok(voice.attack + voice.decay < voice.end - voice.start, `${profile} ${event}`);
        assert.ok(voice.sustain > 0 && voice.sustain < 1, `${profile} ${event}`);
        assert.ok(voice.warmth >= 0 && voice.warmth < 0.5, `${profile} ${event}`);
        assert.ok(voice.peak > 0 && voice.peak < 0.2, `${profile} ${event}`);
        assert.ok(voice.frequency > 100 && voice.frequency < 5000, `${profile} ${event}`);
        assert.ok(voice.frequency * WARM_RATIO > 60, `${profile} ${event}`);
        assert.ok(voice.end + ENVELOPE_RELEASE <= recipe.length + 1e-9, `${profile} ${event}`);
        assert.ok(voice.frequency <= recipe.cutoff, `${profile} ${event} passes its lowpass`);
      }
    }
  }
});

test("paired sounds mirror each other: the opening one rises, the closing one falls", () => {
  const contour = (event: SoundEvent): number => {
    const mains = soundRecipe("crystal", event).voices.filter((voice) => voice.warmth > 0);
    return mains[mains.length - 1].frequency - mains[0].frequency;
  };
  for (const [opening, closing] of PAIRS) {
    assert.ok(contour(opening) > 0, opening);
    assert.ok(contour(closing) < 0, closing);
  }
  assert.ok(contour("mention") > 0);
  assert.ok(soundSignature("crystal", "mention") > soundSignature("crystal", "message_in"));
  assert.deepEqual([...ROOM_EVENTS].sort(), ["peer_join", "peer_leave", "stream_start", "stream_stop", "whisper"]);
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
  assert.ok(soft.cutoff < crystal.cutoff, "soft is darker");
  assert.ok(minimal.length < crystal.length && crystal.length < soft.length);
  const partials = crystal.voices.filter((voice) => voice.warmth === 0);
  assert.deepEqual(
    partials.map((voice) => voice.frequency),
    [crystal.voices[0].frequency * 2, crystal.voices[2].frequency * 2],
  );
  assert.ok(soundSignature("crystal", "vip_alert") !== soundSignature("crystal", "message_in"));
  for (const loop of LOOP_EVENTS) {
    for (const profile of SOUND_PROFILES) {
      const recipe = soundRecipe(profile, loop);
      assert.ok(recipe.period !== null && recipe.period > recipe.length, `${profile} ${loop}`);
    }
  }
  assert.equal(soundRecipe("crystal", "message_in").period, null);
});

test("calm sounds drop every pitch glide and soften the attack without moving the signature", () => {
  for (const profile of SOUND_PROFILES) {
    for (const event of SOUND_EVENTS) {
      const calm = soundRecipe(profile, event, { calm: true });
      const usual = soundRecipe(profile, event);
      assert.ok(calm.voices.every((voice) => voice.glideTo === null), `${profile} ${event}`);
      assert.equal(calm.voices[0].frequency, usual.voices[0].frequency);
      assert.ok(calm.voices.every((voice, index) => voice.attack >= usual.voices[index].attack));
    }
  }
  assert.ok(soundRecipe("minimal", "ptt_on").voices[0].glideTo !== null);
});

type Call = [string, number, number];

type Fake = {
  context: ToneContext;
  params: Call[][];
  stops: number[];
  gains: Call[][];
  filters: { type: string; frequency: Call[]; q: Call[] }[];
  links: Array<[string, string]>;
};

function fakeContext(): Fake {
  const params: Call[][] = [];
  const gains: Call[][] = [];
  const stops: number[] = [];
  const filters: Fake["filters"] = [];
  const links: Array<[string, string]> = [];
  const param = (log: Call[], initial = 0) => ({
    value: initial,
    setValueAtTime: (value: number, time: number) => log.push(["set", value, time]),
    linearRampToValueAtTime: (value: number, time: number) => log.push(["linear", value, time]),
    exponentialRampToValueAtTime: (value: number, time: number) => log.push(["exp", value, time]),
    cancelScheduledValues: (time: number) => log.push(["cancel", 0, time]),
  });
  const node = (name: string) => ({
    name,
    connect: (target: never) => links.push([name, (target as { name?: string }).name ?? "destination"]),
    disconnect: () => undefined,
  });
  const context: ToneContext = {
    currentTime: 10,
    destination: { name: "destination" },
    createOscillator: () => {
      const log: Call[] = [];
      params.push(log);
      return {
        ...node(`osc${params.length - 1}`),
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
      return { ...node(`gain${gains.length - 1}`), gain: param(log, 1) };
    },
    createBiquadFilter: () => {
      const entry = { type: "", frequency: [] as Call[], q: [] as Call[] };
      filters.push(entry);
      return {
        ...node(`filter${filters.length - 1}`),
        frequency: param(entry.frequency),
        Q: param(entry.q),
        get type(): BiquadFilterType {
          return entry.type as BiquadFilterType;
        },
        set type(value: BiquadFilterType) {
          entry.type = value;
        },
      };
    },
  };
  return { context, params, stops, gains, filters, links };
}

test("each voice rises from a non-zero floor, decays to its sustain and releases back to the floor", () => {
  const { context, params, stops, gains, filters, links } = fakeContext();
  const recipe = soundRecipe("crystal", "peer_join");
  const play = scheduleRecipe(context, recipe, volumeGain(50), 10.02);
  const mains = recipe.voices.filter((voice) => voice.warmth > 0).length;
  assert.equal(play.oscillators.length, recipe.voices.length + mains);
  assert.deepEqual(gains[0], [["set", 0.25, 10.02]]);
  assert.equal(filters.length, 1);
  assert.equal(filters[0].type, "lowpass");
  assert.deepEqual(filters[0].frequency, [["set", recipe.cutoff, 10.02]]);
  assert.ok(links.some(([from, to]) => from === "filter0" && to === "gain0"));
  assert.ok(links.some(([from, to]) => from === "gain0" && to === "destination"));
  assert.deepEqual(params[0][0], ["set", recipe.voices[0].frequency, 10.02]);
  let gain = 1;
  let oscillator = 0;
  for (const voice of recipe.voices) {
    const envelope = gains[gain];
    const start = 10.02 + voice.start;
    const end = 10.02 + voice.end;
    const top = voice.peak / (1 + voice.warmth);
    assert.deepEqual(envelope[0], ["set", ENVELOPE_FLOOR, start]);
    assert.equal(envelope[1][0], "linear");
    assert.ok(Math.abs(envelope[1][1] - top) < 1e-12);
    assert.ok(Math.abs(envelope[1][2] - (start + voice.attack)) < 1e-9);
    assert.equal(envelope[2][0], "exp");
    assert.ok(Math.abs(envelope[2][1] - top * voice.sustain) < 1e-12);
    assert.ok(envelope[2][2] > envelope[1][2] && envelope[2][2] < end);
    assert.deepEqual(envelope[3], ["exp", ENVELOPE_FLOOR, end]);
    assert.deepEqual(envelope[4], ["linear", 0, end + ENVELOPE_RELEASE]);
    assert.ok(envelope.slice(0, 4).every((call) => call[1] > 0), "never ramps exponentially through zero");
    assert.deepEqual(params[oscillator][0], ["set", voice.frequency, start]);
    assert.ok(stops[oscillator] > end + ENVELOPE_RELEASE);
    gain += 1;
    oscillator += 1;
    if (voice.warmth > 0) {
      assert.deepEqual(gains[gain], [["set", voice.warmth, start]]);
      const body = params[oscillator][0];
      assert.equal(body[0], "set");
      assert.ok(Math.abs(body[1] - voice.frequency * WARM_RATIO * WARM_DETUNE) < 1e-9);
      assert.ok(stops[oscillator] > end + ENVELOPE_RELEASE);
      gain += 1;
      oscillator += 1;
    }
  }
  assert.equal(gain, gains.length);
  assert.ok(play.end >= Math.max(...stops) - 1e-9);
  fadeOut(context, play);
  const master = gains[0];
  assert.deepEqual(master.slice(1).map((call) => call[0]), ["cancel", "set", "linear"]);
  assert.equal(master[master.length - 1][1], 0);
  assert.ok(stops.slice(play.oscillators.length).every((when) => when > 10 && when < 10.1));
});

test("the push-to-talk tick glides instead of jumping, and its body oscillator glides with it", () => {
  const { context, params } = fakeContext();
  scheduleRecipe(context, soundRecipe("minimal", "ptt_on"), 1, 0);
  assert.equal(params[0][1][0], "exp");
  assert.ok(params[0][1][1] > params[0][0][1]);
  assert.equal(params[1][1][0], "exp");
  assert.ok(Math.abs(params[1][1][1] / params[0][1][1] - WARM_RATIO * WARM_DETUNE) < 1e-9);
  const calm = fakeContext();
  scheduleRecipe(calm.context, soundRecipe("minimal", "ptt_on", { calm: true }), 1, 0);
  assert.equal(calm.params[0].length, 1);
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
  const beforeMentions = readSoundFx(JSON.stringify({ profile: "soft", volume: 60, enabled: { message_in: false } }), null);
  assert.equal(beforeMentions.enabled.mention, false, "a muted message sound keeps mentions quiet after the split");
  const mentionsKept = readSoundFx(JSON.stringify({ enabled: { message_in: false, mention: true } }), null);
  assert.equal(mentionsKept.enabled.mention, true);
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
