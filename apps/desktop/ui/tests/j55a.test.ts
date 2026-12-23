import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { existsSync, readFileSync, readdirSync, statSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { SOUND_MANIFEST } from "../src/lib/audio/soundManifest.ts";
import type { SoundId } from "../src/lib/audio/soundManifest.ts";
import {
  DEFAULT_SOUND_PREFS,
  DUCK_GAIN,
  NIGHT_GAIN,
  OFF_MAX,
  OUTPUT_TRIM,
  isNight,
  migrateSoundPrefs,
  normalizeSoundPrefs,
  previewGain,
  readSoundPrefs,
  situationGain,
  soundCategory,
  soundEnabled,
  soundGain,
  soundQuiet,
} from "../src/lib/audio/soundPrefs.ts";
import type { SoundSituation } from "../src/lib/audio/soundPrefs.ts";
import {
  CACHE_LIMIT,
  LATE_MS,
  LOOP_FIRST_MS,
  LOOP_GAP_S,
  MAX_PER_SOUND,
  MAX_VOICES,
  RETRY_MS,
  SOUND_ASSET_VERSION,
  activeVoices,
  cachedSounds,
  configureSoundEngine,
  cooldownFor,
  installAudioUnlock,
  loopRunning,
  playSound,
  preloadSounds,
  previewSound,
  soundFormat,
  soundUrl,
  startLoop,
  stopLoop,
  unlockAudio,
} from "../src/lib/audio/soundEngine.ts";
import type { EngineBuffer, EngineContext, EngineEnv, EngineParam, EngineSource } from "../src/lib/audio/soundEngine.ts";
import { sharedModule } from "./support/render.ts";

const { patchSoundPrefs } = await sharedModule<typeof import("../src/lib/audio/soundPrefsEdit.ts")>("lib/audio/soundPrefsEdit");

const UI = join(import.meta.dirname, "..");
const SOUNDS = join(UI, "public", "assets", "sounds");
const IDS = Object.keys(SOUND_MANIFEST) as SoundId[];
const LOOPS: readonly SoundId[] = ["call.incoming", "call.outgoing"];

function served(file: string): string {
  return `/assets/sounds/${file}?v=${SOUND_ASSET_VERSION}`;
}

test("every catalogued sound has both files on disk, at the size the manifest records and under its cap", () => {
  const catalog = readFileSync(join(UI, "src", "lib", "audio", "soundCatalog.ts"), "utf8");
  const bytes = (name: string): number => Number((new RegExp(`export const ${name} = ([0-9_]+);`).exec(catalog)?.[1] ?? "0").replaceAll("_", ""));
  const SOUND_BYTES_MAX = bytes("SOUND_BYTES_MAX");
  const CUSTOM_BYTES_MAX = bytes("CUSTOM_BYTES_MAX");
  const LOOP_BYTES_MAX = bytes("LOOP_BYTES_MAX");
  assert.deepEqual([SOUND_BYTES_MAX, CUSTOM_BYTES_MAX, LOOP_BYTES_MAX], [18_000, 32_000, 96_000]);
  const builder = readFileSync(join(UI, "..", "..", "..", "tools", "sounds", "build_sounds.py"), "utf8");
  for (const line of ["SOUND_BYTES = 18_000", "CUSTOM_BYTES = 32_000", "LOOP_BYTES = 96_000"]) {
    assert.ok(builder.includes(line), line);
  }
  assert.equal(IDS.length, 91);
  for (const id of IDS) {
    assert.match(id, /^[a-z0-9]+\.[a-z0-9_]+$/);
    const entry = SOUND_MANIFEST[id];
    for (const kind of ["webm", "m4a"] as const) {
      const file = join(SOUNDS, `${id}.${kind}`);
      assert.ok(existsSync(file), file);
      const size = statSync(file).size;
      assert.equal(size, entry[kind], `${id}.${kind}`);
      assert.ok(size > 0, `${id}.${kind}`);
    }
    const budget = LOOPS.includes(id) ? LOOP_BYTES_MAX : entry.source.startsWith("custom/") ? CUSTOM_BYTES_MAX : SOUND_BYTES_MAX;
    assert.ok(entry.webm <= budget && entry.m4a <= budget, `${id}: ${entry.webm} ${entry.m4a} / ${budget}`);
  }
  const files = readdirSync(SOUNDS).filter((name) => name !== "CREDITS.md");
  assert.equal(files.length, IDS.length * 2);
  for (const name of files) {
    assert.ok(IDS.includes(name.replace(/\.(webm|m4a)$/, "") as SoundId), name);
  }
});

test("webm files carry an EBML header and m4a files an ftyp box", () => {
  for (const id of IDS) {
    const webm = readFileSync(join(SOUNDS, `${id}.webm`));
    assert.deepEqual([...webm.subarray(0, 4)], [0x1a, 0x45, 0xdf, 0xa3], id);
    const m4a = readFileSync(join(SOUNDS, `${id}.m4a`));
    assert.equal(m4a.subarray(4, 8).toString("latin1"), "ftyp", id);
  }
});

test("every sound has a French label and every file is credited to its CC0 source", () => {
  const catalog = readFileSync(join(UI, "src", "lib", "audio", "soundCatalog.ts"), "utf8");
  for (const id of IDS) {
    assert.match(catalog, new RegExp(`"${id.replace(".", "\\.")}": "[^"]+"`), id);
  }
  const credits = readFileSync(join(SOUNDS, "CREDITS.md"), "utf8");
  assert.match(credits, /CC0/);
  assert.match(credits, /creativecommons\.org\/publicdomain\/zero\/1\.0/);
  for (const id of IDS) {
    assert.ok(credits.includes(`| \`${id}\` | ${SOUND_MANIFEST[id].source}`), id);
  }
  assert.ok(IDS.some((id) => soundCategory(id) === "games"));
  const settings = readFileSync(join(UI, "src", "components", "settings", "SoundSettings.svelte"), "utf8");
  assert.match(settings, /Kenney \(kenney\.nl\), domaine public sous licence CC0/);
  assert.doesNotMatch(settings, /ElevenLabs|elevenlabs|non commercial/);
});

test("the eager client code never imports sound data, only types and the engine", () => {
  const store = readFileSync(join(UI, "src", "lib", "store.ts"), "utf8");
  assert.doesNotMatch(store, /^import \{[^}]*\} from "\.\/audio\/(soundCatalog|soundManifest)";/m);
  const engine = readFileSync(join(UI, "src", "lib", "audio", "soundEngine.ts"), "utf8");
  assert.doesNotMatch(engine, /^import \{/m);
  const prefs = readFileSync(join(UI, "src", "lib", "audio", "soundPrefs.ts"), "utf8");
  assert.doesNotMatch(prefs, /^import \{/m);
  assert.ok(!existsSync(join(UI, "src", "lib", "soundfx.ts")));
});

test("every audio URL carries the asset version, and that version is the SHA-256 of the files on disk", () => {
  assert.match(SOUND_ASSET_VERSION, /^[0-9a-f]{8}$/);
  for (const id of IDS) {
    for (const kind of ["webm", "m4a"] as const) {
      const url = soundUrl(id, kind);
      assert.equal(url, `/assets/sounds/${id}.${kind}?v=${SOUND_ASSET_VERSION}`, id);
      assert.equal(new URL(url, "http://rcord.test").searchParams.get("v"), SOUND_ASSET_VERSION, id);
    }
  }
  const digest = createHash("sha256");
  for (const id of [...IDS].sort()) {
    for (const kind of ["webm", "m4a"]) {
      digest.update(`${id}.${kind}\0`);
      digest.update(readFileSync(join(SOUNDS, `${id}.${kind}`)));
    }
  }
  assert.equal(digest.digest("hex").slice(0, 8), SOUND_ASSET_VERSION);
  const build = readFileSync(join(UI, "..", "..", "..", "tools", "sounds", "build_sounds.py"), "utf8");
  assert.match(build, /VERSION_LINE = re\.compile\(r'export const SOUND_ASSET_VERSION = "\[0-9a-f\]\{8\}";'\)/);
  assert.match(build, /    version = asset_version\(\)\n    write_version\(version\)\n/);
  const engine = readFileSync(join(UI, "src", "lib", "audio", "soundEngine.ts"), "utf8");
  assert.equal(engine.match(/export const SOUND_ASSET_VERSION = "[0-9a-f]{8}";/g)?.length, 1);
  assert.equal(engine.match(/\$\{SOUND_PATH\}/g)?.length, 1);
});

test("legacy preferences migrate to master, categories and the off list", () => {
  const legacy = { profile: "soft", volume: 60, enabled: { message_in: false, vip_alert: false, ptt_on: false } };
  const migrated = readSoundPrefs(JSON.stringify(legacy), null, "1");
  assert.equal(migrated.version, 2);
  assert.equal(migrated.master, 60);
  assert.equal(migrated.categories.games.enabled, false);
  assert.deepEqual([...migrated.off].sort(), ["chat.mention", "chat.message", "chat.vip", "voice.ptt_on"]);
  const kept = migrateSoundPrefs({ enabled: { message_in: false, mention: true } }, null, false);
  assert.ok(!kept.off.includes("chat.mention"));
  const groups = readSoundPrefs(null, JSON.stringify({ sounds: { voice: false, mute: true, deafen: false } }), null);
  assert.deepEqual(
    [...groups.off].sort(),
    ["voice.deafen", "voice.join_other", "voice.join_self", "voice.leave_other", "voice.leave_self", "voice.undeafen"],
  );
  assert.deepEqual(readSoundPrefs(null, null, null), DEFAULT_SOUND_PREFS);
  assert.deepEqual(readSoundPrefs("{broken", "{broken", null), DEFAULT_SOUND_PREFS);
  const stored = patchSoundPrefs(DEFAULT_SOUND_PREFS, { master: 40 });
  assert.deepEqual(readSoundPrefs(JSON.stringify(stored), null, "1"), stored);
});

test("preferences are bounded and patches touch only what they name", () => {
  const read = normalizeSoundPrefs({
    version: 2,
    master: 140.4,
    categories: { calls: { volume: -3, enabled: "no" }, games: { volume: 37.6 } },
    off: ["chat.message", "chat.message", "Bad Id", 7, ...Array.from({ length: 200 }, (_, index) => `x.y${index}`)],
    duckWhileSpeaking: "yes",
  });
  assert.equal(read.master, 100);
  assert.deepEqual(read.categories.calls, { volume: 0, enabled: true });
  assert.deepEqual(read.categories.games, { volume: 38, enabled: true });
  assert.equal(read.off.length, OFF_MAX);
  assert.equal(read.off[0], "chat.message");
  assert.equal(read.duckWhileSpeaking, true);
  assert.equal(normalizeSoundPrefs({ version: 1, master: 10 }).master, 100);
  const patched = patchSoundPrefs(DEFAULT_SOUND_PREFS, {
    categories: { chat: { enabled: false } },
    sounds: { "voice.mute": false, "chat.vip": true },
    nightSoftening: true,
  });
  assert.equal(patched.categories.chat.enabled, false);
  assert.equal(patched.categories.chat.volume, 100);
  assert.deepEqual(patched.off, ["voice.mute"]);
  assert.equal(patched.nightSoftening, true);
  assert.deepEqual(patchSoundPrefs(patched, { sounds: { "voice.mute": true } }).off, []);
});

test("gain follows master and category on a perceptual curve, ducks under voices and softens at night", () => {
  const day = { othersSpeaking: false, hour: 14 };
  assert.equal(soundGain(DEFAULT_SOUND_PREFS, "voice.join_self", day), OUTPUT_TRIM);
  assert.ok(Math.abs(soundGain(DEFAULT_SOUND_PREFS, "game.win", day) - 0.64 * OUTPUT_TRIM) < 1e-9);
  const half = patchSoundPrefs(DEFAULT_SOUND_PREFS, { master: 50 });
  assert.equal(soundGain(half, "chat.message", day), 0.25 * OUTPUT_TRIM);
  const speaking = { othersSpeaking: true, hour: 14 };
  assert.equal(soundGain(DEFAULT_SOUND_PREFS, "chat.message", speaking), OUTPUT_TRIM * DUCK_GAIN);
  assert.equal(soundGain(DEFAULT_SOUND_PREFS, "voice.leave_other", speaking), OUTPUT_TRIM);
  const quietDuck = patchSoundPrefs(DEFAULT_SOUND_PREFS, { duckWhileSpeaking: false });
  assert.equal(soundGain(quietDuck, "chat.message", speaking), OUTPUT_TRIM);
  assert.ok(isNight(23) && isNight(0) && isNight(7) && !isNight(8) && !isNight(21));
  const night = patchSoundPrefs(DEFAULT_SOUND_PREFS, { nightSoftening: true });
  assert.equal(soundGain(night, "voice.mute", { othersSpeaking: false, hour: 23 }), OUTPUT_TRIM * NIGHT_GAIN);
  assert.equal(soundGain(night, "voice.mute", day), OUTPUT_TRIM);
  assert.equal(soundGain(DEFAULT_SOUND_PREFS, "chat.vip", { othersSpeaking: false, hour: 23 }), OUTPUT_TRIM);
  const off = patchSoundPrefs(DEFAULT_SOUND_PREFS, { sounds: { "chat.vip": false }, categories: { games: { enabled: false } } });
  assert.equal(soundEnabled(off, "chat.vip"), false);
  assert.equal(soundGain(off, "chat.vip", day), 0);
  assert.equal(soundGain(off, "poker.chips", day), 0);
  assert.equal(previewGain(off, "chat.vip"), OUTPUT_TRIM);
  assert.equal(soundGain(patchSoundPrefs(DEFAULT_SOUND_PREFS, { master: 0 }), "voice.mute", day), 0);
  assert.deepEqual(
    ["call.incoming", "voice.ptt_on", "stream.start", "chat.mention", "ui.error", "trivia.lock", "game.win"].map((id) => soundCategory(id)),
    ["calls", "calls", "calls", "chat", "chat", "games", "games"],
  );
});

test("do not disturb, deafen and streamer mode gate sounds, while games keep playing in do not disturb", () => {
  const calm: SoundSituation = { dnd: false, deafened: false, streamerQuiet: false, settled: true, othersSpeaking: false, hour: 14 };
  assert.equal(situationGain(DEFAULT_SOUND_PREFS, "chat.message", calm), OUTPUT_TRIM);
  const dnd = { ...calm, dnd: true };
  assert.equal(soundQuiet(dnd, "chat.message"), true);
  assert.equal(situationGain(DEFAULT_SOUND_PREFS, "chat.message", dnd), 0);
  assert.equal(situationGain(DEFAULT_SOUND_PREFS, "voice.join_self", dnd), 0);
  assert.equal(situationGain(DEFAULT_SOUND_PREFS, "chat.vip", dnd), OUTPUT_TRIM);
  assert.ok(situationGain(DEFAULT_SOUND_PREFS, "poker.chips", dnd) > 0);
  const deaf = { ...calm, deafened: true };
  assert.equal(situationGain(DEFAULT_SOUND_PREFS, "voice.join_other", deaf), 0);
  assert.equal(situationGain(DEFAULT_SOUND_PREFS, "voice.whisper", deaf), 0);
  assert.equal(situationGain(DEFAULT_SOUND_PREFS, "voice.undeafen", deaf), OUTPUT_TRIM);
  assert.equal(situationGain(DEFAULT_SOUND_PREFS, "chat.mention", deaf), OUTPUT_TRIM);
  const streamer = { ...calm, streamerQuiet: true };
  for (const id of ["chat.vip", "game.win", "voice.mute"] as const) {
    assert.equal(situationGain(DEFAULT_SOUND_PREFS, id, streamer), 0, id);
  }
  const starting = { ...calm, settled: false };
  assert.equal(situationGain(DEFAULT_SOUND_PREFS, "voice.join_other", starting), 0);
  assert.ok(situationGain(DEFAULT_SOUND_PREFS, "game.start", starting) > 0);
});

type Fake = {
  env: EngineEnv;
  audio: EngineContext & { state: string };
  started: string[];
  fetched: string[];
  contexts: number;
  advance: (ms: number) => void;
  unlock: () => void;
  failWebm: boolean;
  missing: Set<string>;
  slowMs: number;
  durationS: number;
};

function param(): EngineParam {
  return {
    value: 1,
    setValueAtTime(value: number) {
      this.value = value;
    },
    linearRampToValueAtTime() {
      return undefined;
    },
    cancelScheduledValues() {
      return undefined;
    },
  };
}

function fake(webm = true): Fake {
  let clock = 1_000_000;
  let unlocker: (() => void) | null = null;
  const timers: Array<{ at: number; run: () => void; id: number }> = [];
  let nextTimer = 1;
  const fakeState = {} as Fake;
  const audio = {
    state: "suspended",
    currentTime: 0,
    destination: {},
    resume: async () => {
      audio.state = "running";
    },
    createGain: () => ({ gain: param(), connect: () => undefined, disconnect: () => undefined }),
    createBiquadFilter: () => ({ type: "lowpass" as BiquadFilterType, frequency: param(), connect: () => undefined, disconnect: () => undefined }),
    createBufferSource: (): EngineSource => {
      const source: EngineSource = {
        buffer: null,
        onended: null,
        connect: () => undefined,
        disconnect: () => undefined,
        start: () => {
          fakeState.started.push((source.buffer as EngineBuffer & { url: string }).url);
        },
        stop: () => undefined,
      };
      return source;
    },
    decodeAudioData: async (data: ArrayBuffer): Promise<EngineBuffer> => {
      const url = new TextDecoder().decode(data);
      if (fakeState.failWebm && new URL(url, "http://rcord.test").pathname.endsWith(".webm")) {
        throw new Error("decode");
      }
      return { duration: fakeState.durationS, url } as EngineBuffer;
    },
  };
  Object.assign(fakeState, {
    audio,
    started: [],
    fetched: [],
    contexts: 0,
    failWebm: false,
    missing: new Set<string>(),
    slowMs: 0,
    durationS: 0.5,
    advance: (ms: number) => {
      clock += ms;
      for (const timer of timers.filter((entry) => entry.at <= clock).sort((a, b) => a.at - b.at)) {
        timers.splice(timers.indexOf(timer), 1);
        timer.run();
      }
    },
    unlock: () => unlocker?.(),
    env: {
      createContext: () => {
        fakeState.contexts += 1;
        return audio;
      },
      fetchBytes: async (url: string) => {
        fakeState.fetched.push(url);
        if (fakeState.slowMs > 0) {
          clock += fakeState.slowMs;
        }
        return fakeState.missing.has(url) ? null : (new TextEncoder().encode(url).buffer as ArrayBuffer);
      },
      canPlayWebm: () => webm,
      now: () => clock,
      setTimer: (run: () => void, delay: number) => {
        const id = nextTimer;
        nextTimer += 1;
        timers.push({ at: clock + delay, run, id });
        return id;
      },
      clearTimer: (timer: unknown) => {
        const index = timers.findIndex((entry) => entry.id === timer);
        if (index >= 0) {
          timers.splice(index, 1);
        }
      },
      listen: (run: () => void) => {
        unlocker = run;
        return () => {
          unlocker = null;
        };
      },
    },
  });
  configureSoundEngine(fakeState.env);
  return fakeState;
}

async function settle(): Promise<void> {
  for (let round = 0; round < 6; round += 1) {
    await new Promise((resolve) => setImmediate(resolve));
  }
}

test("nothing plays and no context exists before a gesture, then the first gesture unlocks and decodes", async () => {
  const audio = fake();
  installAudioUnlock();
  assert.equal(playSound("chat.message", 0.5), false);
  await settle();
  assert.equal(audio.contexts, 0);
  assert.deepEqual(audio.fetched, [served("chat.message.webm")]);
  assert.equal(cachedSounds(), 0);
  audio.unlock();
  await settle();
  assert.equal(audio.contexts, 1);
  assert.equal(audio.audio.state, "running");
  assert.equal(cachedSounds(), 1);
  audio.advance(cooldownFor("chat.message"));
  assert.equal(playSound("chat.message", 0.5), true);
  assert.deepEqual(audio.started, [served("chat.message.webm")]);
  assert.equal(audio.fetched.length, 1);
});

test("a zero level never fetches, cooldowns hold repeated triggers and the voice count stays bounded", async () => {
  const audio = fake();
  unlockAudio();
  await settle();
  assert.equal(playSound("voice.mute", 0), false);
  assert.equal(audio.fetched.length, 0);
  const others = IDS.filter((id) => id !== "chat.message").slice(0, 12);
  preloadSounds([...others, "chat.message"]);
  await settle();
  assert.equal(playSound("chat.message", 0.4), true);
  assert.equal(playSound("chat.message", 0.4), false);
  audio.advance(cooldownFor("chat.message") + 1);
  assert.equal(playSound("chat.message", 0.4), true);
  assert.equal(activeVoices(), MAX_PER_SOUND);
  for (let round = 0; round < 5; round += 1) {
    audio.advance(cooldownFor("chat.message") + 1);
    assert.equal(playSound("chat.message", 0.4), true);
  }
  assert.equal(activeVoices(), MAX_PER_SOUND);
  for (const id of others) {
    assert.equal(playSound(id, 0.4), true);
  }
  assert.equal(activeVoices(), MAX_VOICES);
  assert.equal(audio.started.length, 2 + 5 + 12);
});

test("the decoded cache is a bounded least recently used map", async () => {
  fake();
  unlockAudio();
  await settle();
  preloadSounds(IDS.slice(0, CACHE_LIMIT + 10));
  await settle();
  assert.equal(cachedSounds(), CACHE_LIMIT);
});

test("browsers without Opus in WebM get m4a, and a WebM that fails to decode switches to m4a once", async () => {
  const safari = fake(false);
  assert.equal(soundFormat(), "m4a");
  assert.equal(soundUrl("chat.vip"), served("chat.vip.m4a"));
  unlockAudio();
  await settle();
  assert.equal(await previewSound("chat.vip", 0.5), true);
  assert.deepEqual(safari.started, [served("chat.vip.m4a")]);
  const broken = fake(true);
  broken.failWebm = true;
  assert.equal(await previewSound("game.win", 0.5), true);
  assert.equal(soundFormat(), "m4a");
  assert.deepEqual(broken.fetched, [served("game.win.webm"), served("game.win.m4a")]);
  assert.deepEqual(broken.started, [served("game.win.m4a")]);
});

test("a sound that arrives too late is dropped and a missing file is not fetched again right away", async () => {
  const audio = fake();
  unlockAudio();
  await settle();
  audio.slowMs = LATE_MS + 50;
  assert.equal(playSound("poker.deal", 0.5), true);
  await settle();
  assert.deepEqual(audio.started, []);
  audio.slowMs = 0;
  audio.missing.add(served("poker.flip.webm"));
  playSound("poker.flip", 0.5);
  await settle();
  audio.advance(cooldownFor("poker.flip") + 1);
  playSound("poker.flip", 0.5);
  await settle();
  assert.equal(audio.fetched.filter((url) => url === served("poker.flip.webm")).length, 1);
  audio.advance(RETRY_MS);
  playSound("poker.flip", 0.5);
  await settle();
  assert.equal(audio.fetched.filter((url) => url === served("poker.flip.webm")).length, 2);
  assert.equal(await previewSound("poker.flip", 0.5), false);
});

test("loops ring on their period, follow their live gain and stop cleanly", async () => {
  const audio = fake();
  unlockAudio();
  await settle();
  let level = 0.5;
  startLoop("call.incoming", () => level);
  startLoop("call.incoming", () => level);
  assert.equal(loopRunning("call.incoming"), true);
  await settle();
  assert.equal(audio.started.length, 1);
  audio.advance(LOOP_FIRST_MS);
  await settle();
  assert.equal(audio.started.length, 2);
  level = 0;
  audio.advance(2_000);
  await settle();
  assert.equal(audio.started.length, 2);
  level = 0.5;
  audio.advance(2_000);
  await settle();
  assert.equal(audio.started.length, 3);
  stopLoop("call.incoming");
  stopLoop("call.incoming");
  assert.equal(loopRunning("call.incoming"), false);
  audio.advance(10_000);
  await settle();
  assert.equal(audio.started.length, 3);
  assert.equal(activeVoices(), 0);
});

test("a ring longer than the first guess never overlaps itself: the timer follows the decoded length", async () => {
  const audio = fake();
  audio.durationS = 4.889;
  unlockAudio();
  await settle();
  startLoop("call.incoming", () => 0.5);
  await settle();
  assert.equal(audio.started.length, 1);
  audio.advance(LOOP_FIRST_MS);
  await settle();
  assert.equal(audio.started.length, 1);
  audio.advance(Math.round((4.889 + LOOP_GAP_S) * 1000) - LOOP_FIRST_MS - 10);
  await settle();
  assert.equal(audio.started.length, 1);
  audio.advance(20);
  await settle();
  assert.equal(audio.started.length, 2);
  stopLoop("call.incoming");
});
