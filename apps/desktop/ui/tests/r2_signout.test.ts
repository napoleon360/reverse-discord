import assert from "node:assert/strict";
import { mock, test } from "node:test";
import { get } from "svelte/store";
import { enter, openVoiceRig, requests, turns } from "./support/voiceRig.ts";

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

test("a server that takes the call and never answers keeps nobody on the screen they leave, and what it says later changes nothing", async () => {
  for (const step of ["logout", "refresh"]) {
    await signedIn();
    const gate = Promise.withResolvers<void>();
    const calls = serverWith({ access: "none", next: "t2" }, gate.promise);
    const prompt = globalThis.fetch;
    globalThis.fetch = (async (url: string, init: RequestInit) => {
      const answer = await prompt(url, init);
      await (url.endsWith("/auth/logout") && step === "logout" ? gate.promise : undefined);
      return answer;
    }) as typeof fetch;
    const leaving = store.signOut();
    await turns(3);
    assert.notEqual(get(store.app).user, null);
    mock.timers.tick(api.FAREWELL_MS);
    await leaving;
    nothingKept();
    assert.equal(get(store.app).error, store.SIGN_OUT_OWED);
    const heard = calls.length;
    api.configure({ token: "another", refresh: "r9" });
    gate.resolve();
    await turns();
    assert.equal(api.getToken(), "another", step);
    assert.equal(calls.length, heard, step);
    store.dropSession(null);
  }
});

test("a tab never takes the token that another tab keeps for another person, and leaves that token where it is", async () => {
  await signedIn();
  localStorage.setItem("rcord.token", "of-bob");
  localStorage.setItem("rcord.activeAccount", "2");
  const calls = serverWith({ access: "t", next: "t2" });
  assert.equal(await api.refreshSession(), "renewed");
  assert.deepEqual(calls, [{ step: "refresh", bearer: null, body: { refresh_token: "r1", user_id: "1" } }]);
  assert.equal(api.getToken(), "t2");
  assert.equal(localStorage.getItem("rcord.token"), "of-bob");
  localStorage.setItem("rcord.token", "t3");
  localStorage.setItem("rcord.activeAccount", "1");
  assert.equal(await api.refreshSession(), "renewed");
  assert.deepEqual([api.getToken(), calls.length], ["t3", 1]);
  store.dropSession(null);
});

test("adding an account from a voice room leaves the room first", async () => {
  globalThis.fetch = answered;
  await enter(store, "70");
  requests.length = 0;
  const accounts = await import("../src/lib/accounts.ts");
  assert.equal(await accounts.addAccount(), null);
  assert.deepEqual(requests.map(({ path }) => path.replace(/^.*\/api\/v1/, "")).filter((path) => path.startsWith("/voice/")), ["/voice/leave"]);
  assert.equal(get(store.app).user, null);
  requests.length = 0;
  await store.startSession("t", alice);
  await turns();
  assert.equal(await accounts.addAccount(), null);
  assert.deepEqual(requests.filter(({ path }) => path.includes("/voice/leave")), []);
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

test("unsent files that a mute server never lets go hold nobody more than five seconds, and the session is still asked to close", async () => {
  const mute = new Promise<void>(() => undefined);
  const { rcordVoice } = globalThis as unknown as { rcordVoice: { abandon?: () => Promise<void> } };
  const leaveWith = async (abandoned: Promise<void>, answer: Promise<void>): Promise<{ calls: Call[]; leaving: Promise<void>; dropped: () => number }> => {
    let dropped = 0;
    rcordVoice.abandon = () => {
      dropped += 1;
      return abandoned;
    };
    globalThis.fetch = answered;
    await signedIn();
    localStorage.setItem("rcord.transfers.v1:1", JSON.stringify([{ id: "900", place: "5", guildId: null }]));
    const calls = serverWith({ access: answer === mute ? "none" : "t", next: "t2" }, answer);
    const leaving = store.signOut();
    await turns();
    return { calls, leaving, dropped: () => dropped };
  };

  const held = await leaveWith(mute, mute);
  assert.deepEqual([held.dropped(), held.calls.length], [1, 0], "the files first");
  mock.timers.tick(api.TIDYING_MS);
  await turns();
  assert.equal(held.calls[0]?.step, "logout");
  mock.timers.tick(api.FAREWELL_MS - api.TIDYING_MS);
  await held.leaving;
  nothingKept();
  assert.equal(get(store.app).error, store.SIGN_OUT_OWED);
  assert.equal(localStorage.getItem("rcord.transfers.v1:1"), null);

  const prompt = await leaveWith(Promise.resolve(), Promise.resolve());
  await prompt.leaving;
  assert.deepEqual([prompt.dropped(), prompt.calls.map(({ step }) => step)], [1, ["logout"]]);
  nothingKept();
  assert.equal(get(store.app).error, null);
  delete rcordVoice.abandon;
});
