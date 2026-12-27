import assert from "node:assert/strict";
import { test } from "node:test";
import { get } from "svelte/store";
import { asked, connections, dispatch, enter, openVoiceRig, reconnect, requests, server, turns } from "./support/voiceRig.ts";

const { store, shared, session } = await openVoiceRig();
const { app } = store;
const { watchSeals } = await import("../src/lib/sealWatch.ts");
const { toasts } = await import("../src/lib/panels.ts");

const ROOM = "70";
const OTHER = "80";
const DIRECT = "90";
const KEY = "rcord.sealed.v1:1";

const joins = (): number => requests.filter(({ path }) => path.endsWith("/voice/join")).length;
const memory = (): string => localStorage.getItem(KEY) ?? "";

function announce(encrypted: boolean): void {
  app.update((state) => ({
    ...state,
    channels: [ROOM, OTHER].map((id) => ({ id, guild_id: "7", name: `Salon ${id}`, kind: "voice", voice_encrypted: encrypted && id === ROOM })) as never,
    dms: [{ id: DIRECT, is_group: false, recipients: [], ...(encrypted ? { call_encrypted: true } : {}) }] as never,
  }));
}

function reset(): void {
  shared.disconnectVoice();
  asked.length = 0;
  requests.length = 0;
  connections.length = 0;
  Object.assign(server, { encrypts: false, agrees: false, closes: null });
}

test("a room already seen encrypted and now announced in the clear sends nothing before the person has agreed", async () => {
  await enter(store, OTHER);
  assert.deepEqual([asked, get(app).voice.connected], [[], true], "a room never seen encrypted opens as before");
  watchSeals();
  announce(true);
  await turns();
  assert.deepEqual(JSON.parse(memory()), { entered: [], seen: [ROOM, DIRECT] });
  announce(false);
  await turns();

  const before = joins();
  app.update((state) => ({ ...state, voiceChannelId: ROOM }));
  assert.equal(await store.connectVoice(), null, "refusing is neither an entry nor a failure");
  await turns();
  assert.deepEqual([asked, joins()], [[ROOM], before], "the server is not even told");
  assert.deepEqual([get(app).voice.channelId, get(app).voice.connected, get(app).error], [OTHER, true, null], "the call in progress goes on");
  assert.equal(await session.joinDmCall(DIRECT, false), false);
  assert.deepEqual([asked, joins()], [[ROOM, DIRECT], before], "a private call does not ring");

  server.agrees = true;
  server.closes = ROOM;
  assert.equal(await store.connectVoice(), false);
  assert.match(memory(), /"70"/, "an entry that fails keeps the question");
  server.closes = null;
  dispatch("VOICE_STATE_UPDATE", { user_id: "1", guild_id: "7", channel_id: ROOM });
  await turns();
  assert.equal(get(app).voice.connected, false, "a choice whose entry failed does not serve for a move");
  assert.match(memory(), /"70"/);
  await enter(store, OTHER);
  app.update((state) => ({ ...state, voiceChannelId: ROOM }));
  app.update((state) => ({ ...state, error: null }));
  assert.equal(await store.connectVoice(), true);
  assert.deepEqual([asked.at(-1), get(app).voice.channelId, get(app).voice.encrypted], [ROOM, ROOM, false]);
  assert.doesNotMatch(memory(), /"70"/, "the person chose: the question is not asked again");
  assert.match(memory(), /"90"/, "for this room only");
  reset();
});

test("a room entered encrypted is remembered, and neither a return nor a move opens it in the clear", async () => {
  server.encrypts = true;
  announce(true);
  await enter(store, ROOM);
  assert.equal(get(app).voice.encrypted, true);
  assert.deepEqual(JSON.parse(memory()).entered, [ROOM]);
  server.encrypts = false;
  announce(false);
  await reconnect();
  await turns();
  assert.deepEqual([get(app).voice.connected, asked.length], [false, 0], "coming back alone does not open it");
  assert.match(get(toasts).at(-1)?.body ?? "", /rien n'a été envoyé/);
  assert.equal(connections.filter((connection) => !connection.closed).length, 0);

  reset();
  await enter(store, OTHER);
  dispatch("VOICE_STATE_UPDATE", { user_id: "1", guild_id: "7", channel_id: ROOM });
  await turns();
  assert.equal(get(app).voice.connected, false, "being moved there is not a choice");
  assert.ok(requests.some(({ path }) => path.endsWith("/voice/leave")), "the seat is given back");
  reset();
});

test("a temporary room is judged by its own memory, and the memory goes away with the account", async () => {
  localStorage.setItem(KEY, JSON.stringify({ entered: ["75"], seen: [] }));
  announce(false);
  server.spawns = "75";
  app.update((state) => ({ ...state, activeGuildId: "7", voiceChannelId: OTHER }));
  await store.connectVoice();
  assert.equal(get(app).voice.connected, false, "the room given in return was known as encrypted");
  server.spawns = null;
  reset();
  app.update((state) => ({ ...state, error: null }));
  localStorage.setItem("rcord.sealed.v1:2", JSON.stringify({ entered: [ROOM], seen: [] }));
  await enter(store, ROOM);
  assert.deepEqual([asked, get(app).voice.connected], [[], true], "the memory of another account does not count");
  await store.signOut();
  assert.equal(localStorage.getItem(KEY), null);
  assert.notEqual(localStorage.getItem("rcord.sealed.v1:2"), null, "only the account that leaves is forgotten");
});
