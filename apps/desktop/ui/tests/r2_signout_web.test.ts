import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { mock, test } from "node:test";
import { get } from "svelte/store";
import { openVoiceRig, turns } from "./support/voiceRig.ts";

const ORIGIN = "https://example.org";
const page = Object.assign(new EventTarget(), {
  location: { origin: ORIGIN, protocol: "https:", hostname: "example.org", host: "example.org", pathname: "/", search: "", hash: "", reload: () => undefined },
  history: { state: null, replaceState: () => undefined, pushState: () => undefined },
});
Object.defineProperty(globalThis, "window", { configurable: true, value: page });

const { store } = await openVoiceRig();
const api = await import("../src/lib/api.ts");
const { SIGN_OUT_RETRY_MS } = await import("../src/lib/signOuts.ts");

const alice = { id: "1", username: "alice" } as never;
const bob = { id: "2", username: "bob" } as never;
const answered = globalThis.fetch;
const calls: string[] = [];
let reachable = true;

globalThis.fetch = (async (url: string, init: { headers?: Record<string, string>; body?: string } = {}) => {
  const step = /\/auth\/(logout|refresh)$/.exec(url)?.[1];
  if (step === undefined) {
    return answered(url, init);
  }
  if (!reachable) {
    throw new TypeError("unreachable");
  }
  if (step === "refresh") {
    const { user_id: owner } = JSON.parse(init.body ?? "{}") as { user_id: string };
    calls.push(`refresh ${owner}`);
    return new Response(JSON.stringify({ token: `of-${owner}`, user: { id: owner } }), { headers: { "content-type": "application/json" } });
  }
  calls.push(`logout ${init.headers?.authorization}`);
  return new Response("ok");
}) as typeof fetch;

async function leaveUnheard(): Promise<void> {
  api.configure({ token: "t" });
  await store.startSession("t", alice);
  await turns();
  reachable = false;
  calls.length = 0;
  await store.signOut();
  await turns();
  assert.equal(get(store.app).user, null);
  assert.equal(get(store.app).error, store.SIGN_OUT_OWED);
  assert.equal(localStorage.getItem("rcord.signOuts"), "1");
}

async function later(): Promise<void> {
  mock.timers.tick(SIGN_OUT_RETRY_MS);
  await turns();
}

test("a browser is served by its own server here, and what finishes a sign-out is there before the network goes", () => {
  assert.equal(api.SERVED_ORIGIN, ORIGIN);
  assert.match(readFileSync(new URL("../src/lib/store.ts", import.meta.url), "utf8"), /^import \{ settleSignOuts \} from "\.\/signOuts";$/m);
});

test("a sign-out the server did not hear is finished as soon as it answers, and nothing asks again", async () => {
  await leaveUnheard();
  await later();
  assert.deepEqual(store.owedSignOuts(), ["1"]);
  reachable = true;
  await later();
  assert.deepEqual(calls, ["refresh 1", "logout Bearer of-1"]);
  assert.equal(localStorage.getItem("rcord.signOuts"), null);
  assert.equal(get(store.app).error, null);
  await later();
  assert.equal(calls.length, 2);
});

test("the same person signing in again keeps their new session", async () => {
  await leaveUnheard();
  reachable = true;
  api.configure({ token: "new" });
  await later();
  assert.deepEqual(calls, []);
  await store.startSession("new", alice);
  await later();
  assert.deepEqual(calls, []);
  assert.deepEqual(store.owedSignOuts(), []);
  store.dropSession(null);
});

test("another person signing in does not keep the first session open", async () => {
  await leaveUnheard();
  reachable = true;
  api.configure({ token: "new" });
  await store.startSession("new", bob);
  page.dispatchEvent(new Event("online"));
  await turns();
  assert.deepEqual(calls, ["refresh 1", "logout Bearer of-1"]);
  assert.equal(get(store.app).user?.id, "2");
  assert.equal(api.getToken(), "new");
  assert.deepEqual(store.owedSignOuts(), []);
});
