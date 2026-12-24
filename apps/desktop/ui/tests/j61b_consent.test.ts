import assert from "node:assert/strict";
import { beforeEach, test } from "node:test";
import { get } from "svelte/store";
import { answers, encoders, holdEncoders, marksOf, openRig, pass, presence, rig, room, sent, settle, stream } from "./support/clipRig.ts";
import type { AppState, Room } from "./support/clipRig.ts";

const { control, store, prefs, state, toasts } = await openRig();
const { app } = store;
const { SHARE_REFUSALS, describeShare } = await import("../src/lib/clips/consent.ts");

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
const EVERYONE = [ALICE, BOB, DAN];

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

type Shared = { kind?: string; isolated?: unknown; mode?: string | null; sound?: boolean; native?: boolean; surface?: string; other?: boolean };

function native(screen: ReturnType<typeof stream>, shared: Shared): never {
  const { kind, isolated, mode, other } = { kind: "window", isolated: true, mode: null, other: false, ...shared };
  return { stream: other ? stream(1) : screen, source: { kind, id: "1" }, ticket: { isolated, audio: mode === null ? null : { mode, sample_rate: 48_000, channels: 2 } }, stop: async () => undefined } as never;
}

function share(shared: Shared = {}): ReturnType<typeof stream> {
  const screen = stream(PICTURE, { sound: shared.sound ?? (shared.mode ?? null) !== null, ...(shared.surface === undefined ? {} : { surface: shared.surface }) });
  store.setNativeShare(shared.native === false ? null : native(screen, shared));
  seat(ALICE, { streaming: true });
  change({ screenSharing: true, localVideo: { screen, camera: null } });
  return screen;
}

function consents(): boolean[] {
  return sent.flatMap((entry) => {
    const asked = (entry.body as { allow_stream_clips?: boolean } | null)?.allow_stream_clips;
    return asked === undefined ? [] : [asked];
  });
}

function signIn(id: string): void {
  change({ user: { id, username: `compte${id}` } as never });
}

beforeEach(async () => {
  holdEncoders(false);
  linked = room();
  rig.agreements = (known) => known;
  store.setNativeShare(null);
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
  assert.equal(control.permitFor(id, [ALICE, BOB, DAN]), null);
  seat(DAN, { allowReplay: false });
  assert.match(control.permitFor(id, [ALICE, BOB, DAN]) ?? "", /accord vient d'être retiré/);
  assert.equal(control.permitFor(id, [ALICE, BOB]), null);
  assert.ok(!samplesOf(id).has(DAN));
  assert.ok(danVoice !== undefined && danVoice.every((value) => value === 0), "the erased voice is overwritten in memory");
  seat(DAN, { allowReplay: true });
  assert.ok(!samplesOf(id).has(DAN), "an agreement given again does not bring the voice back");
  seat(BOB, { allowClips: false });
  assert.equal(kept(id), false);
  assert.deepEqual([...marksOf(chunks)], [0]);
  assert.match(control.permitFor(id, [ALICE]) ?? "", /n'existe plus/);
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

test("a suspended place, a lost gateway or a lost call erases what belongs to others and never resumes with old seconds", async () => {
  const cuts: [string, () => void, () => void][] = [
    ["suspended", () => change({ voice: { ...get(app).voice, suspended: true } }), () => change({ voice: { ...get(app).voice, suspended: false } })],
    ["suspended without a connection", () => change({ voice: { ...get(app).voice, connected: false, suspended: true } }), () => change({ voice: { ...get(app).voice, connected: true, suspended: false } })],
    ["gateway lost", () => change({ gatewayStatus: "reconnecting" as never }), () => change({ gatewayStatus: "online" })],
    ["own seat unknown", () => seat(ALICE, null), () => seat(ALICE, { allowReplay: true })],
  ];
  for (const [why, cut, back] of cuts) {
    watching();
    watchedVideo().mark = PICTURE;
    await pass(3_000);
    const id = saved();
    const chunks = control.shelf.find(id)?.video ?? [];
    toasts.toasts.set([]);
    cut();
    assert.equal(kept(id), false, why);
    assert.deepEqual([...marksOf(chunks)], [0], why);
    assert.match(control.permitFor(id, []) ?? "", /interrompue/, why);
    assert.match(get(toasts.toasts)[0]?.body ?? "", /interrompue : le partage et les voix des autres ont été effacés/, why);
    refused();
    watchedVideo().mark = 77;
    await pass(2_000);
    refused();
    back();
    await pass(2_000);
    assert.equal(kept(id), false, why);
    assert.deepEqual([...marksOf(control.shelf.find(saved())?.video ?? [])], [77], why);
    assert.ok((control.shelf.list[0]?.duration ?? 0) < 2_200, why);
  }
});

test("a cut takes the voices of others out of the clips of one's own share, which stay with one's own voice and sound", async () => {
  share({ mode: "application" });
  await pass(3_000);
  const id = saved();
  assert.deepEqual([...samplesOf(id).keys()].sort(), EVERYONE);
  const voices = control.shelf.find(id)?.voices.filter((voice) => voice.userId !== ALICE).map((voice) => voice.pcm) ?? [];
  change({ gatewayStatus: "reconnecting" as never });
  change({ gatewayStatus: "online" });
  assert.deepEqual([...samplesOf(id).keys()], [ALICE]);
  assert.ok(voices.length === 2 && voices.every((pcm) => pcm.every((value) => value === 0)));
  assert.equal(sounding(id), true);
  assert.equal(control.permitFor(id, [ALICE]), null);
  assert.match(control.permitFor(id, [ALICE, BOB]) ?? "", /accord vient d'être retiré/);
});

test("agreements read again after a cut give back nothing of what was kept before it", async () => {
  watching();
  await pass(3_000);
  const id = saved();
  change({ gatewayStatus: "reconnecting" as never });
  change({ gatewayStatus: "online", voiceStates: { ...get(app).voiceStates } });
  assert.equal(get(app).voiceStates[BOB]?.allowClips, true);
  assert.equal(kept(id), false);
  assert.match(refused(), /tampon de clips/);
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

test("the sound of an agreed stream comes with its picture and leaves with it", async () => {
  watching();
  linked.screens.set(BOB, { video: linked.screens.get(BOB)?.video ?? null, sound: { stream: stream(SOUND, { sound: true }), settled: true } });
  await pass(3_000);
  const id = saved();
  const pcm = control.shelf.find(id)?.sound?.left;
  assert.equal(sounding(id), true);
  assert.equal(get(state.clipStatus)?.sound, true);
  seat(BOB, { allowClips: false });
  assert.equal(kept(id), false);
  assert.ok(pcm !== undefined && pcm.every((value) => value === 0));
  await pass(1_000);
  refused();
});

test("the sound of a stream handed over in the same slot is not read before it settles", async () => {
  const sound = stream(SOUND, { sound: true });
  const hear = (settled: boolean): void => {
    linked.screens.set(BOB, { video: linked.screens.get(BOB)?.video ?? null, sound: { stream: sound, settled } });
  };
  watching();
  hear(false);
  await pass(3_000);
  assert.equal(sounding(saved()), false);
  hear(true);
  await pass(3_000);
  assert.equal(sounding(saved()), true);
});

test("one's own share is clipped when it is proven apart, its sound too, and stays after leaving with one's own voice only", async () => {
  share({ mode: "application" });
  await pass(4_000);
  const id = saved();
  assert.deepEqual([...samplesOf(id).keys()].sort(), EVERYONE);
  assert.equal(sounding(id), true);
  assert.equal(get(state.clipStatus)?.refusal, null);
  change({ voice: { ...get(app).voice, connected: false, channelId: null }, screenSharing: false, localVideo: { screen: null, camera: null } });
  assert.deepEqual([...samplesOf(id).keys()], [ALICE]);
  assert.equal(control.permitFor(id, [ALICE]), null);
});

test("a share that is not proven apart gives no buffer, no clip and no agreement, and says why", async () => {
  const refusals: [string, Shared, keyof typeof SHARE_REFUSALS][] = [
    ["a whole screen", { kind: "screen", isolated: false }, "screen"],
    ["a whole screen with the sound of the computer", { kind: "screen", isolated: true, mode: "system_without_rcord" }, "screen"],
    ["a window of rcord, of its engine or of a browser", { isolated: false }, "program"],
    ["a window with the sound of its own program, but not apart", { isolated: false, mode: "application" }, "program"],
    ["a window without a verdict", { isolated: undefined }, "program"],
    ["a ticket that belongs to another capture", { other: true }, "program"],
    ["a sound mixed with the call", { mode: "system_without_rcord" }, "sound"],
    ["the sound of the whole computer", { mode: "system" }, "sound"],
    ["a sound nobody describes", { sound: true }, "sound"],
    ["a tab in a browser", { native: false, surface: "browser" }, "browser"],
    ["a window in a browser", { native: false, surface: "window" }, "browser"],
    ["a screen in a browser", { native: false, surface: "monitor" }, "browser"],
  ];
  clips({ allowMine: true });
  for (const [why, shared, reason] of refusals) {
    const before = encoders.length;
    sent.length = 0;
    share(shared);
    await pass(3_000);
    assert.equal(encoders.length, before, why);
    assert.deepEqual(consents(), [], why);
    assert.equal(get(state.clipStatus)?.phase, "idle", why);
    assert.equal(get(state.clipStatus)?.refusal, reason, why);
    assert.equal(refused(), SHARE_REFUSALS[reason], why);
  }
});

test("no other kind of source, verdict or sound becomes recordable without being named here", () => {
  const accepted: string[] = [];
  for (const kind of ["window", "screen", "region", "camera", "tab", "", undefined]) {
    for (const isolated of [true, false, undefined, null, 1, "true"]) {
      for (const mode of [null, "application", "system_without_rcord", "system", "mixed", "", undefined]) {
        for (const sound of [true, false]) {
          for (const surface of ["browser", "window", "monitor", "region", undefined]) {
            const screen = stream(PICTURE, { sound, ...(surface === undefined ? {} : { surface }) });
            const facts = { stream: screen, source: { kind }, ticket: { isolated, audio: mode === null ? null : { mode } } } as never;
            assert.equal(describeShare(screen, null)?.refusal, "browser");
            if (describeShare(screen, facts)?.refusal === null) {
              accepted.push(JSON.stringify([kind, isolated, mode, mode === null && sound]));
            }
          }
        }
      }
    }
  }
  assert.deepEqual([...new Set(accepted)].sort(), ['["window",true,"application",false]', '["window",true,null,false]']);
});

test("a stream watched while sharing something that cannot be clipped is still clipped, on its own", async () => {
  watching();
  const mine = share({ kind: "screen", isolated: false });
  mine.mark = 150;
  await pass(3_000);
  const status = get(state.clipStatus);
  assert.deepEqual([status?.phase, status?.own, status?.owner, status?.refusal], ["recording", false, BOB, "screen"]);
  assert.deepEqual([...marksOf(control.shelf.find(saved())?.video ?? [])], [PICTURE]);
});

test("the agreement given to viewers waits for a confirmed share and leaves with it", async () => {
  clips({ allowMine: true });
  await pass(2_000);
  assert.deepEqual(consents(), [], "nothing is shared yet");
  const screen = stream(PICTURE);
  store.setNativeShare(native(screen, {}));
  change({ screenSharing: true, localVideo: { screen, camera: null } });
  await pass(2_000);
  assert.deepEqual(consents(), [], "the server has not confirmed the share");
  seat(ALICE, { streaming: true });
  await pass(300);
  assert.deepEqual(consents(), [true]);
  seat(ALICE, { allowClips: true });
  await pass(3_000);
  assert.deepEqual(consents(), [true]);
  store.setNativeShare(null);
  change({ screenSharing: false, localVideo: { screen: null, camera: null } });
  await pass(300);
  assert.deepEqual(consents(), [true, false]);
});

test("a withdrawal is asked again at once, even after refused agreements", async () => {
  answers.push({ status: 500 }, { status: 500 }, { status: 500 }, { status: 500 }, { status: 500 }, { status: 500 });
  clips({ allowMine: true });
  share();
  await pass(20_000);
  assert.ok(consents().every((asked) => asked) && answers.length <= 1, String(answers.length));
  answers.length = 0;
  answers.push({ status: 429 }, { status: 429 });
  sent.length = 0;
  seat(ALICE, { allowClips: true });
  clips({ allowMine: false });
  await pass(4_000);
  assert.ok(consents().length >= 3 && consents().every((asked) => !asked), JSON.stringify(consents()));
});

function questions(): number {
  return sent.filter((entry) => entry.path.endsWith("/voice/agreements")).length;
}

test("a clip that holds somebody else is exported only if the server answers, one's own needs no answer", async () => {
  watching();
  await pass(3_000);
  const theirs = saved();
  rig.agreements = () => null;
  const silence = control.askedPermitFor(theirs, []);
  await pass(3_000);
  assert.match((await silence) ?? "", /serveur ne répond pas/);
  answers.push({ status: 429 });
  assert.match((await control.askedPermitFor(theirs, [])) ?? "", /serveur ne répond pas/);
  rig.agreements = (known) => known;
  assert.equal(await control.askedPermitFor(theirs, [ALICE, BOB]), null);
  assert.equal(questions(), 3);
  share({ mode: "application" });
  await pass(3_000);
  const mine = saved();
  assert.deepEqual([...samplesOf(mine).keys()].sort(), EVERYONE);
  sent.length = 0;
  rig.agreements = () => null;
  assert.equal(await control.askedPermitFor(mine, [ALICE]), null);
  assert.equal(questions(), 0);
  const waiting = control.askedPermitFor(mine, [ALICE, DAN]);
  await pass(3_000);
  assert.match((await waiting) ?? "", /serveur ne répond pas/);
});

test("the agreements held by the server win over the ones this device still believes", async () => {
  watching();
  await pass(3_000);
  const id = saved();
  rig.agreements = ({ voices }) => ({ voices, shares: [] });
  assert.match((await control.askedPermitFor(id, [])) ?? "", /n'est plus d'accord/, "the owner of the picture withdrew");
  rig.agreements = ({ voices, shares }) => ({ voices: voices.filter((userId) => userId !== DAN), shares });
  assert.match((await control.askedPermitFor(id, [BOB, DAN])) ?? "", /n'est plus d'accord/, "a voice withdrew");
  assert.equal(await control.askedPermitFor(id, [BOB]), null, "without that voice the clip can leave");
  rig.agreements = (known) => ({ ...known, channelId: "71" });
  assert.match((await control.askedPermitFor(id, [BOB])) ?? "", /n'est plus d'accord/, "the agreements of another channel");
  rig.agreements = (known) => ({ ...known, nonce: "former-question" });
  const former = control.askedPermitFor(id, [BOB]);
  await pass(3_000);
  assert.match((await former) ?? "", /serveur ne répond pas/, "the answer to another question");
  rig.agreements = (known) => {
    seat(BOB, { allowClips: false });
    seat(BOB, { allowClips: true });
    return known;
  };
  assert.match((await control.askedPermitFor(id, [])) ?? "", /n'existe plus/, "a withdrawal received before the answer counts even if given back");
});

test("the agreement on one's own share is off by default, follows the setting and spares a server that refuses", async () => {
  await pass(3_000);
  assert.equal(sent.length, 0);
  answers.push({ status: 500 }, { status: 500 }, { status: 500 });
  share();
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
