import assert from "node:assert/strict";
import { test } from "node:test";
import { get } from "svelte/store";
import { Tab, captures, connections, enter, openVoiceRig, requests, tabs, turns } from "./support/voiceRig.ts";

const HERE = "20";
const { store, session, shared } = await openVoiceRig();
const { app } = store;
const { outranked } = await import("../src/lib/voiceTabs.ts");
const { toasts } = await import("../src/lib/panels.ts");

const claimed = (tab: Tab): { user: string; at: number; tab: string } => tab.heard.at(-1) as never;

test("un vocal pris dans un autre onglet ferme celui-ci une fois pour toutes, sans rien dire au serveur", async () => {
  const other = new Tab();
  await enter(store, HERE);
  assert.equal(await session.startCamera(), true);
  const mine = claimed(other);
  assert.equal(mine.user, "1");
  const asked = requests.length;
  const opened = connections.length;
  for (const ignored of [{ ...mine, tab: "~", at: mine.at - 1 }, { ...mine, tab: "~", user: "2", at: mine.at + 1 }, { ...mine, at: mine.at + 1 }, null, "x", {}]) {
    other.postMessage(ignored);
    await turns();
    assert.equal(get(app).voice.connected, true, JSON.stringify(ignored));
  }
  other.postMessage({ user: "1", tab: "~", at: mine.at + 1 });
  await turns();
  assert.equal(get(app).voice.connected, false);
  assert.equal(get(app).voice.channelId, null);
  assert.equal(get(app).cameraOn, false);
  assert.equal(captures.some((capture) => capture.live()), false);
  assert.deepEqual(requests.slice(asked), []);
  assert.equal(connections.length, opened);
  assert.equal(get(toasts).at(-1)?.title, "Vocal repris dans un autre onglet");
  assert.deepEqual([...tabs], [other]);
  await enter(store, HERE);
  assert.equal(get(app).voice.connected, true);
  assert.equal(outranked({ user: "1", tab: "~", at: mine.at }, claimed(other)), true);
  shared.disconnectVoice();
  await turns();
  assert.deepEqual([...tabs], [other]);
  other.close();
});

test("deux onglets entrés au même instant ne sortent jamais tous les deux", () => {
  const [first, second] = ["a", "b"].map((tab) => ({ user: "1", tab, at: 5 }));
  assert.deepEqual([outranked(first, second), outranked(second, first)], [true, false]);
  assert.equal(outranked(null, first), false);
  assert.equal(outranked(first, null), false);
});
