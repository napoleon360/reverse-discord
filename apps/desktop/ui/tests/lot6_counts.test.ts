import assert from "node:assert/strict";
import { test } from "node:test";
import { get } from "svelte/store";
import { dispatch, openVoiceRig, sounds, turns } from "./support/voiceRig.ts";

const { store, shared } = await openVoiceRig();
const { app } = store;

const ALICE = { id: "1", username: "alice" };
const BOB = { id: "2", username: "bob" };
const DIRECT = { id: "50", is_group: false, recipients: [ALICE, BOB] };

function said(id: string): void {
  dispatch("MESSAGE_CREATE", { id, channel_id: "20", guild_id: "7", author_id: BOB.id, content: "<@1> salut", mentions: [ALICE], reply_to: null });
}

function told(id: string): void {
  dispatch("DM_MESSAGE_CREATE", { channel: DIRECT, message: { id, dm_id: "50", author_id: BOB.id, content: "salut", reply_to: null } });
}

test("a message already counted by the first state is not counted again when its event follows", async () => {
  await store.startSession("t", ALICE as never);
  dispatch("READY", {
    session_id: "s",
    user: ALICE,
    read_states: [
      { channel_id: "20", guild_id: "7", last_message_id: "1000", last_read_id: "900", mention_count: 1, unread_count: 1 },
      { channel_id: "50", guild_id: null, last_message_id: "1001", last_read_id: "900", mention_count: 1, unread_count: 1 },
    ],
  });
  await turns();
  app.update((state) => ({ ...state, dms: [DIRECT] as never }));
  const direct = get(app).readStates["50"]?.unreadCount;
  assert.equal(store.channelMentions(get(app), "20"), 1);
  sounds.length = 0;
  said("1000");
  told("1001");
  await turns();
  assert.equal(store.channelMentions(get(app), "20"), 1);
  assert.equal(get(app).readStates["50"]?.unreadCount, direct);
  assert.deepEqual(sounds, [], "and nothing rings twice");
  said("1002");
  await turns();
  assert.equal(store.channelMentions(get(app), "20"), 2, "the next one counts");
});

test("Escape drops the reply of the open conversation and only that one", () => {
  const message = { id: "1000", channel_id: "20", author_id: BOB.id, content: "salut" };
  const direct = { id: "1001", dm_id: "50", author_id: BOB.id, content: "salut" };
  app.update((state) => ({ ...state, mode: "guild", activeChannelId: "20", activeDmId: "50", replyTo: message, dmReplyTo: direct }) as never);
  assert.equal(shared.dropOpenReply(), true);
  assert.equal(get(app).replyTo, null);
  assert.equal(get(app).dmReplyTo?.id, "1001");
  assert.equal(shared.dropOpenReply(), false, "nothing is left to drop here");
  app.update((state) => ({ ...state, mode: "home" }) as never);
  assert.equal(shared.dropOpenReply(), true);
  assert.equal(get(app).dmReplyTo, null);
  app.update((state) => ({ ...state, activeDmId: "51", dmReplyTo: direct }) as never);
  assert.equal(shared.dropOpenReply(), false, "the reply waits in the conversation it was written in");
});
