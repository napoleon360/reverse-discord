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

test("a call in the clear goes on when its room is set to encrypted for the next one, and only that call", async () => {
  localStorage.removeItem(KEY);
  announce(false);
  app.update((state) => ({ ...state, error: null }));
  for (const alone of [false, true]) {
    await enter(store, ROOM);
    if (!alone) {
      dispatch("VOICE_STATE_UPDATE", { user_id: "2", guild_id: "7", channel_id: ROOM, encrypted: false });
    }
    announce(true);
    await turns();
    assert.match(memory(), /"70"/, "the next call is expected encrypted");
    await reconnect();
    await turns();
    assert.deepEqual([get(app).voice.connected, get(app).voice.channelId, get(app).voice.encrypted], [true, ROOM, false], `alone: ${alone}`);
    dispatch("VOICE_STATE_UPDATE", { user_id: "2", guild_id: "7", channel_id: null });
    reset();
    announce(false);
    app.update((state) => ({ ...state, voiceChannelId: ROOM }));
    assert.equal(await store.connectVoice(), null, "a new entry asks again");
    assert.deepEqual(asked, [ROOM]);
    localStorage.removeItem(KEY);
    reset();
  }

  await enter(store, ROOM);
  dispatch("VOICE_STATE_UPDATE", { user_id: "2", guild_id: "7", channel_id: ROOM, encrypted: true });
  await reconnect();
  await turns();
  assert.equal(get(app).voice.connected, false, "a call whose people are said to be encrypted never takes this device back in the clear");
  dispatch("VOICE_STATE_UPDATE", { user_id: "2", guild_id: "7", channel_id: null });
  reset();
  localStorage.removeItem(KEY);

  await session.joinDmCall(DIRECT, false);
  announce(true);
  await turns();
  await reconnect();
  await turns();
  assert.deepEqual([get(app).voice.connected, get(app).voice.channelId], [true, DIRECT], "a private call as well");
  dispatch("VOICE_STATE_UPDATE", { user_id: "1", guild_id: "7", channel_id: ROOM });
  await turns();
  assert.equal(get(app).voice.connected, false, "a move to another room set to encrypted is still refused");
  reset();
  announce(false);
  localStorage.removeItem(KEY);
});

test("a call in the clear that came back encrypted is an encrypted call: nothing takes it back to the clear", async () => {
  const forget = (): void => localStorage.removeItem(KEY);
  forget();
  announce(false);
  await enter(store, ROOM);
  assert.equal(get(app).voice.encrypted, false);
  server.encrypts = true;
  await reconnect();
  await turns();
  assert.deepEqual([get(app).voice.connected, get(app).voice.encrypted], [true, true], "the next call of the room is encrypted");
  forget();
  server.encrypts = false;
  await reconnect();
  await turns();
  assert.equal(get(app).voice.connected, false, "having been there in the clear before does not count, even without the memory");
  reset();

  await enter(store, OTHER);
  server.encrypts = true;
  dispatch("VOICE_STATE_UPDATE", { user_id: "1", guild_id: "7", channel_id: ROOM });
  await turns();
  assert.deepEqual([get(app).voice.channelId, get(app).voice.encrypted, get(app).voice.muted], [ROOM, true, false]);
  server.encrypts = false;
  dispatch("VOICE_STATE_UPDATE", { user_id: "1", guild_id: "7", channel_id: OTHER });
  await turns();
  assert.deepEqual([get(app).voice.channelId, get(app).voice.encrypted, get(app).voice.muted], [OTHER, false, true], "back in the room where the call was in the clear, the microphone is closed");
  dispatch("VOICE_STATE_UPDATE", { user_id: "1", guild_id: "7", channel_id: ROOM });
  await turns();
  assert.equal(get(app).voice.connected, false, "and the encrypted room does not open in the clear on the way back");
  reset();
  forget();
});

test("hanging up while the entry is being prepared stops it before the server and the microphone", async () => {
  const before = joins();
  app.update((state) => ({ ...state, activeGuildId: "7", voiceChannelId: OTHER }));
  const entry = store.connectVoice();
  shared.disconnectVoice();
  assert.equal(await entry, false);
  await turns();
  assert.deepEqual([joins(), connections.length, get(app).voice.connected], [before, 0, false]);
  const [first, second] = [store.connectVoice(), session.joinDmCall(DIRECT, false)];
  await Promise.all([first, second]);
  await turns();
  assert.equal(get(app).voice.channelId, DIRECT, "the last entry asked is the one that counts");
  reset();
});
