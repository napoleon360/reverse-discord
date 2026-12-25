import assert from "node:assert/strict";
import { beforeEach, test } from "node:test";
import { get } from "svelte/store";
import { answers, openRig, pass, presence, rig, room, sent, settle, stream } from "./support/clipRig.ts";
import type { AppState, Room } from "./support/clipRig.ts";

const { store } = await openRig();
const { saveReplay, syncReplay } = await import("../src/lib/replayControl.ts");
const { directVoices, heardVoices } = await import("../src/lib/webrtc.ts");
const { setReplayPrefs } = await import("../src/lib/voiceExtras.ts");
const { app } = store;

const ALICE = "1";
const BOB = "2";
const DAN = "4";
const ALICE_VOICE = 16;
const BOB_VOICE = 40;
const DAN_VOICE = 90;
const HEADER = 44;

let linked: Room = room();

function change(patch: Partial<AppState>): void {
  app.update((current) => ({ ...current, ...patch }));
}

function seat(userId: string, patch: Parameters<typeof presence>[0]): void {
  const { voiceStates } = get(app);
  change({ voiceStates: { ...voiceStates, [userId]: presence({ ...voiceStates[userId], ...patch }) } });
}

function hear(userId: string, mark: number, settled = true): void {
  linked.voices.set(userId, { stream: stream(mark, { sound: true }), settled });
}

async function record(ms: number): Promise<void> {
  for (let spent = 0; spent < ms; spent += 500) {
    syncReplay(linked as never, get(app));
    await pass(500);
  }
}

class Upload {
  static files: Blob[] = [];
  static aborted = 0;
  static during: () => void = () => undefined;
  static after: () => void = () => undefined;
  readonly upload: { onprogress: unknown } = { onprogress: null };
  status = 0;
  responseText = "";
  onload: () => void = () => undefined;
  onabort: () => void = () => undefined;
  private over = false;

  open(): void {
    this.status = 0;
  }

  setRequestHeader(): void {
    this.status = 0;
  }

  abort(): void {
    if (!this.over) {
      this.over = true;
      Upload.aborted += 1;
      this.onabort();
    }
  }

  send(form: FormData): void {
    Upload.files.push(form.get("file") as Blob);
    queueMicrotask(() => {
      Upload.during();
      if (!this.over) {
        this.over = true;
        this.status = 200;
        this.responseText = JSON.stringify({ id: "7001", filename: "replay.wav", content_type: "audio/wav", size_bytes: 20 });
        this.onload();
        Upload.after();
      }
    });
  }
}

Object.defineProperty(globalThis, "XMLHttpRequest", { configurable: true, value: Upload });

async function levels(): Promise<Set<number>> {
  const bytes = await (Upload.files.at(-1) ?? new Blob()).arrayBuffer();
  const samples = new Int16Array(bytes.slice(HEADER));
  return new Set([...samples].map((value) => Math.round((value / 0x7fff) * 256)));
}

function posted(): string[] {
  return sent.filter((entry) => entry.path.includes("/messages") || entry.path.includes("/uploads")).map((entry) => `${entry.method} ${entry.path.replace("/api/v1", "")}`);
}

beforeEach(async () => {
  syncReplay(null, { ...get(app), voice: { ...get(app).voice, connected: false } });
  linked = room();
  hear(ALICE, ALICE_VOICE);
  hear(BOB, BOB_VOICE);
  setReplayPrefs({ enabled: true });
  change({
    user: { id: ALICE, username: "alice" } as never,
    dms: [{ id: "70", is_group: false, recipients: [] }] as never,
    gatewayStatus: "online",
    voice: { ...get(app).voice, connected: true, suspended: false, guildId: null, channelId: "70" },
    voiceStates: { [ALICE]: presence({ allowReplay: true }), [BOB]: presence({ allowReplay: true }), [DAN]: presence() },
  });
  await pass(500);
  syncReplay(linked as never, get(app));
  await settle();
  rig.agreements = (known) => known;
  sent.length = 0;
  answers.length = 0;
  Upload.files = [];
  Upload.aborted = 0;
  Upload.during = () => undefined;
  Upload.after = () => undefined;
});

test("a replay is posted with the agreed voices only", async () => {
  hear(DAN, DAN_VOICE);
  await record(3_000);
  const outcome = await saveReplay("share");
  assert.deepEqual([outcome?.sources, outcome?.sharedIn], [2, "70"]);
  assert.deepEqual([...(await levels())].filter((level) => level > ALICE_VOICE + BOB_VOICE), []);
  assert.deepEqual(posted(), ["POST /dms/70/messages"]);
});

test("a voice handed over to somebody else is kept only after the margin", async () => {
  await record(2_000);
  hear(BOB, DAN_VOICE, false);
  await record(1_500);
  linked.voices.set(BOB, { stream: stream(BOB_VOICE, { sound: true }), settled: true });
  await record(1_000);
  await saveReplay("share");
  const heard = await levels();
  assert.deepEqual([...heard].filter((level) => level > ALICE_VOICE + BOB_VOICE), [], "what the reassigned track still carried is not kept");
  assert.ok(heard.has(ALICE_VOICE + BOB_VOICE), "what was kept before and after the margin stays");
});

test("the same track that changes hands is cut for the margin", async () => {
  await record(1_000);
  const media = linked.voices.get(BOB);
  assert.ok(media !== undefined);
  linked.voices.set(BOB, { stream: media.stream, settled: false });
  (media.stream as ReturnType<typeof stream>).mark = DAN_VOICE;
  await record(1_500);
  await saveReplay("share");
  assert.deepEqual([...(await levels())].filter((level) => level > ALICE_VOICE + BOB_VOICE), []);
});

test("the margin of a voice comes from the slot that carries it", () => {
  const now = performance.now();
  const slot = (userId: string, settledAt: number | null): object => ({ userId, stream: stream(BOB_VOICE, { sound: true }), handover: { turn: 1, settledAt } });
  const connection = {
    selfId: ALICE,
    outgoing: { stream: stream(ALICE_VOICE, { sound: true }) },
    peers: new Map(),
    relay: null,
    report: { transport: "sfu", relayPeers: [] },
    sfu: { slots: [slot(BOB, null), slot(DAN, now - 200), slot("5", now - 5_000)], ears: [] },
  } as never;
  for (const voices of [directVoices(connection), heardVoices(connection)]) {
    assert.deepEqual([...voices].map(([owner, media]) => [owner, media.settled]).sort(), [[ALICE, true], [BOB, false], [DAN, false], ["5", true]]);
  }
});

const BREAKS: [string, () => void][] = [
  ["a withdrawal", () => seat(BOB, { allowReplay: false })],
  ["a departure", () => seat(BOB, { channelId: null })],
  ["one's own withdrawal", () => seat(ALICE, { allowReplay: false })],
  ["a lost gateway", () => change({ gatewayStatus: "reconnecting" as never })],
  ["another channel", () => change({ voice: { ...get(app).voice, channelId: "71" } })],
  ["signing out", () => change({ user: null })],
];

test("an agreement that ends while the replay is uploaded stops it before the message", async () => {
  for (const [why, end] of BREAKS) {
    const { user, voice, voiceStates, gatewayStatus } = get(app);
    for (const moment of ["during", "after"] as const) {
      await record(1_500);
      sent.length = 0;
      Upload.aborted = 0;
      Upload[moment] = end;
      await assert.rejects(saveReplay("share"), /le replay n'a pas été partagé/, `${why} ${moment}`);
      Upload[moment] = () => undefined;
      await settle();
      assert.equal(Upload.aborted, moment === "during" ? 1 : 0, why);
      assert.deepEqual(posted(), moment === "during" ? [] : ["DELETE /uploads/7001"], `${why} ${moment}`);
      change({ user, voice, voiceStates, gatewayStatus });
      syncReplay(linked as never, get(app));
      await pass(500);
    }
  }
});

test("an agreement given back during the upload does not repair it", async () => {
  await record(1_500);
  Upload.during = () => {
    seat(BOB, { allowReplay: false });
    seat(BOB, { allowReplay: true });
  };
  await assert.rejects(saveReplay("share"), /le replay n'a pas été partagé/);
  assert.deepEqual(posted(), []);
});

test("a replay with somebody else leaves only if the server still holds every agreement", async () => {
  const refusals: [string, typeof rig.agreements][] = [
    ["no answer", () => null],
    ["a withdrawal this device has not received", ({ shares }) => ({ voices: [ALICE], shares })],
    ["the agreements of another channel", (known) => ({ ...known, channelId: "71" })],
    [
      "a withdrawal given back before the answer",
      (known) => {
        seat(BOB, { allowReplay: false });
        seat(BOB, { allowReplay: true });
        return known;
      },
    ],
  ];
  for (const [why, answer] of refusals) {
    for (const target of ["download", "share"] as const) {
      await record(1_500);
      sent.length = 0;
      rig.agreements = answer;
      const refused = assert.rejects(saveReplay(target), /toujours d'accord/, `${why} ${target}`);
      await pass(3_000);
      await refused;
      assert.deepEqual([Upload.files.length, posted()], [0, []], `${why} ${target}`);
      rig.agreements = (known) => known;
    }
  }
  await record(1_500);
  Upload.after = () => {
    rig.agreements = ({ shares }) => ({ voices: [ALICE], shares });
  };
  await assert.rejects(saveReplay("share"), /n'a pas été partagé/);
  assert.deepEqual(posted(), ["DELETE /uploads/7001"], "a withdrawal during the upload is asked for again before the message");
});

test("a replay of one's own voice alone asks nothing", async () => {
  seat(BOB, { allowReplay: false });
  await record(1_500);
  sent.length = 0;
  rig.agreements = () => null;
  assert.equal((await saveReplay("share"))?.sources, 1);
  assert.deepEqual(posted(), ["POST /dms/70/messages"]);
});
