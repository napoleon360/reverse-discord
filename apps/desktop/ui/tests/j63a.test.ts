import assert from "node:assert/strict";
import { test } from "node:test";
import { get } from "svelte/store";
import { failureNotice } from "../src/lib/failureNotice.ts";
import type { FailureInput } from "../src/lib/failureNotice.ts";
import { dispatch, openVoiceRig, requests, sounds, turns } from "./support/voiceRig.ts";

const { store, shared } = await openVoiceRig();
const { app } = store;
const { readSettings } = await import("../src/lib/preferences.ts");
const { readLocalIgnores } = await import("../src/lib/ignores.ts");
const { acceptRequest, dismissRequest, openRequests } = await import("../src/lib/messageRequests.ts");

const ALICE = { id: "1", username: "alice" };
const BOB = { id: "2", username: "bob" };
const CAROL = { id: "3", username: "carol" };
const DIRECT = { id: "50", is_group: false, recipients: [ALICE, BOB] };
const GROUP = { id: "60", is_group: true, name: "Trio", recipients: [ALICE, BOB, CAROL] };
const HELD = { id: "70", is_group: false, recipients: [ALICE, CAROL] };
const REQUEST = { dm_id: "70", sender: CAROL, is_encrypted: false, message_count: 1, last_message_id: "700", excerpt: "Bonjour" };

const answers = new Map<string, unknown>();
const direct = globalThis.fetch;
Object.defineProperty(globalThis, "fetch", {
  configurable: true,
  writable: true,
  value: async (url: string, init: { method?: string } = {}) => {
    const key = `${init.method ?? "GET"} ${new URL(url).pathname.replace("/api/v1", "")}`;
    const reply = await direct(url, init);
    return answers.has(key) ? new Response(JSON.stringify(answers.get(key)), { status: 200, headers: { "content-type": "application/json" } }) : reply;
  },
});

let next = 1_000;

function say(author: { id: string }, extra: Record<string, unknown> = {}): string {
  next += 1;
  const id = String(next);
  dispatch("MESSAGE_CREATE", { id, channel_id: "20", guild_id: "7", author_id: author.id, content: "<@1> salut", mentions: [ALICE], reply_to: null, ...extra });
  return id;
}

function tell(author: { id: string }, channel: { id: string }): string {
  next += 1;
  const id = String(next);
  dispatch("DM_MESSAGE_CREATE", { channel, message: { id, dm_id: channel.id, author_id: author.id, content: "salut", reply_to: null } });
  return id;
}

async function arrive(ignored: string[], held: string[] = []): Promise<void> {
  answers.set("GET /dms", [DIRECT, GROUP]);
  await store.startSession("t", ALICE as never);
  dispatch("READY", { session_id: "s", user: ALICE, ignored_user_ids: ignored, message_request_ids: held, read_states: [] });
  await turns();
  app.update((state) => ({ ...state, dms: [GROUP, DIRECT] as never }));
  sounds.length = 0;
}

test("an ignored author leaves no unread mark, no mention, no sound and no change of order", async () => {
  await arrive([BOB.id]);
  say(BOB);
  tell(BOB, DIRECT);
  tell(BOB, GROUP);
  await turns();
  const quiet = get(app);
  assert.equal(store.channelUnread(quiet, "20"), false);
  assert.equal(store.channelMentions(quiet, "20"), 0);
  assert.equal(quiet.readStates["50"]?.unreadCount ?? 0, 0);
  assert.equal(quiet.readStates["60"]?.unreadCount ?? 0, 0);
  assert.deepEqual(quiet.dms.map((entry) => entry.id), ["60", "50"]);
  assert.deepEqual(sounds, []);
  say(CAROL);
  tell(CAROL, GROUP);
  await turns();
  const loud = get(app);
  assert.equal(store.channelUnread(loud, "20"), true);
  assert.equal(store.channelMentions(loud, "20"), 1);
  assert.equal(loud.readStates["60"]?.unreadCount, 1);
  assert.notDeepEqual(sounds, []);
});

test("the list of ignored people follows the server, and their words are masked in every excerpt", async () => {
  await arrive([]);
  const message = { id: "9", channel_id: "20", author_id: BOB.id, content: "secret", reply_to: null } as never;
  assert.equal(store.messageExcerpt(get(app), message), "secret");
  answers.set("PUT /users/@me/ignores/2", [BOB.id]);
  assert.equal(await shared.setIgnored(BOB.id, true), true);
  assert.equal(store.ignores(get(app), BOB.id), true);
  assert.equal(store.messageExcerpt(get(app), message), "Message masqué");
  dispatch("USER_IGNORES_UPDATE", { ignored_user_ids: [] });
  assert.equal(store.ignores(get(app), BOB.id), false);
});

test("ignoring someone, or no longer doing so, counts the reactions on the screen again and leaves the rest of the messages alone", async () => {
  await arrive([]);
  const shown = [
    { id: "801", author_id: CAROL.id, content: "avant", reactions: [{ emoji: "👍", count: 2, me: false }] },
    { id: "802", author_id: CAROL.id, content: "sans relire", reactions: [{ emoji: "🎉", count: 1, me: true }] },
    { id: "attente", author_id: ALICE.id, content: "en cours d'envoi" },
  ];
  app.update((state) => ({ ...state, mode: "guild", activeGuildId: "7", activeChannelId: "20", messages: shown as never }));
  answers.set("GET /channels/20/messages", [
    { id: "802", content: "autre texte", reactions: [] },
    { id: "801", content: "autre texte", reactions: [{ emoji: "👍", count: 1, me: false }] },
  ]);
  dispatch("USER_IGNORES_UPDATE", { ignored_user_ids: [BOB.id] });
  await turns(60);
  assert.deepEqual(get(app).messages, [
    { ...shown[0], reactions: [{ emoji: "👍", count: 1, me: false }] },
    { ...shown[1], reactions: [] },
    shown[2],
  ]);
  answers.set("GET /dms/50/messages", [{ id: "901", reactions: [{ emoji: "👍", count: 1, me: false }] }]);
  app.update((state) => ({ ...state, mode: "home", activeDmId: "50", dmMessages: [{ id: "901", dm_id: "50", author_id: BOB.id, content: "salut", reactions: [] }] as never }));
  dispatch("USER_IGNORES_UPDATE", { ignored_user_ids: [] });
  await turns(60);
  assert.deepEqual(get(app).dmMessages[0].reactions, [{ emoji: "👍", count: 1, me: false }]);
  app.update((state) => ({ ...state, activeDmId: null, dmMessages: [], activeChannelId: null, messages: [] }));
  answers.delete("GET /channels/20/messages");
  answers.delete("GET /dms/50/messages");
});

test("a request waits in its folder without a sound, and opens the conversation once accepted", async () => {
  answers.set("GET /users/@me/message-requests", [REQUEST]);
  await arrive([], ["70"]);
  assert.deepEqual(openRequests(get(app)), [REQUEST]);
  dispatch("MESSAGE_REQUEST_UPDATE", { dm_ids: ["70"], status: "pending", request: { ...REQUEST, message_count: 2, last_message_id: "701" } });
  await turns();
  assert.equal(openRequests(get(app))[0]?.message_count, 2);
  assert.equal(get(app).dms.some((entry) => entry.id === "70"), false);
  assert.deepEqual(sounds, []);

  const read = requests.length;
  await store.openDm(HELD as never);
  assert.equal(get(app).homeView, "requests");
  assert.equal(get(app).activeDmId, null);
  assert.equal(requests.slice(read).some((entry) => entry.path.endsWith("/messages")), false);

  dispatch("USER_IGNORES_UPDATE", { ignored_user_ids: [CAROL.id] });
  assert.deepEqual(openRequests(get(app)), []);
  dispatch("USER_IGNORES_UPDATE", { ignored_user_ids: [] });
  await turns();

  answers.set("PUT /users/@me/message-requests/70", HELD);
  answers.set("GET /dms", [HELD, DIRECT, GROUP]);
  assert.equal(await acceptRequest("70"), true);
  dispatch("MESSAGE_REQUEST_UPDATE", { dm_ids: ["70"], status: "accepted" });
  await turns();
  assert.deepEqual(openRequests(get(app)), []);
  assert.equal(get(app).activeDmId, "70");
  assert.deepEqual(get(app).dms.map((entry) => entry.id), ["70", "50", "60"]);
});

test("a dismissed request leaves the folder on every device", async () => {
  answers.set("GET /users/@me/message-requests", [REQUEST]);
  await arrive([], ["70"]);
  answers.set("GET /users/@me/message-requests", []);
  assert.equal(await dismissRequest("70"), true);
  assert.deepEqual(get(app).messageRequests, []);
  dispatch("MESSAGE_REQUEST_UPDATE", { dm_ids: ["70"], status: "pending", request: REQUEST });
  await turns();
  assert.equal(get(app).messageRequests.length, 1);
  dispatch("MESSAGE_REQUEST_UPDATE", { dm_ids: ["70"], status: "ignored" });
  await turns();
  assert.deepEqual(get(app).messageRequests, []);
});

test("people ignored on this device before the change join the account once", async () => {
  localStorage.setItem("rcord.localSets", JSON.stringify({ ignored: ["2", "3", "2", "x"], soundboardMuted: ["9"], videoBlocked: [] }));
  answers.set("PUT /users/@me/ignores/2", ["2"]);
  answers.set("PUT /users/@me/ignores/3", ["2", "3"]);
  await arrive([]);
  assert.deepEqual(get(app).ignoredUsers, ["2", "3"]);
  const kept = readLocalIgnores(localStorage.getItem("rcord.localSets"));
  assert.deepEqual(kept, { ids: [], rest: { soundboardMuted: ["9"], videoBlocked: [] } });
  assert.deepEqual(readLocalIgnores("not json"), { ids: [], rest: {} });
});

test("settings know the four modes and the offer, and refusals say what to do", () => {
  const read = (ui: Record<string, unknown>) => readSettings({ notifications: [], ui })?.ui;
  for (const mode of ["everyone", "requests", "guild_members", "friends_only"]) {
    assert.equal(read({ dm_privacy: mode })?.dm_privacy, mode);
  }
  assert.equal(read({ message_requests_offer: true })?.message_requests_offer, true);
  assert.equal(read({})?.message_requests_offer, false);
  const refused = (code: number): string => {
    const input: FailureInput = { status: 403, code, message: "", retryAfter: null, place: "dm", blockedByMe: false, peerName: "Alice", maxFileLabel: null, now: 0 };
    return failureNotice(input).body;
  };
  assert.match(refused(40160), /Alice a reçu vos trois premiers messages/);
  assert.match(refused(40161), /Acceptez d'abord/);
});

test("a notification names the application it has never seen and who ran it, but nothing to someone who blocked that person", async () => {
  const robot = { id: "90", username: "rappels", display_name: "Rappels", bot: true };
  const launched = (channel: { id: string }): void => {
    next += 1;
    const app = { interaction: { id: "8", command_name: "rappel", user_id: BOB.id, user_name: BOB.username, personal: true } };
    dispatch("DM_MESSAGE_CREATE", { channel, message: { id: String(next), dm_id: channel.id, author_id: robot.id, content: "salut", reply_to: null, app } });
  };
  const told: string[] = [];
  answers.set("GET /users/90", robot);
  try {
    await arrive([]);
    store.setAlertWatcher((alert) => told.push(alert.title));
    launched(DIRECT);
    await turns();
    launched(GROUP);
    await turns();
    assert.deepEqual(told, ["Rappels (application), utilisée par bob", "Rappels (application), utilisée par bob — Trio"]);
    app.update((state) => ({ ...state, relationships: [{ kind: "blocked", user: BOB }] as never }));
    launched(GROUP);
    await turns();
    assert.equal(told.length, 2);
  } finally {
    store.setAlertWatcher(null);
    answers.delete("GET /users/90");
  }
});
