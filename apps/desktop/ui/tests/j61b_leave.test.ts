import assert from "node:assert/strict";
import { test } from "node:test";
import { get } from "svelte/store";
import { captures, connections, dispatch, enter, hold, openVoiceRig, published, requests, server, turns } from "./support/voiceRig.ts";
import type { Step } from "./support/voiceRig.ts";

const { store, late, shared } = await openVoiceRig();
const { app } = store;

const HERE = "70";
const NEXT = "80";
const ELSEWHERE = "90";

const CHOICE = { profile: "720p30", fps: 30, width: 1_280, height: 720, audio: true } as unknown as Parameters<typeof late.startNativeScreenShare>[0];

const SHARE_STEPS: Step[] = ["capture", "agreement", "request", "publication", "sound"];

const WAYS: [string, Step[], () => Promise<boolean>][] = [
  ["browser", SHARE_STEPS, () => late.startScreenShare("720p30" as never, { audio: true })],
  ["native", SHARE_STEPS, () => late.startNativeScreenShare(CHOICE, { kind: "window", id: "1" } as never)],
  ["camera", ["capture", "request", "publication"], () => store.startCamera()],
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
  await store.endScreenShare(false);
  await store.endCamera(false);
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
  const first = store.startCamera();
  await point.reached;
  const second = store.startCamera();
  point.release();
  assert.deepEqual(await Promise.all([first, second]), [true, true]);
  assert.equal(captures.length, 1);
  await store.endCamera(true);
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
