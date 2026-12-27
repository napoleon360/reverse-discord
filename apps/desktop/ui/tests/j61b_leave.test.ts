import assert from "node:assert/strict";
import { mock, test } from "node:test";
import { get } from "svelte/store";
import { captures, connections, decide, dispatch, enter, hold, openVoiceRig, published, reconnect, requests, server, silence, sounds, turns } from "./support/voiceRig.ts";
import type { Step } from "./support/voiceRig.ts";

const { store, late, shared, session } = await openVoiceRig();
const { app } = store;
const { toasts } = await import("../src/lib/panels.ts");

const HERE = "70";
const NEXT = "80";
const ELSEWHERE = "90";

const CHOICE = { profile: "720p30", fps: 30, width: 1_280, height: 720, audio: true } as unknown as Parameters<typeof late.startNativeScreenShare>[0];

const SHARE_STEPS: Step[] = ["capture", "agreement", "request", "publication", "sound"];

const WAYS: [string, Step[], () => Promise<boolean>][] = [
  ["browser", SHARE_STEPS, () => late.startScreenShare("720p30" as never, { audio: true })],
  ["native", SHARE_STEPS, () => late.startNativeScreenShare(CHOICE, { kind: "window", id: "1" } as never)],
  ["camera", ["capture", "request", "publication"], () => session.startCamera()],
];

const rights = (status: string): void => dispatch("VOICE_RIGHTS_UPDATE", { channel_id: HERE, status, lost: ["connect"] });

const seated = (channelId: string | null): void => dispatch("VOICE_STATE_UPDATE", { user_id: "1", guild_id: "7", channel_id: channelId });

const EXITS: [string, () => unknown, () => unknown][] = [
  ["hangs up", () => shared.disconnectVoice(), () => undefined],
  ["is removed", () => seated(null), () => undefined],
  ["loses the right to be there", () => rights("ended"), () => undefined],
  ["signs out", () => store.dropSession(null), () => undefined],
  ["is moved", () => seated(ELSEWHERE), () => undefined],
  ["goes elsewhere", () => enter(store, ELSEWHERE), () => undefined],
  ["is cut off, then comes back", () => rights("suspended"), () => rights("ready")],
  ["comes back before the answer", () => (rights("suspended"), rights("ready")), () => undefined],
  ["is cut off for good", () => rights("suspended"), () => rights("ended")],
];

function asksToShow(from: number): boolean {
  return requests.slice(from).some(({ body, status }) => status === 200 && (body?.self_stream === true || body?.self_video === true));
}

function shows(): boolean {
  const { screenSharing, cameraOn, localVideo } = get(app);
  return screenSharing || cameraOn || localVideo.screen !== null || localVideo.camera !== null || store.screenCapture !== null || store.nativeShare !== null;
}

async function clear(): Promise<void> {
  await session.endScreenShare(false);
  await session.endCamera(false);
  shared.disconnectVoice();
  await turns();
  captures.length = 0;
  published.length = 0;
  requests.length = 0;
}

test("a share or a camera that starts while its owner leaves shows nothing, neither then nor in the next voice channel", async () => {
  const wrong: string[] = [];
  for (const [way, steps, start] of WAYS) {
    for (const step of steps) {
      for (const [exit, leave, after] of EXITS) {
        await clear();
        await enter(store, HERE);
        const point = hold(step);
        const done = start();
        await point.reached;
        const shown = published.length;
        const asked = requests.length;
        await leave();
        await turns();
        const running = step !== "capture" && step !== "agreement" && captures.some((capture) => capture.live());
        point.release();
        const started = await done;
        await turns();
        await after();
        await turns();
        const left = captures.some((capture) => capture.live());
        if (get(app).voice.channelId !== NEXT) {
          await enter(store, NEXT);
        }
        const found = [
          started && "said to be started",
          running && "still captured once left",
          left && "still captured",
          shows() && "still on",
          published.slice(shown).some((entry) => entry.live) && "published",
          asksToShow(asked) && "announced",
        ].filter((entry) => entry !== false);
        if (found.length > 0) {
          wrong.push(`${way}, ${step}, ${exit}: ${found.join(", ")}`);
        }
      }
    }
  }
  assert.deepEqual(wrong, []);
});

test("a start that the server never answers gives its place back, publishes nothing and says it", async () => {
  for (const [way, , start] of WAYS) {
    await clear();
    await enter(store, HERE);
    const silent = hold("request");
    const done = start();
    await silent.reached;
    mock.timers.tick(19_000);
    await turns();
    assert.equal(captures.some((capture) => capture.live()), true, `${way}: still waiting`);
    mock.timers.tick(1_000);
    assert.equal(await done, false, way);
    await turns();
    assert.match(get(app).error ?? "", /pas répondu à temps/, way);
    assert.deepEqual([shows(), published.length, captures.some((capture) => capture.live())], [false, 0, false], way);
    const last = requests.findLast(({ path }) => path.endsWith("/voice/state"));
    assert.ok(last?.body?.self_stream === false || last?.body?.self_video === false, `${way}: the server is told that nothing is shown`);
    silent.release();
    await turns();
    assert.deepEqual([shows(), published.length], [false, 0], `${way}: a late answer starts nothing`);
    assert.equal(await start(), true, `${way}: the place is free again`);
  }
});

test("a share that loses its sound on the way tells it to the person sharing, and only for the share on the screen", async () => {
  await clear();
  await enter(store, HERE);
  assert.equal(await late.startScreenShare("720p30" as never, { audio: true }), true);
  assert.deepEqual([get(app).screenAudio, get(app).shareAudioNotice], [true, null]);
  const former = silence.tell;
  former("Partage sans son");
  assert.deepEqual([get(app).screenAudio, get(app).shareAudioNotice], [false, "Partage sans son"]);
  await session.endScreenShare(true);
  assert.equal(await late.startScreenShare("720p30" as never, { audio: true }), true);
  former("Ancien partage");
  assert.deepEqual([get(app).screenAudio, get(app).shareAudioNotice], [true, null]);
});

test("a share and a camera that start in peace are published once, then again after a cut and after a move", async () => {
  for (const [way, , start] of WAYS) {
    await clear();
    await enter(store, HERE);
    assert.equal(await start(), true, way);
    const sources = way === "camera" ? ["camera"] : ["screen", "sound"];
    assert.deepEqual(published, sources.map((source) => ({ place: HERE, source, live: true })), way);
    assert.equal(shows(), true, way);
    published.length = 0;
    rights("suspended");
    rights("ready");
    await turns();
    assert.deepEqual(published, sources.map((source) => ({ place: HERE, source, live: true })), `${way}, back`);
    published.length = 0;
    seated(ELSEWHERE);
    await turns();
    assert.deepEqual(published, sources.map((source) => ({ place: ELSEWHERE, source, live: true })), `${way}, moved`);
    assert.equal(captures.filter((capture) => capture.live()).length, 1, way);
  }
  await clear();
});

test("a start given up leaves the place to the next one, and says why when its owner is still in a voice channel", async () => {
  for (const [way, , start] of WAYS) {
    await clear();
    await enter(store, HERE);
    const point = hold("request");
    const done = start();
    await point.reached;
    seated(ELSEWHERE);
    await turns();
    point.release();
    assert.equal(await done, false, way);
    await turns();
    assert.match(get(app).error ?? "", /place dans le vocal a changé/, way);
    const told = requests.at(-1)?.body;
    assert.deepEqual(told, way === "camera" ? { self_video: false } : { self_stream: false }, way);
    assert.equal(await start(), true, way);
    assert.equal(get(app).error, null, way);
    assert.ok(published.some((entry) => entry.place === ELSEWHERE && entry.live), way);
  }
  await clear();
});

test("a capture stopped before the end of its start is never shown as running", async () => {
  for (const [way, steps, start] of WAYS) {
    for (const step of steps.filter((entry) => entry !== "capture" && entry !== "agreement")) {
      await clear();
      await enter(store, HERE);
      const point = hold(step);
      const done = start();
      await point.reached;
      captures.at(-1)?.end();
      await turns();
      point.release();
      assert.equal(await done, false, `${way}, ${step}`);
      await turns();
      assert.equal(shows(), false, `${way}, ${step}`);
      const states = requests.filter(({ path }) => path.endsWith("/voice/state")).map(({ body }) => body?.self_stream ?? body?.self_video);
      assert.equal(states.at(-1), false, `${way}, ${step}`);
      const last = new Map(published.map((entry) => [entry.source, entry.live]));
      assert.equal([...last.values()].includes(true), false, `${way}, ${step}`);
    }
  }
  await clear();
});

test("a camera asked twice opens once", async () => {
  await clear();
  await enter(store, HERE);
  const point = hold("capture");
  const first = session.startCamera();
  await point.reached;
  const second = session.startCamera();
  point.release();
  assert.deepEqual(await Promise.all([first, second]), [true, true]);
  assert.equal(captures.length, 1);
  await session.endCamera(true);
  assert.equal(captures[0]?.live(), false);
  await clear();
});

const joins = (): unknown[] => requests.filter(({ path }) => path.endsWith("/voice/join")).map(({ body }) => body?.channel_id);

async function leaveWhileEntering(step: Step, leave: () => unknown): Promise<void> {
  await clear();
  connections.length = 0;
  const point = hold(step);
  const entering = enter(store, HERE);
  await point.reached;
  await leave();
  await turns();
  point.release();
  await entering;
  await turns();
}

test("a microphone that opens after its owner left is closed, and nobody comes back alone", async () => {
  const removals: [string, () => unknown][] = [
    ["hangs up", () => shared.disconnectVoice()],
    ["loses the right to be there", () => rights("ended")],
    ["signs out", () => store.dropSession(null)],
    ["is removed", () => seated(null)],
    ["joins from another device", () => (seated(null), seated(HERE))],
  ];
  for (const relays of [false, true]) {
    server.relays = relays;
    for (const step of ["answer", "joining"] as const) {
      for (const [exit, leave] of removals) {
        await leaveWhileEntering(step, leave);
        const { connected, channelId } = get(app).voice;
        assert.deepEqual([connected, channelId, store.voiceTarget], [false, null, null], `${exit}, ${step}`);
        assert.deepEqual(connections.map((connection) => connection.closed), step === "answer" ? [] : [true], `${exit}, ${step}`);
        assert.deepEqual(joins(), [HERE], `${exit}, ${step}`);
      }
    }
  }
  server.relays = false;
});

test("a departure told before the new seat does not cancel the entry", async () => {
  await leaveWhileEntering("seat", () => seated(null));
  assert.deepEqual([get(app).voice.connected, get(app).voice.channelId, joins()], [true, HERE, [HERE]]);
  await clear();
});

test("somebody moved while the microphone opens follows the move", async () => {
  for (const relays of [false, true]) {
    server.relays = relays;
    for (const step of ["answer", "joining"] as const) {
      await leaveWhileEntering(step, () => seated(ELSEWHERE));
      assert.deepEqual([get(app).voice.connected, get(app).voice.channelId], [true, ELSEWHERE], step);
      assert.deepEqual(joins(), [HERE, ELSEWHERE], step);
      assert.deepEqual(connections.filter((connection) => !connection.closed).map((connection) => connection.place), [ELSEWHERE], step);
    }
  }
  server.relays = false;
  await clear();
});

const entries = (): [unknown, boolean, number][] =>
  requests.filter(({ path }) => path.endsWith("/voice/join")).map(({ body, status }) => [body?.channel_id, body?.returning === true, status]);

const LOST: [string, () => unknown][] = [
  ["the link fails before the removal is told", () => (decide(null), connections.at(-1)?.fail(new Error("the relay forgot this link")))],
  ["the gateway is cut during the removal", () => reconnect(() => seated(null))],
  ["the gateway is cut and the removal is never told", () => (decide(null), reconnect())],
];

test("a place ended by the server is never taken back by the application, whichever news arrives first", async () => {
  for (const [name, lose] of LOST) {
    for (const [way, , start] of WAYS) {
      const label = `${name}, ${way}`;
      await clear();
      connections.length = 0;
      toasts.set([]);
      await enter(store, HERE);
      assert.equal(await start(), true, label);
      await lose();
      await turns();
      assert.deepEqual(entries(), [[HERE, false, 200], [HERE, true, 409]], label);
      const { connected, channelId } = get(app).voice;
      assert.deepEqual([connected, channelId, store.voiceTarget], [false, null, null], label);
      assert.deepEqual(connections.map((connection) => connection.closed), [true], label);
      assert.deepEqual([captures.some((capture) => capture.live()), shows()], [false, false], label);
      assert.equal(requests.some(({ path }) => path.endsWith("/voice/leave")), false, `${label}: the place may be held by another device`);
      assert.match(get(toasts).at(-1)?.body ?? "", /a pris fin, ou un autre de vos appareils/, label);
      seated(null);
      await turns();
      assert.equal(entries().length, 2, label);
      await enter(store, HERE);
      assert.equal(get(app).voice.connected, true, `${label}: asked by the person`);
    }
  }
  await clear();
});

test("an entry refused elsewhere never leads back to a place that was ended", async () => {
  for (const [name, lose] of LOST.slice(1)) {
    await clear();
    connections.length = 0;
    await enter(store, HERE);
    server.closes = NEXT;
    const link = connections.at(-1);
    decide(null);
    await enter(store, NEXT);
    server.closes = null;
    assert.deepEqual([store.voiceTarget?.channelId, link?.closed], [HERE, false], name);
    await lose();
    await turns();
    assert.deepEqual(entries(), [[HERE, false, 200], [NEXT, false, 403], [HERE, true, 409]], name);
    assert.deepEqual([get(app).voice.connected, store.voiceTarget, link?.closed], [false, null, true], name);
  }
  await clear();
});

test("a cut alone brings back the place, where the server says it is", async () => {
  for (const [name, place, cut] of [
    ["gateway", HERE, () => reconnect()],
    ["link", HERE, () => connections.at(-1)?.fail(new Error("the relay restarted"))],
    ["gateway, moved meanwhile", ELSEWHERE, () => (decide(ELSEWHERE), reconnect())],
    ["link, moved meanwhile", ELSEWHERE, () => (decide(ELSEWHERE), connections.at(-1)?.fail(new Error("moved")))],
  ] as [string, string, () => unknown][]) {
    await clear();
    connections.length = 0;
    await enter(store, HERE);
    await cut();
    await turns();
    const [first, ...others] = entries();
    assert.deepEqual(first, [HERE, false, 200], name);
    assert.ok(others.length > 0 && others.every(([, returning, status]) => returning && status === 200), name);
    assert.deepEqual([get(app).voice.connected, get(app).voice.channelId, store.voiceTarget?.channelId], [true, place, place], name);
    assert.deepEqual(connections.filter((connection) => !connection.closed).map((connection) => connection.place), [place], name);
  }
  await clear();
});

test("a return answered after an entry asked by the person leaves that entry alone", async () => {
  for (const wanted of [HERE, NEXT]) {
    await clear();
    connections.length = 0;
    await enter(store, HERE);
    rights("suspended");
    const interrupted = Promise.withResolvers<void>();
    server.interrupts = interrupted.promise;
    rights("ready");
    await turns();
    await enter(store, wanted);
    interrupted.resolve();
    server.interrupts = null;
    await turns();
    assert.deepEqual(entries(), [[HERE, false, 200], [HERE, true, 503], [wanted, false, 200]], wanted);
    const { connected, channelId, suspended } = get(app).voice;
    assert.deepEqual([connected, channelId, suspended === true], [true, wanted, false], wanted);
    assert.deepEqual(connections.filter((connection) => !connection.closed).map((connection) => connection.place), [wanted], wanted);
  }
  await clear();
});

test("news that take no place away never close a voice channel that opens", async () => {
  const NEWS: [string, () => unknown][] = [
    ["a hundred changes of microphone", () => Array.from({ length: 100 }, () => seated(HERE))],
    ["moved, then moved back", () => (seated(ELSEWHERE), seated(HERE))],
    ["somebody else leaves", () => dispatch("VOICE_STATE_UPDATE", { user_id: "2", guild_id: "7", channel_id: null })],
  ];
  for (const step of ["answer", "joining"] as const) {
    for (const [name, tell] of NEWS) {
      await leaveWhileEntering(step, tell);
      const open = connections.filter((connection) => !connection.closed).map((connection) => connection.place);
      assert.deepEqual([get(app).voice.connected, get(app).voice.channelId, open, joins()], [true, HERE, [HERE], [HERE]], `${name}, ${step}`);
    }
  }
  await clear();
});

test("a channel created on arrival is kept, from outside a voice channel as from another one", async () => {
  const GENERATOR = "60";
  const channels = [
    { id: GENERATOR, guild_id: "7", kind: "voice", is_temp_voice_generator: true },
    { id: ELSEWHERE, guild_id: "7", kind: "voice", temp_voice_owner_id: "1" },
  ];
  app.update((state) => ({ ...state, channels: channels as unknown as typeof state.channels }));
  for (const from of [null, HERE]) {
    await clear();
    connections.length = 0;
    if (from !== null) {
      await enter(store, from);
    }
    server.spawns = ELSEWHERE;
    await enter(store, GENERATOR);
    seated(ELSEWHERE);
    await turns();
    server.spawns = null;
    const open = connections.filter((connection) => !connection.closed).map((connection) => connection.place);
    assert.deepEqual([get(app).voice.connected, get(app).voice.channelId, open], [true, ELSEWHERE, [ELSEWHERE]], String(from));
    assert.deepEqual(joins(), from === null ? [GENERATOR] : [from, GENERATOR], String(from));
  }
  app.update((state) => ({ ...state, channels: [] }));
  await clear();
});

test("a share or a camera asked while the link opens again is published on the new link, or given up out loud", async () => {
  for (const [way, , start] of WAYS) {
    for (const step of ["seat", "answer", "joining"] as const) {
      for (const pause of [false, true]) {
        const label = `${way}, ${step}, ${pause ? "chosen after" : "chosen before"} the link`;
        await clear();
        connections.length = 0;
        await enter(store, HERE);
        const link = hold(step);
        connections.at(-1)?.fail(new Error("the relay restarted"));
        await link.reached;
        const choice = pause ? hold("capture") : null;
        const done = start();
        await (choice === null ? turns() : Promise.race([choice.reached, done]));
        link.release();
        await turns();
        choice?.release();
        const started = await done;
        await turns();
        assert.equal(get(app).voice.connected, true, label);
        const last = new Map(published.map((entry) => [entry.source, entry]));
        const source = way === "camera" ? "camera" : "screen";
        if (started) {
          assert.deepEqual(last.get(source), { place: HERE, source, live: true }, label);
          assert.equal(captures.filter((capture) => capture.live()).length, 1, label);
        } else {
          assert.match(get(app).error ?? "", /Vous pouvez recommencer|avant de diffuser/, label);
          assert.deepEqual([shows(), captures.some((capture) => capture.live()), last.get(source)?.live ?? false], [false, false, false], label);
          assert.equal(await start(), true, `${label}: asked again`);
        }
      }
    }
  }
  await clear();
});

const DIRECT = "60";

const callWith = (...members: string[]): Record<string, unknown> => ({ dm_id: DIRECT, caller_id: "1", ringing: [], participants: members.map((user_id) => ({ user_id })) });

const inCall = (userId: string, channelId: string | null): void => dispatch("VOICE_STATE_UPDATE", { user_id: userId, guild_id: null, dm_id: DIRECT, channel_id: channelId });

async function callFrom(...others: string[]): Promise<void> {
  await clear();
  await enter(store, HERE);
  app.update((state) => ({ ...state, dms: [{ id: DIRECT, is_group: true, recipients: [] }] }) as unknown as typeof state);
  assert.equal(await session.joinDmCall(DIRECT, false), true);
  for (const userId of others) {
    inCall(userId, DIRECT);
  }
  dispatch("CALL_UPDATE", callWith("1", ...others));
  await turns();
  requests.length = 0;
  sounds.length = 0;
}

test("hanging up a call tells the server whoever is still there, with one sound", async () => {
  for (const others of [[], ["2"], ["2", "3"]]) {
    await callFrom(...others);
    shared.disconnectVoice();
    inCall("1", null);
    dispatch(others.length === 0 ? "CALL_ENDED" : "CALL_UPDATE", others.length === 0 ? { dm_id: DIRECT, reason: "left" } : callWith(...others));
    await turns();
    const left = requests.filter(({ path }) => path.includes("/voice/")).map(({ path }) => path.replace(/^.*\/api\/v1/, ""));
    assert.deepEqual(left, ["/voice/leave"], `${others.length} other`);
    assert.deepEqual(sounds, [others.length === 0 ? "voice.leave_self" : "call.ended"], `${others.length} other`);
    assert.equal(get(app).voice.connected, false);
    assert.deepEqual(get(app).calls[DIRECT]?.participants.map(({ userId }) => userId), others.length === 0 ? undefined : others);
  }
});

test("the ones who stay in a call hear and see the one who hangs up leave", async () => {
  for (const others of [["2"], ["2", "3"]]) {
    await callFrom(...others);
    inCall("2", null);
    dispatch("CALL_UPDATE", callWith("1", ...others.slice(1)));
    await turns();
    assert.deepEqual(sounds, ["voice.leave_other"], `${others.length} other`);
    assert.deepEqual(get(app).calls[DIRECT]?.participants.map(({ userId }) => userId), ["1", ...others.slice(1)]);
    assert.equal(get(app).voice.connected, true);
  }
  await clear();
});
