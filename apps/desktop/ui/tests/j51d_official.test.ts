import assert from "node:assert/strict";
import test from "node:test";
import { answerTrace, dmScope, readModal, scopedDm } from "../src/lib/interactionTrace.ts";

test("a direct message scope round-trips and never looks like a server", () => {
  assert.equal(dmScope("6000"), "dm:6000");
  assert.equal(scopedDm(dmScope("6000")), "6000");
  assert.equal(scopedDm("1000"), null);
});

test("a component answer in a direct message settles the pending click", () => {
  const app = { interaction: { id: "77", name: "timer", user_id: "1" }, components: [] };
  assert.deepEqual(answerTrace("DM_MESSAGE_UPDATE", { id: "9001", dm_id: "6000", content: "", app }), {
    interactionId: "77",
    messageId: "9001",
    updated: true,
  });
  assert.deepEqual(answerTrace("DM_MESSAGE_CREATE", { channel: { id: "6000" }, message: { id: "9002", dm_id: "6000", app } }), {
    interactionId: "77",
    messageId: "9002",
    updated: false,
  });
  assert.deepEqual(answerTrace("MESSAGE_UPDATE", { id: "9003", channel_id: "5000", app }), {
    interactionId: "77",
    messageId: "9003",
    updated: true,
  });
  assert.deepEqual(answerTrace("DM_MESSAGE_CREATE", { channel: { id: "6000" } }), { interactionId: null, messageId: null, updated: false });
  assert.equal(answerTrace("TYPING_START", { channel_id: "5000" }), null);
});

test("a modal opened from a direct message has no server", () => {
  const base = {
    id: "1",
    interaction_id: "2",
    application_id: "3",
    channel_id: "6000",
    custom_id: "avis",
    title: "Votre avis",
    application_name: "Nex",
    components: [],
  };
  assert.notEqual(readModal(base), null);
  assert.notEqual(readModal({ ...base, guild_id: null }), null);
  assert.notEqual(readModal({ ...base, guild_id: "1000" }), null);
  assert.equal(readModal({ ...base, guild_id: 1000 }), null);
  assert.equal(readModal({ ...base, channel_id: undefined }), null);
  assert.equal(readModal({ ...base, components: "aucun" }), null);
});
