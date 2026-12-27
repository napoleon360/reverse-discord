import assert from "node:assert/strict";
import { test } from "node:test";
import { get } from "svelte/store";
import { openVoiceRig, requests, turns } from "./support/voiceRig.ts";

const { store } = await openVoiceRig();
const api = await import("../src/lib/api.ts");

const alice = { id: "1", username: "alice" } as never;
const renewals = (): number => requests.filter(({ path }) => path.endsWith("/auth/refresh")).length;
const answered = globalThis.fetch;

type Call = { step: string; bearer: string | null; body: Record<string, unknown> };

function serverWith(valid: { access: string; next: string | null }, wait: Promise<void> = Promise.resolve()): Call[] {
  const calls: Call[] = [];
  globalThis.fetch = (async (url: string, init: { headers?: Record<string, string>; body?: string } = {}) => {
    const step = /\/auth\/(logout|refresh)$/.exec(url)?.[1];
    if (step === undefined) {
      return answered(url, init);
    }
    const bearer = init.headers?.authorization?.replace("Bearer ", "") ?? null;
    calls.push({ step, bearer, body: JSON.parse(init.body ?? "{}") as Record<string, unknown> });
    if (step === "refresh") {
      await wait;
      if (valid.next === null) {
        return new Response(JSON.stringify({ code: 40067, message: "refused" }), { status: 401 });
      }
      valid.access = valid.next;
      return new Response(JSON.stringify({ token: valid.next, refresh_token: "r2", expires_at: 1, user: alice }));
    }
    return bearer === valid.access ? new Response("ok") : new Response(JSON.stringify({ code: 40001, message: "expired" }), { status: 401 });
  }) as typeof fetch;
  return calls;
}

async function signedIn(): Promise<void> {
  api.configure({ token: "t", refresh: "r1" });
  await store.startSession("t", alice);
  await turns();
}

function nothingKept(): void {
  assert.equal(get(store.app).user, null);
  assert.equal(api.getToken(), null);
  assert.equal(localStorage.getItem("rcord.token"), null);
  assert.equal(localStorage.getItem("rcord.refresh"), null);
}

test("once someone signs out, nothing asks to renew the closed session, and the next sign-in renews as before", async () => {
  await store.startSession("t", alice);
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

test("signing out with an expired access token renews it once, then closes the session on the server", async () => {
  await signedIn();
  const calls = serverWith({ access: "none", next: "t2" });
  await store.signOut();
  assert.deepEqual(calls, [
    { step: "logout", bearer: "t", body: {} },
    { step: "refresh", bearer: null, body: { refresh_token: "r1", user_id: "1" } },
    { step: "logout", bearer: "t2", body: {} },
  ]);
  nothingKept();
  assert.equal(get(store.app).error, null);
});

test("a session the server no longer knows is a closed session", async () => {
  await signedIn();
  const calls = serverWith({ access: "none", next: null });
  await store.signOut();
  assert.deepEqual(calls.map(({ step }) => step), ["logout", "refresh"]);
  nothingKept();
  assert.equal(get(store.app).error, null);
});

test("a renewal still in flight when someone signs out never signs them in again", async () => {
  await signedIn();
  const gate = Promise.withResolvers<void>();
  const calls = serverWith({ access: "t", next: "t2" }, gate.promise);
  const renewal = api.refreshSession();
  await turns(3);
  const leaving = store.signOut();
  await turns(3);
  gate.resolve();
  await Promise.all([renewal, leaving]);
  await turns();
  assert.deepEqual(calls.map(({ step, bearer }) => [step, bearer]), [["refresh", null], ["logout", "t2"]]);
  nothingKept();
  assert.equal(await api.refreshSession(), "refused");
});

test("the person is told when the server could not close the session", async () => {
  await signedIn();
  localStorage.setItem("rcord.sealed.v1:1", "[]");
  globalThis.fetch = (async () => {
    throw new TypeError("unreachable");
  }) as typeof fetch;
  await store.signOut();
  nothingKept();
  assert.equal(localStorage.getItem("rcord.sealed.v1:1"), null);
  assert.equal(get(store.app).error, store.SIGN_OUT_OWED);
  assert.match(store.SIGN_OUT_OWED, /la session y reste ouverte : à votre prochaine connexion, fermez-la/);
  assert.deepEqual(store.owedSignOuts(), []);
});
