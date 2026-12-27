import assert from "node:assert/strict";
import { test } from "node:test";
import { get } from "svelte/store";
import { openVoiceRig, requests, turns } from "./support/voiceRig.ts";

const { store } = await openVoiceRig();
const api = await import("../src/lib/api.ts");

const renewals = (): number => requests.filter(({ path }) => path.endsWith("/auth/refresh")).length;

test("once someone signs out, nothing asks to renew the closed session, and the next sign-in renews as before", async () => {
  await store.startSession("t", { id: "1", username: "alice" } as never);
  await turns();
  requests.length = 0;
  const leaving = api.logout();
  assert.equal(await api.refreshSession(), "refused");
  await leaving;
  assert.equal(await api.refreshSession(), "refused");
  assert.equal(renewals(), 0);
  assert.equal(requests.filter(({ path }) => path.endsWith("/auth/logout")).length, 1);
  store.dropSession(null);
  assert.equal(get(store.app).user, null);
  await api.login("alice", "mot de passe").catch(() => undefined);
  assert.notEqual(await api.refreshSession(), "refused");
  assert.equal(renewals(), 1);
});
