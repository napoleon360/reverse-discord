import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { SOUND_MANIFEST } from "../src/lib/audio/soundManifest.ts";
import type { SoundId } from "../src/lib/audio/soundManifest.ts";
import { DEFAULT_SOUND_PREFS, ROOM_SOUNDS, situationGain, soundCategory } from "../src/lib/audio/soundPrefs.ts";

const UI = join(import.meta.dirname, "..");
const TOOLS = join(UI, "..", "..", "..", "tools", "sounds");
const SOUNDS = join(UI, "public", "assets", "sounds");
const IDS = Object.keys(SOUND_MANIFEST) as SoundId[];

const CUSTOM: Readonly<Partial<Record<SoundId, string>>> = {
  "voice.mute": "mute_vocal.mp3",
  "voice.unmute": "unmute_vocal.mp3",
  "voice.deafen": "mute_casque_vocal.mp3",
  "voice.undeafen": "unmute_casque_vocal.mp3",
  "voice.join_self": "join_vocal.m4a",
  "voice.join_other": "join_vocal.m4a",
  "voice.leave_self": "left_vocal.mp3",
  "voice.leave_other": "left_vocal.mp3",
  "stream.start": "start_streamshare.mp3",
  "stream.stop": "stop_streamshare.mp3",
  "stream.watch_start": "start_watching_stream.mp3",
  "stream.watch_stop": "stop_watching_stream.mp3",
  "call.incoming": "sonnerie_call.mp3",
};

function source(id: SoundId): string {
  return SOUND_MANIFEST[id].source;
}

function opusChannels(file: Buffer): number {
  const at = file.indexOf(Buffer.from("OpusHead"));
  assert.ok(at >= 0);
  return file[at + 9] ?? 0;
}

function aacChannels(file: Buffer): number {
  const at = file.indexOf(Buffer.from("mp4a"));
  assert.ok(at >= 0);
  return file.readUInt16BE(at + 20);
}

test("the eleven custom files play exactly the voice, screen share, watch and ring sounds they were made for", () => {
  assert.deepEqual(
    readdirSync(join(TOOLS, "custom")).sort(),
    Array.from(new Set(Object.values(CUSTOM))).sort(),
  );
  for (const [id, file] of Object.entries(CUSTOM) as [SoundId, string][]) {
    assert.equal(source(id), `custom/${file}`, id);
  }
  assert.equal(source("call.outgoing"), "synth/ringback");
  assert.deepEqual(
    IDS.filter((id) => source(id).startsWith("custom/")).sort(),
    Object.keys(CUSTOM).sort(),
  );
});

test("custom sounds stay stereo in both formats and are not shortened below their recorded length", () => {
  const recorded: Readonly<Record<string, number>> = {
    "mute_vocal.mp3": 1050,
    "unmute_vocal.mp3": 1075,
    "mute_casque_vocal.mp3": 1075,
    "unmute_casque_vocal.mp3": 830,
    "join_vocal.m4a": 1470,
    "left_vocal.mp3": 1075,
    "start_streamshare.mp3": 875,
    "stop_streamshare.mp3": 740,
    "start_watching_stream.mp3": 865,
    "stop_watching_stream.mp3": 830,
    "sonnerie_call.mp3": 4880,
  };
  for (const [id, file] of Object.entries(CUSTOM) as [SoundId, string][]) {
    assert.equal(opusChannels(readFileSync(join(SOUNDS, `${id}.webm`))), 2, id);
    assert.equal(aacChannels(readFileSync(join(SOUNDS, `${id}.m4a`))), 2, id);
    assert.ok(SOUND_MANIFEST[id].ms >= (recorded[file] ?? Infinity), `${id} ${SOUND_MANIFEST[id].ms} ms`);
  }
  for (const id of ["chat.message", "chess.move", "poker.deal"] as SoundId[]) {
    assert.equal(opusChannels(readFileSync(join(SOUNDS, `${id}.webm`))), 1, id);
  }
});

test("cards, chips, dice and pages stay recorded while chess pieces, every alert and jingle are synthesized", () => {
  for (const id of ["chess.move", "chess.capture", "chess.castle", "chess.promote", "chess.premove"] as SoundId[]) {
    assert.equal(source(id), `synth/piece_${id.slice("chess.".length)}`, id);
  }
  assert.ok(IDS.every((id) => !source(id).includes("footstep")));
  for (const id of ["poker.deal", "poker.flip", "poker.chips", "poker.all_in", "poker.fold", "connect4.drop", "petitbac.letter_spin"] as SoundId[]) {
    assert.match(source(id), /^casino\//, id);
  }
  for (const id of ["codenames.clue", "gartic.pass_book", "gartic.album_next", "poker.check"] as SoundId[]) {
    assert.match(source(id), /^rpg\/book/, id);
  }
  const jingles = ["game.win", "game.lose", "game.draw", "game.podium", "chess.game_end", "connect4.win_line", "connect4.round_end", "poker.pot_win", "poker.eliminated", "trivia.leaderboard", "sketch.round_clear", "codenames.assassin", "petitbac.round_score"] as SoundId[];
  for (const id of jingles) {
    assert.match(source(id), /^synth\/(arpeggio|cadence)$/, id);
  }
  for (const id of ["ui.error", "chess.illegal", "trivia.wrong", "codenames.enemy", "connect4.full"] as SoundId[]) {
    assert.equal(source(id), "synth/soft_error", id);
  }
  for (const id of IDS.filter((entry) => /^(chat|ui)\./.test(entry) || entry.startsWith("voice.ptt") || entry.startsWith("call.c") || entry.startsWith("call.e"))) {
    assert.match(source(id), /^synth\//, id);
  }
  assert.equal(source("game.countdown_tick"), "synth/wood_tick");
  assert.equal(source("game.timer_low"), "synth/tick_tock");
  assert.ok(IDS.every((id) => !/^(interface|jingles)\//.test(source(id))));
});

test("chess pieces are a dry wooden impact without any musical tone, and the old floor recordings stay on disk", () => {
  const dsp = readFileSync(join(TOOLS, "dsp.py"), "utf8").replaceAll("\r\n", "\n");
  for (const line of [
    "PIECE_LOWPASS_HZ = 2400.0",
    "PIECE_CLICK_S = (0.002, 0.005)",
    "PIECE_CLICK_BAND = (800.0, 2100.0)",
    "PIECE_BODY_HZ = (190.0, 240.0)",
    "PIECE_CAVITY_HZ = (460.0, 620.0)",
    "PIECE_KNOCK_HZ = (1050.0, 1350.0)",
    "PIECE_LENGTH_S = (0.03, 0.065)",
    "CASTLE_GAP_S = (0.1, 0.13)",
  ]) {
    assert.ok(dsp.includes(line), line);
  }
  const hit = /def piece_hit\([\s\S]*?\n\n\n/.exec(dsp)?.[0] ?? "";
  assert.doesNotMatch(hit, /mallet_note|marimba_note|note\(/);
  for (const name of ["piece_move", "piece_capture", "piece_castle", "piece_premove"]) {
    const body = new RegExp(`def ${name}\\([\\s\\S]*?\\n\\n\\n`).exec(dsp)?.[0] ?? "";
    assert.match(body, /piece_hit\(/, name);
    assert.match(body, /\(PIECE_LOWPASS_HZ,\)/, name);
    assert.doesNotMatch(body, /mallet_note|marimba_note/, name);
  }
  assert.match(/def piece_promote\([\s\S]*?\n\n\n/.exec(dsp)?.[0] ?? "", /marimba_note\(/);
  const durations: Readonly<Record<string, readonly [number, number]>> = {
    "chess.move": [45, 70],
    "chess.capture": [70, 95],
    "chess.castle": [150, 185],
    "chess.premove": [35, 55],
    "chess.promote": [200, 300],
  };
  for (const [id, [low, high]] of Object.entries(durations) as [SoundId, readonly [number, number]][]) {
    const { ms } = SOUND_MANIFEST[id];
    assert.ok(ms >= low && ms <= high, `${id} ${ms} ms`);
  }
  const catalog = readFileSync(join(TOOLS, "catalog.py"), "utf8").replaceAll("\r\n", "\n");
  assert.match(catalog, /KEPT_SOURCES = \{"rpg": \("footstep00", "footstep05", "footstep07"\)\}/);
  assert.match(catalog, /"chess\.premove": -21\.0,/);
  for (const name of ["footstep00", "footstep05", "footstep07"]) {
    assert.ok(readFileSync(join(TOOLS, "sources", "rpg", `${name}.ogg`)).length > 0, name);
  }
});

test("the synthesizer keeps to soft sines under 1400 Hz and the build refuses a sound past its spectral guards", () => {
  const dsp = readFileSync(join(TOOLS, "dsp.py"), "utf8");
  for (const line of [
    "SYNTH_LOWPASS_HZ = 2000.0",
    "SYNTH_LOWPASS_ORDER = 4",
    "SYNTH_LOWPASS_RANGE = (1600.0, 2400.0)",
    "ERROR_LOWPASS_HZ = 1400.0",
    "FUNDAMENTAL_MAX_HZ = 1400.0",
    "EDGE_CHECK_S = 0.002",
    "EDGE_FLOOR_DB = -45.0",
    "CENTROID_MAX_HZ = 1350.0",
    "HIGH_BAND_HZ = 3000.0",
    "HIGH_SHARE_MAX = 0.05",
    "SYNTH_PEAK_DB = -1.5",
    "CUSTOM_PEAK_DB = -1.0",
    "DEAD_FLOOR_DB = -70.0",
    "JINGLE_MAX_S = 1.0",
    "SECOND_HARMONIC_DB = -16.0",
    "THIRD_HARMONIC_DB = -26.0",
    "HARMONIC_DECAY_RATIO = 2.5",
    "BUBBLE_LENGTH_S = (0.05, 0.095)",
    "PAIR_GAP_S = (0.055, 0.075)",
    "ERROR_LENGTH_S = (0.18, 0.23)",
    "TICK_LENGTH_S = (0.03, 0.04)",
    "TICK_CENTER_HZ = 550.0",
  ]) {
    assert.ok(dsp.includes(line), line);
  }
  assert.doesNotMatch(dsp, /square|sawtooth|random|noise/i);
  const build = readFileSync(join(TOOLS, "build_sounds.py"), "utf8");
  assert.match(build, /if spread > CENTROID_MAX_HZ:/);
  assert.match(build, /if share >= HIGH_SHARE_MAX:/);
  assert.match(build, /if peak > SYNTH_PEAK_DB:/);
  assert.match(build, /if max\(head, tail\) >= EDGE_FLOOR_DB:/);
  assert.match(build, /def check_probe\(name, cap, count\):/);
  assert.match(build, /"ffprobe"/);
  const custom = /def build_custom\(name, recipe\):\n([\s\S]*?)\n\n/.exec(build)?.[1] ?? "";
  assert.match(custom, /static_gain\(raw, target_lufs\(name\), CUSTOM_PEAK_DB\)/);
  assert.match(custom, /gentle_trim/);
  assert.doesNotMatch(custom, /lowpass|highpass|master|limit|soft_clip/);
});

test("watching a screen share sounds on intent only, in the calls category, even while deafened", () => {
  const session = readFileSync(join(UI, "src", "lib", "voiceSession.ts"), "utf8");
  const watch = /export function watchStream\([\s\S]*?\n}\n/.exec(session)?.[0] ?? "";
  assert.match(watch, /forgetStream\(dropped\.userId, dropped\.source\);/);
  assert.match(watch, /if \(source === "screen" && existing === undefined\) \{\n    playFx\("stream\.watch_start"\);/);
  assert.doesNotMatch(watch, /stopWatching\(/);
  const stop = /export function stopWatching\([\s\S]*?\n}\n/.exec(session)?.[0] ?? "";
  assert.match(stop, /if \(forgetStream\(userId, source\) && source === "screen"\) \{\n    playFx\("stream\.watch_stop"\);/);
  const store = readFileSync(join(UI, "src", "lib", "store.ts"), "utf8");
  assert.equal((`${store}${session}`.match(/stream\.watch_(start|stop)/g) ?? []).length, 2);
  const catalog = readFileSync(join(UI, "src", "lib", "audio", "soundCatalog.ts"), "utf8");
  assert.match(catalog, /"stream\.watch_start": "Je commence à regarder un partage d'écran",/);
  assert.match(catalog, /"stream\.watch_stop": "J'arrête de regarder un partage d'écran",/);
  for (const id of ["stream.watch_start", "stream.watch_stop"] as SoundId[]) {
    assert.equal(soundCategory(id), "calls");
    assert.equal(ROOM_SOUNDS.includes(id), false);
    const deafened = { dnd: false, deafened: true, streamerQuiet: false, settled: true, othersSpeaking: false, hour: 12 };
    assert.ok(situationGain(DEFAULT_SOUND_PREFS, id, deafened) > 0, id);
  }
});
