import assert from "node:assert/strict";
import { registerHooks } from "node:module";
import { test } from "node:test";
import { DEFAULT_ACTIVITY, readActivity } from "../src/lib/activityPrefs.ts";
import { GifWriter, compress, reduce } from "../src/lib/clips/gif.ts";
import { audible, levels, mixTracks, samplesOf } from "../src/lib/clips/mix.ts";
import { MomentDetector, SPEECH_LEVEL, loudness } from "../src/lib/clips/moments.ts";
import type { Moment } from "../src/lib/clips/moments.ts";
import { RING_BYTES_MAX, VideoRing } from "../src/lib/clips/ring.ts";
import type { VideoChunk } from "../src/lib/clips/ring.ts";
import { CLIP_MIN_MS, clampRange, clock, moveHandle, nearestKey, planCut, thumbnailTimes } from "../src/lib/clips/timeline.ts";
import { interleave, lengthBytes, muxWebm, opusHead } from "../src/lib/clips/webm.ts";
import { HANDOVER_MARGIN_MS, handoverSettled, newHandover, settleHandovers } from "../src/lib/handover.ts";
import { PLAIN_CONTEXT, parseMessage } from "../src/lib/markdown.ts";
import { bindIssue, normalizeCustomKeybinds } from "../src/lib/customKeybinds.ts";
import { DEFAULT_REPLAY_PREFS, REPLAY_TERMS, patchReplayPrefs, readReplayPrefs, replayWanted, writtenReplayPrefs } from "../src/lib/replayPrefs.ts";
import { ReplayBuffer } from "../src/lib/voiceReplay.ts";

registerHooks({
  resolve(specifier, context, next) {
    if (specifier.startsWith(".") && !/\.[a-z]+$/.test(specifier) && context.parentURL?.includes("/src/lib/") === true) {
      return next(`${specifier}.ts`, context);
    }
    return next(specifier, context);
  },
});

const { DRAFTS_MAX, DraftShelf, draftBytes } = await import("../src/lib/clips/drafts.ts");
const { FrameClock } = await import("../src/lib/clips/sound.ts");
const { pictureOf } = await import("../src/lib/clips/codec.ts");
const { chooseSaveSlot, clipFileName, clipMessage } = await import("../src/lib/clips/share.ts");

const SECOND = 1_000;

function chunk(at: number, key: boolean, size = 10): VideoChunk {
  return { at, key, data: new Uint8Array(size).fill(1) };
}

function reel(seconds: number, fps = 10): VideoChunk[] {
  return Array.from({ length: seconds * fps }, (_, index) => chunk((index * SECOND) / fps, index % fps === 0));
}

test("the picture buffer keeps only the wanted seconds, by whole groups of images starting with a key image", () => {
  const ring = new VideoRing(30);
  assert.equal(ring.push(chunk(0, false)), false, "nothing before a key image");
  for (const entry of reel(120)) {
    ring.push(entry);
  }
  const held = ring.since(0);
  assert.equal(held[0]?.key, true);
  assert.ok((held[0]?.at ?? 0) >= 88_000 && (held[0]?.at ?? 0) <= 90_000, String(held[0]?.at));
  assert.ok(ring.coveredMs(119_900) <= 31_000);
  assert.equal(ring.bytes, held.length * 10);
  assert.equal(ring.push(chunk(5, true)), false, "time never goes back");
  ring.trim(200_000);
  assert.ok(ring.size <= 10);
});

test("the picture buffer never exceeds its memory, even with images without a key, and overwrites what it forgets", () => {
  const ring = new VideoRing(60, 1_000);
  let highest = 0;
  for (let index = 0; index < 2_000; index += 1) {
    ring.push(chunk(index * 10, index % 5 === 0, 60));
    highest = Math.max(highest, ring.bytes);
  }
  assert.ok(highest <= 1_000, String(highest));
  const endless = new VideoRing(60, 1_000);
  for (let index = 0; index < 500; index += 1) {
    endless.push(chunk(index, index === 0, 60));
    assert.ok(endless.bytes <= 1_000);
  }
  const first = chunk(0, true);
  const wiped = new VideoRing(60);
  wiped.push(first);
  wiped.clear();
  assert.equal(wiped.bytes, 0);
  assert.ok(first.data.every((value) => value === 0));
  assert.equal(RING_BYTES_MAX, 67_108_864);
});

test("sixty seconds of a voice take under six megabytes and stop there", () => {
  const buffer = new ReplayBuffer(48_000, 60);
  const block = new Float32Array(48_000).fill(0.5);
  for (let second = 0; second < 90; second += 1) {
    buffer.write("1", 0, second * 48_000, block);
  }
  assert.equal(buffer.cut("1", 0, 48_000).some((value) => value !== 0), false, "the first second is gone");
  assert.equal(buffer.cut("1", 89 * 48_000, 48_000).every((value) => value !== 0), true);
  assert.equal(60 * 48_000 * Int16Array.BYTES_PER_ELEMENT, 5_760_000);
  buffer.purge("1");
  assert.equal(buffer.cut("1", 89 * 48_000, 48_000).some((value) => value !== 0), false);
});

test("the cut keeps its bounds inside the clip, one second long at least, whatever is asked", () => {
  assert.deepEqual(clampRange({ start: -50, end: 90_000 }, 30_000), { start: 0, end: 30_000 });
  assert.deepEqual(clampRange({ start: 29_900, end: 29_950 }, 30_000), { start: 29_000, end: 30_000 });
  assert.deepEqual(clampRange({ start: Number.NaN, end: Number.POSITIVE_INFINITY }, 30_000), { start: 0, end: 30_000 });
  assert.deepEqual(clampRange({ start: 3, end: 4 }, 500), { start: 0, end: 500 });
  assert.deepEqual(moveHandle({ start: 5_000, end: 9_000 }, "start", 20_000, 30_000), { start: 9_000 - CLIP_MIN_MS, end: 9_000 });
  assert.deepEqual(moveHandle({ start: 5_000, end: 9_000 }, "end", 0, 30_000), { start: 5_000, end: 5_000 + CLIP_MIN_MS });
  assert.deepEqual(moveHandle({ start: 5_000, end: 9_000 }, "end", 99_000, 30_000), { start: 5_000, end: 30_000 });
});

test("the exported images never include what was cut, with or without encoding again", () => {
  const chunks = reel(10);
  for (const [start, end] of [[0, 10_000], [2_300, 7_450], [2_000, 3_000], [8_950, 10_000], [2_050, 2_950]]) {
    const range = { start, end };
    const exact = planCut(chunks, range, true);
    assert.ok(exact !== null);
    assert.ok(exact.copy.every((entry) => entry.at >= start && entry.at < end));
    assert.ok(exact.copy.length === 0 || exact.copy[0]?.key === true);
    if (exact.redo !== null) {
      assert.equal(exact.origin, start);
      assert.equal(exact.redo.from, start);
      assert.equal(exact.redo.decode[0]?.key, true);
      assert.ok(exact.redo.to <= end);
    }
    const plain = planCut(chunks, range, false);
    assert.ok(plain === null || (plain.origin >= start && plain.redo === null && plain.copy.every((entry) => entry.at >= start && entry.at < end)));
  }
  assert.equal(planCut(chunks, { start: 2_050, end: 2_950 }, false), null, "no key image inside: nothing is copied rather than too much");
  assert.equal(planCut(chunks, { start: 2_000, end: 5_000 }, true)?.redo, null, "a cut on a key image is copied as is");
  assert.equal(nearestKey(chunks, 2_400), 2_000);
  assert.equal(nearestKey([], 1), null);
  assert.deepEqual(thumbnailTimes(10_000, 2), [2_500, 7_500]);
  assert.equal(clock(61_250), "1:01,3");
});

test("the mix adds the kept tracks, respects their level and never clips", () => {
  const pcm = (value: number, length = 100) => new Int16Array(length).fill(value * 32_768);
  const half = { left: pcm(0.5), right: pcm(0.25) };
  const mixed = mixTracks([{ pcm: half, gain: 1 }, { pcm: half, gain: 0 }], 50, 100);
  assert.equal(mixed.left[0], 0.5);
  assert.equal(mixed.right[0], 0.25);
  assert.equal(mixed.left[60], 0, "beyond the track there is silence");
  const loud = mixTracks([half, half, half].map((track) => ({ pcm: track, gain: 1 })), 0, 100);
  assert.ok(loud.left.every((value) => value === 1));
  assert.equal(audible(new Int16Array(48_000)), false);
  assert.equal(audible(pcm(0.1, 48_000)), true);
  assert.deepEqual(levels({ left: new Float32Array(0), right: new Float32Array(0) }, 4), []);
  assert.equal(levels(mixed, 4).length, 4);
  assert.equal(samplesOf(1_000), 48_000);
});

type Element = { id: number; from: number; to: number; at: number };

function elements(bytes: Uint8Array, from: number, to: number): Element[] {
  const found: Element[] = [];
  let at = from;
  while (at < to) {
    const start = at;
    const idWidth = Math.clz32((bytes[at] ?? 0) << 24) + 1;
    let id = 0;
    for (let index = 0; index < idWidth; index += 1) {
      id = id * 256 + (bytes[at + index] ?? 0);
    }
    at += idWidth;
    const width = Math.clz32((bytes[at] ?? 0) << 24) + 1;
    let size = (bytes[at] ?? 0) & (0xff >> width);
    for (let index = 1; index < width; index += 1) {
      size = size * 256 + (bytes[at + index] ?? 0);
    }
    at += width;
    found.push({ id, from: at, to: at + size, at: start });
    at += size;
  }
  assert.equal(at, to, "each element ends exactly where its parent says");
  return found;
}

const number = (bytes: Uint8Array, element: Element): number => bytes.subarray(element.from, element.to).reduce((sum, byte) => sum * 256 + byte, 0);

test("the WebM file is well formed: lengths, positions, tracks, clusters on key images and no personal detail", () => {
  const video = reel(12);
  const packets = Array.from({ length: 600 }, (_, index) => ({ at: index * 20, data: new Uint8Array(20).fill(7) }));
  const bytes = muxWebm({ width: 1_280, height: 720, durationMs: 12_000, video, audio: { channels: 2, sampleRate: 48_000, preSkip: 312, packets } });
  const [header, segment] = elements(bytes, 0, bytes.length);
  assert.equal(header?.id, 0x1a45dfa3);
  assert.ok(segment !== undefined && segment.id === 0x18538067);
  const parts = elements(bytes, segment.from, segment.to);
  const seeks = elements(bytes, parts[0]?.from ?? 0, parts[0]?.to ?? 0).map((seek) => elements(bytes, seek.from, seek.to));
  assert.equal(seeks.length, 3);
  for (const [target, position] of seeks) {
    assert.ok(target !== undefined && position !== undefined);
    const wanted = number(bytes, target);
    assert.equal(parts.find((part) => part.id === wanted)?.at, segment.from + number(bytes, position));
  }
  const tracks = parts.find((part) => part.id === 0x1654ae6b);
  assert.ok(tracks !== undefined);
  assert.equal(elements(bytes, tracks.from, tracks.to).length, 2);
  const clusters = parts.filter((part) => part.id === 0x1f43b675);
  assert.equal(clusters.length, 12);
  let frames = 0;
  let sounds = 0;
  for (const cluster of clusters) {
    const [time, ...blocks] = elements(bytes, cluster.from, cluster.to);
    assert.ok(time !== undefined && time.id === 0xe7);
    assert.equal((bytes[(blocks[0]?.from ?? 0) + 3] ?? 0) & 0x80, 0x80, "a cluster starts with a key image");
    for (const block of blocks) {
      const track = (bytes[block.from] ?? 0) & 0x7f;
      frames += track === 1 ? 1 : 0;
      sounds += track === 2 ? 1 : 0;
    }
  }
  assert.deepEqual([frames, sounds], [video.length, packets.length]);
  const cues = parts.find((part) => part.id === 0x1c53bb6b);
  assert.ok(cues !== undefined);
  for (const cue of elements(bytes, cues.from, cues.to)) {
    const [, places] = elements(bytes, cue.from, cue.to);
    const position = elements(bytes, places?.from ?? 0, places?.to ?? 0)[1];
    assert.ok(position !== undefined && clusters.some((cluster) => cluster.at === segment.from + number(bytes, position)));
  }
  const text = Buffer.from(bytes.subarray(0, clusters[0]?.at)).toString("latin1");
  assert.match(text, /webm/);
  assert.deepEqual(text.match(/rcord/g)?.length, 2, "only the name of the application is written");
  assert.deepEqual([...opusHead(2, 312, 48_000).subarray(0, 12)], [...Buffer.from("OpusHead"), 1, 2, 56, 1]);
  assert.deepEqual([...lengthBytes(126)], [0xfe]);
  assert.deepEqual([...lengthBytes(127)], [0x40, 0x7f]);
  const silent = muxWebm({ width: 2, height: 2, durationMs: 1_000, video: reel(1), audio: null });
  assert.ok(!Buffer.from(silent).includes("A_OPUS"));
  assert.ok(interleave({ width: 2, height: 2, durationMs: 1, video: reel(1), audio: null }).every((block, index, all) => index === 0 || block.at >= (all[index - 1]?.at ?? 0)));
});

function expand(packed: Uint8Array, depth: number, expected: number): number[] {
  const clear = 1 << depth;
  let width = depth + 1;
  let table: number[][] = [];
  let bit = 0;
  let previous: number[] | null = null;
  const out: number[] = [];
  const reset = (): void => {
    table = Array.from({ length: clear + 2 }, (_, index) => [index]);
    width = depth + 1;
    previous = null;
  };
  reset();
  for (;;) {
    let code = 0;
    for (let index = 0; index < width; index += 1) {
      code |= (((packed[bit >> 3] ?? 0) >> (bit & 7)) & 1) << index;
      bit += 1;
    }
    if (code === clear) {
      reset();
      continue;
    }
    if (code === clear + 1) {
      return out;
    }
    const known = table[code];
    const entry: number[] = known ?? [...(previous ?? []), (previous ?? [])[0] ?? 0];
    assert.ok(known !== undefined || code === table.length, `code ${code}`);
    out.push(...entry);
    if (previous !== null && table.length < 4_096) {
      table.push([...previous, entry[0] ?? 0]);
      if (table.length === 1 << width && width < 12) {
        width += 1;
      }
    }
    previous = entry;
    assert.ok(out.length <= expected);
  }
}

test("the silent loop is a readable GIF: palette, compression and transparent repeats", async () => {
  let seed = 7;
  const random = (): number => (seed = (seed * 1_103_515_245 + 12_345) % 2_147_483_648);
  for (const indexes of [new Uint8Array(20_000), Uint8Array.from({ length: 60_000 }, () => random() % 256), Uint8Array.from({ length: 30_000 }, (_, index) => index % 7), Uint8Array.of(3)]) {
    assert.deepEqual(expand(compress(indexes, 8), 8, indexes.length), [...indexes]);
  }
  const pixels = new Uint8ClampedArray(64 * 4 * 4);
  for (let index = 0; index < pixels.length; index += 1) {
    pixels[index] = random() % 256;
  }
  const { palette, indexes } = reduce(pixels, 16);
  assert.equal(palette.length, 48);
  assert.ok(indexes.every((value) => value < 16));
  const plain = reduce(new Uint8ClampedArray([255, 0, 0, 255, 0, 0, 255, 255]), 255);
  assert.deepEqual([...plain.indexes].map((entry) => [...plain.palette.subarray(entry * 3, entry * 3 + 3)]), [[255, 0, 0], [0, 0, 255]]);
  const writer = new GifWriter(64, 4);
  writer.add(pixels, 83);
  writer.add(pixels, 83);
  const blob = writer.finish();
  const bytes = new Uint8Array(await blob.arrayBuffer());
  assert.equal(Buffer.from(bytes.subarray(0, 6)).toString("latin1"), "GIF89a");
  assert.equal(blob.type, "image/gif");
  assert.equal(bytes.at(-1), 0x3b);
  assert.ok(bytes.length < 64 * 4 * 2 + 2 * 900, "an image that does not change costs almost nothing");
});

function listen(detector: MomentDetector, from: number, ms: number, voices: Record<string, (at: number) => number>): Moment[] {
  const found: Moment[] = [];
  for (let at = from; at < from + ms; at += 40) {
    for (const [userId, level] of Object.entries(voices)) {
      const moment = detector.hear(userId, at, level(at));
      if (moment !== null) {
        found.push(moment);
      }
    }
  }
  return found;
}

const talk = (at: number): number => 0.04 + 0.01 * Math.sin(at / 700);
const laugh = (at: number): number => (at % 200 < 90 ? 0.12 : 0.01);

test("ordinary talk is no strong moment, several voices together, laughter and a burst are", () => {
  assert.deepEqual(listen(new MomentDetector("medium", 60), 0, 60_000, { "1": talk }), []);
  assert.deepEqual(listen(new MomentDetector("medium", 60), 0, 20_000, { "1": talk, "2": () => 0 }), []);
  assert.deepEqual(listen(new MomentDetector("medium", 60), 0, 20_000, { "1": () => SPEECH_LEVEL / 2, "2": () => SPEECH_LEVEL / 2, "3": () => 0.001 }), []);
  assert.equal(listen(new MomentDetector("medium", 60), 0, 5_000, { "1": talk, "2": talk, "3": talk })[0]?.kind, "voices");
  assert.equal(listen(new MomentDetector("medium", 60), 0, 5_000, { "1": laugh })[0]?.kind, "laughter");
  const shouting = new MomentDetector("medium", 60);
  assert.deepEqual(listen(shouting, 0, 8_000, { "1": talk }), []);
  assert.equal(listen(shouting, 8_000, 400, { "1": () => 0.4 })[0]?.kind, "burst");
  assert.equal(loudness(new Float32Array(10).fill(0.5)), 0.5);
  assert.equal(loudness([]), 0);
});

test("two strong moments are never closer than the chosen pause", () => {
  for (const pause of [30, 60, 120, 300] as const) {
    const moments = listen(new MomentDetector("high", pause), 0, 700_000, { "1": talk, "2": talk });
    assert.ok(moments.length >= 2, String(pause));
    for (let index = 1; index < moments.length; index += 1) {
      assert.ok((moments[index]?.at ?? 0) - (moments[index - 1]?.at ?? 0) >= pause * SECOND, String(pause));
    }
  }
});

test("a voice that is no longer allowed stops counting at once", () => {
  const detector = new MomentDetector("high", 30);
  assert.deepEqual(listen(detector, 0, 1_000, { "1": talk, "2": talk }), []);
  detector.forget("2");
  assert.deepEqual(listen(detector, 1_000, 5_000, { "1": talk }), []);
});

test("the shelf keeps a few recent clips within its memory and overwrites those it drops", () => {
  const seen: number[] = [];
  const shelf = new DraftShelf((drafts) => seen.push(drafts.length), 5_000);
  const draft = (size: number) => ({
    takenAt: 1, channelId: "70", owner: "1", own: true, width: 2, height: 2, fps: 30, bitrate: 1, duration: 1_000,
    video: [chunk(0, true, size)], voices: [], sound: null, moment: null,
  });
  const first = shelf.add(draft(100));
  const data = first.video[0]?.data;
  for (let index = 0; index < DRAFTS_MAX; index += 1) {
    shelf.add(draft(100));
  }
  assert.equal(shelf.list.length, DRAFTS_MAX);
  assert.equal(shelf.find(first.id), null);
  assert.ok(data?.every((value) => value === 0));
  shelf.add(draft(4_900));
  assert.ok(shelf.bytes <= 5_000 && shelf.list.length === 2, `${shelf.bytes}`);
  assert.equal(draftBytes(shelf.list[0] ?? first), 4_900);
  shelf.clear();
  assert.equal(shelf.bytes, 0);
  assert.equal(seen.at(-1), 0);
});

test("the sound clock follows the quickest delivery and forgets an old drift", () => {
  const sound = new FrameClock(48_000);
  assert.equal(sound.frameAt(0), null);
  sound.note(48_000, 1_080);
  sound.note(96_000, 2_010);
  sound.note(144_000, 3_200);
  assert.equal(sound.frameAt(2_010), 96_000);
  sound.note(48_000 * 40, 40_500);
  assert.equal(sound.frameAt(40_500), 48_000 * 40);
});

test("a slot given to somebody else is settled only after an answer that came later, plus a margin", () => {
  const handover = newHandover();
  assert.equal(handoverSettled(handover, 10_000), false);
  handover.turn = 3;
  settleHandovers([handover], 2, 1_000);
  assert.equal(handoverSettled(handover, 99_000), false, "an answer asked before does not count");
  settleHandovers([handover], 3, 2_000);
  assert.equal(handoverSettled(handover, 2_000 + HANDOVER_MARGIN_MS - 1), false);
  assert.equal(handoverSettled(handover, 2_000 + HANDOVER_MARGIN_MS), true);
});

test("the clip keeps the shape of the picture, inside the chosen quality", () => {
  assert.deepEqual([pictureOf("720p30", 1_920, 1_080, false).width, pictureOf("720p30", 1_920, 1_080, false).height], [1_280, 720]);
  assert.deepEqual([pictureOf("1080p60", 640, 360, false).width, pictureOf("1080p60", 640, 360, true).width], [640, 1_920]);
  const tall = pictureOf("720p30", 1_081, 1_921, false);
  assert.ok(tall.width % 2 === 0 && tall.height % 2 === 0 && tall.height <= 720);
});

test("clips are off by default, unknown choices fall back and an old choice of two minutes becomes sixty seconds", () => {
  assert.equal(DEFAULT_ACTIVITY.clips.enabled, false);
  assert.equal(DEFAULT_ACTIVITY.clips.allowMine, false);
  assert.equal(DEFAULT_ACTIVITY.clips.auto.enabled, false);
  const read = (clips: unknown) => readActivity(JSON.stringify({ clips })).clips;
  assert.equal(read({ duration: 120 }).duration, 60);
  assert.equal(read({ duration: 7 }).duration, 30);
  assert.equal(read({ enabled: "oui", allowMine: 1 }).allowMine, false);
  assert.deepEqual(read({ enabled: true, auto: { enabled: true, sensitivity: "folle", pause: 1 } }).auto, { enabled: true, sensitivity: "medium", pause: 60 });
});

test("an agreement given for the thirty seconds of the Replay is asked again before it covers clips, a refusal stays", () => {
  const old = readReplayPrefs(JSON.stringify({ enabled: true, channels: { "10": true, "11": false } }));
  assert.deepEqual(old, { enabled: false, channels: { "11": false }, renew: true });
  assert.equal(replayWanted(old, "10"), false);
  assert.deepEqual(readReplayPrefs(JSON.stringify({ enabled: false, channels: { "11": false } })), { enabled: false, channels: { "11": false } });
  const kept = patchReplayPrefs(old, { channel: { id: "12", wanted: false } });
  assert.equal(readReplayPrefs(JSON.stringify(writtenReplayPrefs(kept))).renew, true);
  const renewed = patchReplayPrefs(kept, { enabled: true });
  assert.equal(renewed.renew, undefined);
  assert.deepEqual(readReplayPrefs(JSON.stringify(writtenReplayPrefs(renewed))), { enabled: true, channels: { "11": false, "12": false } });
  assert.equal(writtenReplayPrefs(DEFAULT_REPLAY_PREFS).terms, REPLAY_TERMS);
});

test("a letter saves a clip from another application only with a modifier key", () => {
  const bind = (combo: string) => normalizeCustomKeybinds([{ id: "a1", action: "save-clip", combo, enabled: true, global: true }])[0];
  assert.deepEqual([bind("Ctrl+Alt+C")?.action, bind("Ctrl+Alt+C")?.global], ["save-clip", true]);
  assert.equal(bind("C")?.global ?? false, false);
  assert.equal(bind("Shift+C")?.global ?? false, false);
  assert.equal(bindIssue({ id: "a1", action: "save-clip", combo: "C", enabled: true, global: true }), "needs-modifier");
});

function shownText(node: unknown): string {
  if (Array.isArray(node)) {
    return node.map(shownText).join("");
  }
  const { text, children } = node as { text?: string; children?: unknown };
  return children === undefined ? (text ?? "") : shownText(children);
}

test("the file name and the message carry only what was typed", () => {
  const taken = new Date(2026, 11, 24, 9, 5, 7).getTime();
  assert.equal(clipFileName("", taken, "webm"), "clip-2026-12-24-090507.webm");
  assert.equal(clipFileName("  Été : l'exploit !! ", taken, "gif"), "ete-l-exploit-2026-12-24-090507.gif");
  assert.equal(clipFileName("../../etc", taken, "webm"), "etc-2026-12-24-090507.webm");
  assert.equal(clipMessage("", ""), "");
  assert.equal(clipMessage("Un **beau** coup", " bravo "), "**Un \\*\\*beau\\*\\* coup**\nbravo");
  assert.equal(clipMessage("Le but **décisif**", ""), "Le but \\*\\*décisif\\*\\*");
  for (const title of ["Un **beau** coup", "Le but **décisif**", "a_b_ ~~c~~ `d` [e](f) <@1> ||g||", "\\", "*"]) {
    assert.equal(shownText(parseMessage(clipMessage(title, ""), PLAIN_CONTEXT).blocks), title, title);
  }
  assert.ok(clipMessage("x".repeat(500), "y".repeat(5_000)).length <= 100 + 4 + 1 + 500);
});

test("a clip whose agreement is withdrawn while its file is being written is never kept", async () => {
  const written: string[] = [];
  let refusal: string | null = null;
  let silent = false;
  let withdrawn: "open" | "write" | null = null;
  const at = (step: "open" | "write"): void => {
    written.push(step);
    if (withdrawn === step) {
      refusal = "Un accord vient d'être retiré.";
    }
  };
  const ask = async (): Promise<string | null> => (silent ? "Le serveur ne répond pas." : refusal);
  const before = Object.getOwnPropertyDescriptor(globalThis, "window");
  Object.defineProperty(globalThis, "window", {
    configurable: true,
    value: {
      showSaveFilePicker: async () => ({
        createWritable: async () => {
          at("open");
          return { write: async () => at("write"), close: async () => void written.push("close"), abort: async () => void written.push("abort") };
        },
      }),
    },
  });
  const save = async (native = true): Promise<string[]> => {
    written.length = 0;
    refusal = null;
    const slot = await chooseSaveSlot("clip.webm", native, () => refusal, ask);
    await slot?.write(new Blob(["x"]));
    return [...written];
  };
  try {
    assert.deepEqual(await save(), ["open", "write", "close"]);
    withdrawn = "open";
    await assert.rejects(save(), /accord/);
    assert.deepEqual(written, ["open", "abort"]);
    withdrawn = "write";
    await assert.rejects(save(), /accord/);
    assert.deepEqual(written, ["open", "write", "abort"], "the file is thrown away instead of being closed");
    withdrawn = null;
    silent = true;
    await assert.rejects(save(), /ne répond pas/);
    assert.deepEqual(written, []);
    await assert.rejects(save(false), /ne répond pas/);
  } finally {
    if (before === undefined) {
      Reflect.deleteProperty(globalThis, "window");
    } else {
      Object.defineProperty(globalThis, "window", before);
    }
  }
});
