import assert from "node:assert/strict";
import { beforeEach, test } from "node:test";
import { get } from "svelte/store";
import { answers, openRig, pass, presence, rig, room, sent, settle, stream } from "./support/clipRig.ts";
import type { AppState, Room } from "./support/clipRig.ts";

const { store, prefs, late, addons, session } = await openRig();
const { app } = store;

const ALICE = "1";
const BOB = "2";
const CAROL = "3";
const PICTURE = 200;

let linked: Room = room();

function change(patch: Partial<AppState>): void {
  app.update((current) => ({ ...current, ...patch }));
}

function seat(userId: string, patch: Parameters<typeof presence>[0]): void {
  const { voiceStates } = get(app);
  change({ voiceStates: { ...voiceStates, [userId]: presence({ ...voiceStates[userId], ...patch }) } });
}

function consents(): boolean[] {
  return sent.flatMap((entry) => {
    const asked = (entry.body as { allow_stream_clips?: boolean } | null)?.allow_stream_clips;
    return asked === undefined ? [] : [asked];
  });
}

function native(screen: ReturnType<typeof stream>, kind: string, isolated: boolean): object {
  return { stream: screen, source: { kind, id: "1" }, ticket: { isolated, audio: null } };
}

function clips(patch: Partial<ReturnType<typeof prefs.loadActivity>["clips"]>): void {
  const current = prefs.loadActivity();
  prefs.storeActivity({ ...current, clips: { ...current.clips, ...patch } });
}

beforeEach(async () => {
  linked = room();
  store.setNativeShare(null);
  store.setScreenCapture(null);
  clips({ enabled: false, allowMine: false });
  change({
    user: { id: ALICE, username: "alice" } as never,
    gatewayStatus: "online",
    screenSharing: false,
    localVideo: { screen: null, camera: null },
    voice: { ...get(app).voice, connected: true, suspended: false, guildId: null, channelId: "70" },
    voiceStates: { [ALICE]: presence(), [BOB]: presence(), [CAROL]: presence() },
  });
  addons.attachVoice(linked as never);
  await pass(40_000);
  sent.length = 0;
  answers.length = 0;
});

type Choice = Parameters<typeof late.startNativeScreenShare>[0];

const CHOICE = { profile: "720p30", fps: 30, width: 1_280, height: 720, audio: false } as unknown as Choice;

type Begun = { steps: string[]; screen: ReturnType<typeof stream>; done: Promise<boolean> };

async function begin(kind: "window" | "screen" | "webview", isolated: boolean): Promise<Begun> {
  const steps: string[] = [];
  const screen = stream(PICTURE);
  rig.capture = async () => {
    steps.push("captured");
    return { ...native(screen, kind, isolated), audioIssue: null, stop: async () => void steps.push("stopped") };
  };
  rig.broadcast = async (_, capture) => {
    try {
      const ready = await capture({
        captureScreen: async () => {
          steps.push("captured");
          return screen;
        },
        stopStream: () => steps.push("stopped"),
      });
      steps.push("published");
      return ready;
    } catch (failure) {
      steps.push((failure as Error).message);
      return null;
    }
  };
  const done = kind === "webview" ? late.startScreenShare("720p30" as never) : late.startNativeScreenShare(CHOICE, { kind, id: "1" } as never);
  for (let turn = 0; turn < 20; turn += 1) {
    await new Promise((resolve) => setImmediate(resolve));
    await settle();
  }
  return { steps, screen, done };
}

async function shareApart(): Promise<void> {
  clips({ allowMine: true });
  const first = await begin("window", true);
  assert.equal(await first.done, true);
  assert.deepEqual(first.steps, ["captured", "published"]);
  seat(ALICE, { streaming: true });
  await pass(300);
  assert.deepEqual(consents(), [true]);
  seat(ALICE, { allowClips: true });
}

test("going from a window apart to a source that is not publishes nothing before the agreement is seen withdrawn", async () => {
  for (const [kind, isolated] of [["screen", false], ["window", false], ["webview", false]] as const) {
    sent.length = 0;
    await shareApart();
    const during = await begin(kind, isolated);
    assert.deepEqual([during.steps, await during.done], [[], true], "a running share never changes its source");
    answers.push({ status: 500 });
    await session.endScreenShare(true);
    assert.equal(get(app).voiceStates[ALICE]?.allowClips, true, "the end of the share did not reach the server");
    const next = await begin(kind, isolated);
    await pass(1_000);
    assert.deepEqual(next.steps, ["captured"], `${kind}: the server accepted, the withdrawal is not seen yet`);
    assert.equal(consents().at(-1), false);
    seat(ALICE, { allowClips: false });
    await pass(200);
    assert.deepEqual(next.steps, ["captured", "published"], kind);
    assert.equal(await next.done, true);
    await pass(3_000);
    assert.equal(consents().at(-1), false);
    await session.endScreenShare(true);
    seat(ALICE, { streaming: false });
    await pass(1_000);
  }
});

test("a whole screen does not start while the agreement of the former share cannot be withdrawn", async () => {
  await shareApart();
  await session.endScreenShare(true);
  answers.length = 0;
  answers.push(...Array.from({ length: 40 }, () => ({ status: 503 })));
  const next = await begin("screen", false);
  await pass(8_000);
  assert.deepEqual(next.steps.slice(0, 1), ["captured"]);
  assert.match(next.steps[1] ?? "", /n'a pas confirmé la fin de votre accord/);
  assert.equal(next.steps[2], "stopped");
  assert.equal(await next.done, false);
  assert.equal(get(app).screenSharing, false);
});

test("a fallback capture is stopped when the agreement of the former share cannot be withdrawn", async () => {
  await shareApart();
  await session.endScreenShare(true);
  answers.length = 0;
  answers.push(...Array.from({ length: 40 }, () => ({ status: 503 })));
  const next = await begin("webview", false);
  await pass(8_000);
  assert.deepEqual(next.steps.slice(0, 2), ["captured", "stopped"]);
  assert.match(next.steps[2] ?? "", /n'a pas confirmé la fin de votre accord/);
  assert.equal(await next.done, false);
});

test("only a plain yes from the desktop application makes a source apart", async () => {
  const { readTicket } = await import("../src/lib/desktopCapture.ts");
  const ticket = (isolated?: unknown): boolean => readTicket({ port: 1, token: "x", ...(isolated === undefined ? {} : { isolated }) }).isolated;
  assert.deepEqual([true, false, undefined, null, 1, "true", {}].map(ticket), [true, false, false, false, false, false, false]);
});

test("another window apart starts without waiting", async () => {
  await shareApart();
  await session.endScreenShare(true);
  const next = await begin("window", true);
  assert.deepEqual(next.steps, ["captured", "published"]);
  assert.equal(await next.done, true);
  await session.endScreenShare(true);
});

test("two shares never start together, whichever comes first", async () => {
  await shareApart();
  answers.push({ status: 500 });
  await session.endScreenShare(true);
  const waiting = await begin("screen", false);
  const meanwhile = await begin("window", true);
  assert.deepEqual(meanwhile.steps, [], "nothing is captured while the first one waits for its withdrawal");
  assert.equal(await meanwhile.done, false);
  assert.match(get(app).error ?? "", /partage est déjà en train de démarrer/);
  seat(ALICE, { allowClips: false });
  await pass(200);
  assert.deepEqual(waiting.steps, ["captured", "published"]);
  assert.equal(await waiting.done, true);
  await session.endScreenShare(true);
  seat(ALICE, { streaming: false });
  await pass(1_000);

  let publish = (): void => undefined;
  rig.broadcast = async (_, capture) => {
    const ready = await capture({});
    await new Promise<void>((resolve) => (publish = resolve));
    return ready;
  };
  const apart = stream(PICTURE);
  rig.capture = async () => ({ ...native(apart, "window", true), audioIssue: null, stop: async () => undefined });
  const slow = late.startNativeScreenShare(CHOICE, { kind: "window", id: "1" } as never);
  await settle();
  const whole = await begin("screen", false);
  assert.deepEqual(whole.steps, [], "a whole screen does not slip in while a window apart is being published");
  assert.equal(await whole.done, false);
  publish();
  assert.equal(await slow, true);
  assert.equal(get(app).localVideo.screen, apart);
  await session.endScreenShare(true);
  const after = await begin("screen", false);
  await pass(1_000);
  assert.equal(after.steps[0], "captured", "a finished start leaves the place");
  seat(ALICE, { allowClips: false });
  await pass(200);
  assert.equal(await after.done, true);
  await session.endScreenShare(true);
});

type Offered = { surface?: string; restricted?: boolean; sound?: boolean; knows?: boolean };

type Captured = { asked: Record<string, unknown>; sounds: number; stopped: boolean; readonly notice: string | null | undefined; become: (surface: string) => void };

async function captured({ surface, restricted, sound = true, knows = true }: Offered): Promise<Captured> {
  const { captureScreen } = await import("../src/lib/webrtc.ts");
  const picture = new EventTarget();
  const video = Object.assign(picture, { getSettings: () => ({ displaySurface: surface }), contentHint: "" });
  const track = {
    stopped: false,
    contentHint: "",
    getSettings: () => (restricted === undefined ? {} : { restrictOwnAudio: restricted }),
    applyConstraints: async () => undefined,
    stop: () => void (track.stopped = true),
  };
  const sounds = sound ? [track] : [];
  let asked: Record<string, unknown> = {};
  const media = { getVideoTracks: () => [video], getAudioTracks: () => sounds, removeTrack: () => void sounds.pop() };
  Object.defineProperty(globalThis, "navigator", {
    configurable: true,
    value: {
      mediaDevices: {
        getSupportedConstraints: () => (knows ? { restrictOwnAudio: true } : {}),
        getDisplayMedia: async (options: Record<string, unknown>) => {
          asked = options;
          return media;
        },
      },
    },
  });
  let notice: string | null | undefined;
  await captureScreen("720p30" as never, true, 30, { onSilence: (text) => void (notice = text) });
  return {
    asked,
    sounds: sounds.length,
    get stopped() {
      return track.stopped;
    },
    get notice() {
      return notice;
    },
    become: (next) => {
      surface = next;
      picture.dispatchEvent(new Event("configurationchange"));
    },
  };
}

test("a browser share keeps its sound only when the browser says that the call is left out of it", async () => {
  for (const surface of ["monitor", "window", undefined]) {
    const clean = await captured({ surface, restricted: true });
    assert.deepEqual([clean.sounds, clean.stopped, clean.notice], [1, false, null], String(surface));
    assert.deepEqual([clean.asked.audio, clean.asked.systemAudio, clean.asked.windowAudio], [{ restrictOwnAudio: true }, "include", "window"]);
    for (const restricted of [false, undefined]) {
      const mixed = await captured({ surface, restricted });
      assert.deepEqual([mixed.sounds, mixed.stopped], [0, true], `${surface} ${restricted}`);
      assert.match(mixed.notice ?? "", /séparer le son de l'appel/);
    }
  }
});

test("a browser that cannot leave the call out offers the sound of another tab only", async () => {
  const tab = await captured({ surface: "browser", knows: false });
  assert.deepEqual([tab.asked.systemAudio, tab.asked.windowAudio, tab.asked.selfBrowserSurface], ["exclude", "exclude", "exclude"]);
  assert.deepEqual([tab.sounds, tab.notice], [1, null]);
  const screen = await captured({ surface: "monitor", knows: false, sound: false });
  assert.match(screen.notice ?? "", /séparer le son de l'appel/, "the reason is not a box left unchecked");
  const unchecked = await captured({ surface: "monitor", sound: false });
  assert.match(unchecked.notice ?? "", /Aucune piste audio reçue/);
});

test("a tab that becomes a whole screen during the share loses a sound that may carry the call", async () => {
  const mixed = await captured({ surface: "browser", restricted: false });
  assert.deepEqual([mixed.stopped, mixed.notice], [false, null]);
  mixed.become("monitor");
  assert.equal(mixed.stopped, true);
  assert.match(mixed.notice ?? "", /séparer le son de l'appel/);
  const clean = await captured({ surface: "browser", restricted: true });
  clean.become("monitor");
  assert.deepEqual([clean.stopped, clean.notice], [false, null]);
});
