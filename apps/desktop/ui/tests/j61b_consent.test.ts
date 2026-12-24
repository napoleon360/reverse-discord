import assert from "node:assert/strict";
import { beforeEach, test } from "node:test";
import { get } from "svelte/store";
import { answers, encoders, holdEncoders, marksOf, openRig, pass, presence, room, sent, settle, stream } from "./support/clipRig.ts";
import type { AppState, Room } from "./support/clipRig.ts";

const { control, store, prefs, state, toasts } = await openRig();
const { app } = store;
const { describeShare } = await import("../src/lib/clips/consent.ts");

const ALICE = "1";
const BOB = "2";
const CAROL = "3";
const DAN = "4";
const PICTURE = 200;
const OWN_VOICE = 21;
const BOB_VOICE = 42;
const CAROL_VOICE = 63;
const DAN_VOICE = 84;
const SOUND = 105;

let linked: Room = room();

function change(patch: Partial<AppState>): void {
  app.update((current) => ({ ...current, ...patch }));
  control.syncClips(linked as never, get(app));
}

function seat(userId: string, patch: Parameters<typeof presence>[0] | null): void {
  const voiceStates = { ...get(app).voiceStates };
  if (patch === null) {
    delete voiceStates[userId];
  } else {
    voiceStates[userId] = presence({ ...voiceStates[userId], ...patch });
  }
  change({ voiceStates });
}

function clips(patch: Partial<ReturnType<typeof prefs.loadActivity>["clips"]>): void {
  const current = prefs.loadActivity();
  prefs.storeActivity({ ...current, clips: { ...current.clips, ...patch } });
}

function heard(userId: string, mark: number, settled = true): void {
  linked.voices.set(userId, { stream: stream(mark), settled });
}

function samplesOf(id: number): Map<string, Set<number>> {
  const draft = control.shelf.find(id);
  assert.ok(draft !== null);
  return new Map(draft.voices.map((voice) => [voice.userId, new Set([...voice.pcm].map((value) => Math.round(Math.abs(value) / 128)).filter((value) => value > 0))]));
}

function kept(id: number): boolean {
  return control.shelf.find(id) !== null;
}

function sounding(id: number): boolean {
  return (control.shelf.find(id)?.sound ?? null) !== null;
}

function saved(): number {
  const outcome = control.saveClip();
  assert.ok(outcome.ok, outcome.ok ? "" : outcome.reason);
  return outcome.id;
}

function refused(): string {
  const outcome = control.saveClip();
  assert.equal(outcome.ok, false);
  return outcome.ok ? "" : outcome.reason;
}

function watching(settled = true): void {
  const video = stream(PICTURE);
  linked.screens.set(BOB, { video: { stream: video, settled }, sound: null });
  change({ watching: [{ userId: BOB, source: "screen", quality: "auto", stream: video, held: false }] as never, focusedStream: `${BOB}:screen` });
}

function watchedVideo(): ReturnType<typeof stream> {
  return linked.screens.get(BOB)?.video?.stream as ReturnType<typeof stream>;
}

function signIn(id: string): void {
  change({ user: { id, username: `compte${id}` } as never });
}

beforeEach(async () => {
  holdEncoders(false);
  linked = room();
  change({ user: null, voice: { ...get(app).voice, connected: false, channelId: null }, watching: [], voiceStates: {}, screenSharing: false, localVideo: { screen: null, camera: null } });
  clips({ enabled: true, duration: 30, quality: "720p30", includeVoice: true, allowMine: false, auto: { enabled: false, sensitivity: "high", pause: 30 } });
  signIn(ALICE);
  await pass(1_000);
  sent.length = 0;
  answers.length = 0;
  change({
    gatewayStatus: "online",
    whisper: { ...get(app).whisper, targets: [], from: [] },
    voice: { ...get(app).voice, connected: true, suspended: false, guildId: "7", channelId: "70" },
    voiceStates: {
      [ALICE]: presence({ allowReplay: true }),
      [BOB]: presence({ streaming: true, allowClips: true, allowReplay: true }),
      [CAROL]: presence(),
      [DAN]: presence({ allowReplay: true }),
    },
  });
  heard(ALICE, OWN_VOICE);
  heard(BOB, BOB_VOICE);
  heard(CAROL, CAROL_VOICE);
  heard(DAN, DAN_VOICE);
  await settle();
});

test("a clip of a watched stream holds its picture and only the voices whose owners agreed", async () => {
  watching();
  await pass(5_000);
  const id = saved();
  const draft = control.shelf.find(id);
  assert.deepEqual([...marksOf(draft?.video ?? [])], [PICTURE]);
  assert.deepEqual([...samplesOf(id).keys()].sort(), [ALICE, BOB, DAN]);
  assert.deepEqual([...(samplesOf(id).get(BOB) ?? [])], [BOB_VOICE]);
  assert.ok((draft?.duration ?? 0) > 3_000 && (draft?.duration ?? 0) <= 5_100);
  assert.equal(sent.length, 0, "nothing leaves the device");
});

test("without the emitter's agreement no frame is ever encoded and no clip can be saved", async () => {
  seat(BOB, { allowClips: false });
  const before = encoders.length;
  watching();
  await pass(5_000);
  assert.equal(encoders.length, before);
  assert.equal(get(state.clipStatus)?.phase, "idle");
  assert.match(refused(), /l'auteur autorise les clips/);
});

test("without one's own voice agreement nobody else's voice is kept", async () => {
  seat(ALICE, { allowReplay: false });
  watching();
  await pass(4_000);
  assert.equal(control.shelf.find(saved())?.voices.length, 0);
});

test("a voice agreement withdrawn while the buffer runs erases that voice, and giving it again starts from nothing", async () => {
  watching();
  await pass(4_000);
  seat(DAN, { allowReplay: false });
  await pass(500);
  assert.deepEqual([...samplesOf(saved()).keys()].sort(), [ALICE, BOB]);
  (linked.voices.get(DAN)?.stream as ReturnType<typeof stream>).mark = 99;
  seat(DAN, { allowReplay: true });
  await pass(2_000);
  assert.deepEqual([...(samplesOf(saved()).get(DAN) ?? [])], [99]);
});

test("a stream agreement withdrawn while the buffer runs erases the picture, also the frames still being encoded", async () => {
  watching();
  await pass(3_000);
  holdEncoders(true);
  await pass(300);
  seat(BOB, { allowClips: false });
  assert.match(refused(), /l'auteur autorise les clips/);
  holdEncoders(false);
  watchedVideo().mark = 50;
  seat(BOB, { allowClips: true });
  await pass(3_000);
  assert.deepEqual([...marksOf(control.shelf.find(saved())?.video ?? [])], [50]);
});

test("a clip already saved loses the picture or the voice whose owner withdraws before it is exported", async () => {
  watching();
  await pass(4_000);
  const id = saved();
  const draft = control.shelf.find(id);
  const danVoice = draft?.voices.find((voice) => voice.userId === DAN)?.pcm;
  const chunks = draft?.video ?? [];
  assert.equal(control.permitFor(id, [ALICE, BOB, DAN], false), null);
  seat(DAN, { allowReplay: false });
  assert.match(control.permitFor(id, [ALICE, BOB, DAN], false) ?? "", /accord vient d'être retiré/);
  assert.equal(control.permitFor(id, [ALICE, BOB], false), null);
  assert.ok(!samplesOf(id).has(DAN));
  assert.ok(danVoice !== undefined && danVoice.every((value) => value === 0), "the erased voice is overwritten in memory");
  seat(DAN, { allowReplay: true });
  assert.ok(!samplesOf(id).has(DAN), "an agreement given again does not bring the voice back");
  seat(BOB, { allowClips: false });
  assert.equal(kept(id), false);
  assert.deepEqual([...marksOf(chunks)], [0]);
  assert.match(control.permitFor(id, [ALICE], false) ?? "", /n'existe plus/);
  assert.deepEqual(get(state.clipCards), []);
});

test("the emitter who leaves, moves, stops sharing or is taken away from the call takes the clip and the buffer away", async () => {
  const exits: [string, () => void][] = [
    ["left", () => seat(BOB, null)],
    ["moved", () => seat(BOB, { channelId: "71" })],
    ["share stopped or cut for lack of right", () => seat(BOB, { streaming: false, allowClips: true })],
    ["another device took the place", () => seat(BOB, { streaming: false, allowClips: false, allowReplay: false })],
  ];
  for (const [why, leave] of exits) {
    seat(BOB, { channelId: "70", streaming: true, allowClips: true, allowReplay: true });
    watching();
    await pass(3_000);
    const id = saved();
    leave();
    assert.equal(kept(id), false, why);
    refused();
    assert.notEqual(get(state.clipStatus)?.phase, "recording", why);
  }
});

test("a speaker who leaves takes their voice away from the buffer and from the clips", async () => {
  watching();
  await pass(3_000);
  const id = saved();
  seat(DAN, null);
  assert.ok(!samplesOf(id).has(DAN));
  linked.voices.delete(DAN);
  await pass(1_000);
  assert.ok(!samplesOf(saved()).has(DAN));
});

test("a suspended place or a lost gateway stops the buffer, blocks the export and never resumes with old seconds", async () => {
  const cuts: [string, () => void, () => void][] = [
    ["suspended", () => change({ voice: { ...get(app).voice, suspended: true } }), () => change({ voice: { ...get(app).voice, suspended: false } })],
    ["gateway lost", () => change({ gatewayStatus: "reconnecting" as never }), () => change({ gatewayStatus: "online" })],
  ];
  for (const [why, cut, back] of cuts) {
    watching();
    watchedVideo().mark = PICTURE;
    await pass(3_000);
    const id = saved();
    cut();
    assert.match(control.permitFor(id, [ALICE, BOB], false) ?? "", /interrompue/, why);
    refused();
    watchedVideo().mark = 77;
    await pass(2_000);
    refused();
    back();
    await pass(2_000);
    assert.equal(control.permitFor(id, [ALICE, BOB], false), null, why);
    assert.deepEqual([...marksOf(control.shelf.find(saved())?.video ?? [])], [77], why);
    assert.ok((control.shelf.list[0]?.duration ?? 0) < 2_200, why);
  }
});

test("an agreement withdrawn while the gateway was away is applied before any export", async () => {
  watching();
  await pass(3_000);
  const id = saved();
  change({ gatewayStatus: "reconnecting" as never });
  change({ gatewayStatus: "online", voiceStates: { ...get(app).voiceStates, [BOB]: presence({ streaming: true, allowReplay: true }) } });
  assert.equal(kept(id), false);
});

test("leaving the call or changing channel drops what belonged to others", async () => {
  watching();
  await pass(3_000);
  const id = saved();
  change({ voice: { ...get(app).voice, connected: false, channelId: null }, watching: [] });
  assert.equal(kept(id), false);
  assert.equal(get(state.clipStatus), null);
});

test("a stream handed over to somebody else in the same slot is not read before it settles", async () => {
  watching(false);
  await pass(2_000);
  refused();
  heard(DAN, DAN_VOICE, false);
  watching();
  await pass(3_000);
  assert.ok(!samplesOf(saved()).has(DAN));
});

test("whispers stay out of the clip, received or sent", async () => {
  watching();
  change({ whisper: { ...get(app).whisper, from: [DAN], targets: [BOB] } });
  await pass(3_000);
  assert.deepEqual([...samplesOf(saved()).keys()], [BOB]);
});

test("the sound of a stream is kept only while everybody in the channel agrees, and falls with the first who does not", async () => {
  const media = { stream: stream(SOUND, { sound: true }), settled: true };
  watching();
  linked.screens.set(BOB, { video: linked.screens.get(BOB)?.video ?? null, sound: media });
  await pass(3_000);
  assert.equal(sounding(saved()), false);
  assert.equal(get(state.clipStatus)?.soundLeftOut, true);
  seat(CAROL, { allowReplay: true });
  await pass(3_000);
  const id = saved();
  assert.deepEqual([...(control.shelf.find(id)?.sound?.witnesses ?? [])].sort(), [ALICE, BOB, CAROL, DAN]);
  assert.equal(control.permitFor(id, [], true), null);
  seat(CAROL, { allowReplay: false });
  assert.equal(sounding(id), false);
  assert.match(control.permitFor(id, [], true) ?? "", /son du partage n'est plus/);
  await pass(500);
  assert.equal(sounding(saved()), false);
});

test("the sound of a stream handed over in the same slot is not read before it settles", async () => {
  const sound = stream(SOUND, { sound: true });
  const hear = (settled: boolean): void => {
    linked.screens.set(BOB, { video: linked.screens.get(BOB)?.video ?? null, sound: { stream: sound, settled } });
  };
  seat(CAROL, { allowReplay: true });
  watching();
  hear(false);
  await pass(3_000);
  assert.equal(sounding(saved()), false);
  hear(true);
  await pass(3_000);
  assert.equal(sounding(saved()), true);
});

test("one's own share is clipped, its isolated sound too, and stays after leaving with one's own voice only", async () => {
  const screen = stream(PICTURE, { sound: true });
  seat(ALICE, { streaming: true });
  change({ screenSharing: true, localVideo: { screen, camera: null } });
  await pass(4_000);
  const id = saved();
  assert.deepEqual([...samplesOf(id).keys()].sort(), [ALICE, BOB, DAN]);
  assert.deepEqual(control.shelf.find(id)?.sound?.witnesses, []);
  change({ voice: { ...get(app).voice, connected: false, channelId: null }, screenSharing: false, localVideo: { screen: null, camera: null } });
  assert.deepEqual([...samplesOf(id).keys()], [ALICE]);
  assert.equal(control.permitFor(id, [ALICE], true), null);
});

test("a whole screen that may show a camera or a refused stream pauses the clip and withdraws the agreement given to viewers", async () => {
  const screen = stream(PICTURE, { surface: "monitor" });
  clips({ allowMine: true });
  seat(ALICE, { streaming: true });
  change({ screenSharing: true, localVideo: { screen, camera: null } });
  await pass(3_000);
  assert.deepEqual(sent.at(-1)?.body, { allow_stream_clips: true });
  seat(ALICE, { allowClips: true });
  screen.mark = 150;
  change({ watching: [{ userId: CAROL, source: "camera", quality: "auto", stream: stream(9), held: false }] as never });
  await pass(1_000);
  assert.deepEqual(sent.at(-1)?.body, { allow_stream_clips: false });
  assert.equal(get(state.clipStatus)?.pause, "others");
  assert.deepEqual([...marksOf(control.shelf.find(saved())?.video ?? [])], [PICTURE]);
  seat(ALICE, { allowClips: false });
  screen.mark = 170;
  change({ watching: [] });
  await pass(1_000);
  assert.deepEqual(sent.at(-1)?.body, { allow_stream_clips: false }, "the agreement waits for the margin");
  await pass(3_000);
  assert.deepEqual(sent.at(-1)?.body, { allow_stream_clips: true });
  assert.ok(!marksOf(control.shelf.find(saved())?.video ?? []).has(150));
});

test("a whole screen never keeps the stream, the preview or the open clip of somebody else, even one who agrees", async () => {
  watching();
  await pass(4_000);
  const theirs = saved();
  const screen = stream(PICTURE, { surface: "monitor" });
  const [entry] = get(app).watching;
  seat(ALICE, { streaming: true });
  change({ screenSharing: true, localVideo: { screen, camera: null }, watching: [] });
  await pass(4_000);
  assert.equal(get(state.clipStatus)?.pause, null);
  let mark = 150;
  for (const [show, hide] of [
    [() => change({ watching: [entry] as never }), () => change({ watching: [] })],
    [() => state.previewedStream.set(CAROL), () => state.previewedStream.set(null)],
    [() => state.clipEditor.set(theirs), () => state.clipEditor.set(null)],
  ]) {
    screen.mark = mark;
    show?.();
    await pass(1_000);
    assert.equal(get(state.clipStatus)?.pause, "others", String(mark));
    screen.mark = PICTURE;
    hide?.();
    await pass(3_000);
    assert.equal(get(state.clipStatus)?.pause, null, String(mark));
    assert.deepEqual([...marksOf(control.shelf.find(saved())?.video ?? [])], [PICTURE], String(mark));
    mark += 5;
  }
});

test("a shared tab counts as apart only when the browser proves it is not rcord itself", async () => {
  let handle: object | null = { handle: "rcord" };
  const screen = stream(PICTURE, { sound: true, handle: () => handle });
  seat(ALICE, { streaming: true });
  change({ screenSharing: true, localVideo: { screen, camera: null } });
  await pass(3_000);
  assert.equal(get(state.clipStatus)?.sound, false, "the sound of rcord itself carries a refused voice");
  change({ watching: [{ userId: CAROL, source: "camera", quality: "auto", stream: stream(9), held: false }] as never });
  await pass(1_000);
  assert.equal(get(state.clipStatus)?.pause, "others");
  change({ watching: [] });
  handle = null;
  await pass(4_000);
  assert.equal(get(state.clipStatus)?.sound, true);
  const apart = saved();
  screen.mark = 150;
  handle = { handle: "rcord" };
  change({ watching: [{ userId: CAROL, source: "camera", quality: "auto", stream: stream(9), held: false }] as never });
  assert.equal(control.saveClip().ok, false, "nothing kept before the switch to rcord is saved after it");
  await pass(1_000);
  assert.equal(control.saveClip().ok, false);
  assert.ok(!marksOf(control.shelf.find(apart)?.video ?? []).has(150));
  const silent = { getVideoTracks: () => [{ readyState: "live", getSettings: () => ({ displaySurface: "browser" }) }] } as unknown as MediaStream;
  assert.deepEqual(describeShare(silent, null), { surface: "open", soundApart: false }, "a browser that cannot tell is not trusted");
});

test("the agreement on one's own share is off by default, follows the setting and spares a server that refuses", async () => {
  await pass(3_000);
  assert.equal(sent.length, 0);
  answers.push({ status: 500 }, { status: 500 }, { status: 500 });
  clips({ allowMine: true });
  await pass(10_000);
  const asked = sent.filter((entry) => entry.path.endsWith("/voice/state"));
  assert.ok(asked.length >= 4 && asked.length <= 20, String(asked.length));
  assert.ok(asked.every((entry) => entry.method === "PATCH" && (entry.body as { allow_stream_clips: boolean }).allow_stream_clips));
});

test("signing out or changing account erases the buffer, the clips and the open editor", async () => {
  for (const next of [null, "9"]) {
    signIn(ALICE);
    watching();
    await pass(3_000);
    const id = saved();
    const chunks = control.shelf.find(id)?.video ?? [];
    const voices = control.shelf.find(id)?.voices.map((voice) => voice.pcm) ?? [];
    state.clipEditor.set(id);
    if (next === null) {
      change({ user: null });
    } else {
      signIn(next);
    }
    assert.equal(control.shelf.list.length, 0);
    assert.equal(get(state.clipEditor), null);
    assert.deepEqual(get(state.clipCards), []);
    assert.deepEqual([...marksOf(chunks)], [0]);
    assert.ok(voices.every((pcm) => pcm.every((value) => value === 0)));
    refused();
  }
});

test("turning the clips off empties the buffer at once and keeps the saved clips", async () => {
  watching();
  await pass(3_000);
  const id = saved();
  clips({ enabled: false });
  assert.match(refused(), /désactivés/);
  assert.equal(get(state.clipStatus), null);
  assert.equal(kept(id), true);
});

test("an automatic clip waits for the end of the moment, listens only to agreed voices and proposes the editor without sending anything", async () => {
  clips({ auto: { enabled: true, sensitivity: "high", pause: 30 } });
  watching();
  seat(BOB, { allowReplay: false });
  seat(DAN, { allowReplay: false });
  toasts.toasts.set([]);
  await pass(8_000);
  assert.equal(control.shelf.list.length, 0, "one agreed voice alone is no moment");
  seat(DAN, { allowReplay: true });
  await pass(3_000);
  assert.equal(control.shelf.list.length, 0);
  await pass(4_000);
  assert.equal(control.shelf.list.length, 1);
  assert.equal(control.shelf.list[0]?.moment, "voices");
  const [toast] = get(toasts.toasts);
  assert.equal(toast?.title, "Moment fort capturé — Éditer ?");
  toast?.action?.run();
  assert.equal(get(state.clipEditor), control.shelf.list[0]?.id);
  await pass(15_000);
  assert.equal(control.shelf.list.length, 1, "the pause between two moments holds");
  assert.equal(sent.length, 0);
});

test("what the encoder still delivers after the buffer closed is thrown away", async () => {
  const { PictureRecorder } = await import("../src/lib/clips/picture.ts");
  const source = stream(PICTURE);
  const recorder = new PictureRecorder(source, source.getVideoTracks()[0] as MediaStreamTrack, 30, "720p30", false, () => true);
  await pass(500);
  assert.ok(recorder.ring.size > 0);
  holdEncoders(true);
  await pass(2_200);
  recorder.close();
  assert.equal(recorder.ring.size, 0);
  holdEncoders(false);
  await pass(1_500);
  assert.equal(recorder.ring.size, 0);
});
