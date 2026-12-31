import assert from "node:assert/strict";
import { mock, test } from "node:test";
import { get } from "svelte/store";
import { FakeStorage } from "./support/dom.ts";
import { hookModules } from "./support/modules.ts";
import { Coffer, HOME, Instance, Power, WORK } from "./support/vaultRig.ts";
import type { Seat } from "./support/vaultRig.ts";

const ALICE: Seat = { server: HOME, id: "1" };
const BOB: Seat = { server: HOME, id: "2" };
const TWIN: Seat = { server: WORK, id: "1" };
const nameOf = ({ server, id }: Seat): string => `${server} ${id}`;

type Answer = { status: number; body: string };
type Door = (path: string, bearer: string | null, sent: Record<string, unknown>) => Answer | null;

const page = new FakeStorage();
const coffer = new Coffer();
const bridge = coffer.bridge(new Power());
const instance = new Instance();
let door: Door = () => null;
const living = new Set<string>();

const define = (name: string, value: unknown): void => {
  Object.defineProperty(globalThis, name, { configurable: true, writable: true, value });
};

const COMMANDS: Record<string, (sent: Record<string, never>) => unknown> = {
  vault_state: () => bridge.state(),
  vault_read: ({ server, account }) => bridge.read(server, account),
  vault_adopt: ({ server, account, token }) => bridge.adopt(server, account, token),
  vault_store: ({ server, account, token, turn }) => bridge.store(server, account, token, turn),
  vault_erase: ({ server, account }) => bridge.erase(server, account),
};

class Socket {
  static readonly OPEN = 1;
  readonly readyState = 1;
  onclose: (() => void) | null = null;
  send(): void {
    return;
  }
  close(): void {
    this.onclose = null;
  }
}

const told = (status: number, body: unknown): Answer => ({ status, body: JSON.stringify(body) });
const seatOf = (url: string, id: string): Seat => ({ server: url.startsWith(WORK) ? WORK : HOME, id });

function answer(url: string, path: string, bearer: string | null, sent: Record<string, unknown>): Answer {
  const early = door(path, bearer, sent);
  if (early !== null) {
    return early;
  }
  if (path === "/auth/refresh") {
    const granted = instance.present(seatOf(url, String(sent.user_id)), String(sent.refresh_token));
    if (typeof granted === "string") {
      return told(403, { code: 40067, message: "refresh token invalid, expired or already used" });
    }
    living.add(granted.token);
    return told(200, { ...granted, user: { id: String(sent.user_id), username: "essai" }, expires_at: Date.now() / 1000 + 3600 });
  }
  if (path === "/instance") {
    return told(200, { registration_mode: "open" });
  }
  if (bearer === null || !living.has(bearer)) {
    return told(401, { code: 40001, message: "unauthorized" });
  }
  if (path === "/auth/logout") {
    living.delete(bearer);
  }
  return told(200, path === "/users/me" ? { id: bearer.split(" ")[1], username: "essai" } : path.startsWith("/users/me/") ? {} : []);
}

hookModules();
define("localStorage", page);
define("sessionStorage", new FakeStorage());
define("WebSocket", Socket);
define("window", Object.assign(new EventTarget(), { __TAURI_INTERNALS__: { invoke: async (command: string, sent: Record<string, never>) => COMMANDS[command]?.(sent) ?? null }, location: { origin: "http://tauri.localhost", protocol: "http:", pathname: "/", hash: "", search: "" }, history: { replaceState: () => undefined, state: null } }));
define("document", Object.assign(new EventTarget(), { visibilityState: "visible", querySelector: () => null, documentElement: { style: {}, dataset: {} } }));
define("fetch", async (url: string, init: { headers?: Record<string, string>; body?: string } = {}) => {
  const path = url.split("/api/v1")[1] ?? "";
  const bearer = init.headers?.authorization?.slice(7) ?? null;
  const { status, body } = answer(url, path, bearer, init.body === undefined ? {} : JSON.parse(init.body));
  return new Response(body, { status, headers: { "content-type": "application/json" } });
});
mock.timers.enable({ apis: ["setTimeout", "setInterval"] });

const store = await import("../src/lib/store.ts");
const api = await import("../src/lib/api.ts");
const accounts = await import("../src/lib/accounts.ts");
const guilds = await import("../src/lib/guildActions.ts");
const actions = await import("../src/lib/accountActions.ts");
const gate = await import("../src/lib/vaultGate.ts");
const { RECORD_KEY } = await import("../src/lib/sessionVault.ts");
const vault = await gate.sessionVault();
assert.ok(vault);

const settled = async (): Promise<void> => {
  for (let turn = 0; turn < 12; turn += 1) {
    await new Promise((resolve) => setImmediate(resolve));
  }
};

function closeEverywhere(): void {
  living.clear();
  coffer.entries.forEach(({ token }) => instance.expire(token));
}

const inside = (seat: Seat): boolean => coffer.entries.has(nameOf(seat));

function listed(...seats: Seat[]): string {
  return JSON.stringify(seats.map(({ server, id }) => ({ server, id, username: `essai${id}`, display_name: null, avatar_url: null, refresh: null, saved_at: 1 })));
}

async function signedIn(...others: Seat[]): Promise<void> {
  store.dropSession(null, true);
  await settled();
  door = () => null;
  living.clear();
  coffer.entries.clear();
  coffer.mute = false;
  page.values.clear();
  for (const seat of others) {
    await vault?.arrive(seat.server, seat.id, instance.signIn(seat));
  }
  if (others.length > 0) {
    page.setItem("rcord.accounts", listed(ALICE, ...others));
  }
  page.setItem("rcord.looks", "1");
  page.setItem("rcord.baseUrl", HOME);
  api.configure({ baseUrl: HOME });
  await vault?.arrive(ALICE.server, ALICE.id, instance.signIn(ALICE));
  living.add("access 1");
  page.setItem("rcord.token", "access 1");
  page.setItem("rcord.activeAccount", ALICE.id);
  await store.restoreSession().catch(() => undefined);
  await settled();
  assert.equal(get(store.app).user?.id, ALICE.id);
  assert.ok([ALICE, ...others].every(inside));
}

test("signing out, with or without an answer of the server, takes out this account and no other", async () => {
  for (const reachable of [true, false]) {
    await signedIn(BOB, TWIN);
    door = (path) => (path === "/auth/logout" && !reachable ? { status: 503, body: "" } : null);
    await store.signOut();
    await settled();
    assert.equal(get(store.app).error, reachable ? null : store.SIGN_OUT_OWED);
    assert.deepEqual([inside(ALICE), inside(BOB), inside(TWIN)], [false, true, true]);
    assert.equal(page.getItem("rcord.refresh"), null);
  }
});

test("a session closed from another device, or by a new password, leaves the vault once the server says so", async () => {
  await signedIn(TWIN);
  closeEverywhere();
  await assert.rejects(api.me().catch((failure: unknown) => {
    assert.equal(store.sessionExpired(failure), true);
    throw failure;
  }));
  await settled();
  assert.equal(get(store.app).user, null);
  assert.deepEqual([inside(ALICE), inside(TWIN)], [false, true]);
});

test("the answer of a hotel portal or of a proxy signs nobody out and erases nothing", async () => {
  await signedIn();
  const refresh = (): Promise<string> => api.refreshSession();
  for (const [status, body] of [[401, "<html>Portail</html>"], [403, "<html>Interdit</html>"], [403, '{"code":40030,"message":"refused"}'], [502, ""]] as const) {
    door = () => ({ status, body });
    assert.equal(await refresh(), "unavailable", `${status}`);
    const failure = await api.me().catch((issue: unknown) => issue);
    assert.equal(store.sessionExpired(failure), false, `${status}`);
  }
  door = () => null;
  assert.equal(inside(ALICE), true);
  assert.equal(get(store.app).user?.id, ALICE.id);
  assert.equal(await refresh(), "renewed");
});

test("a server of before the refusal code is still believed when it closes a session", async () => {
  await signedIn();
  door = (path) => (path === "/auth/refresh" ? { status: 401, body: '{"code":40001,"message":"unauthorized"}' } : null);
  assert.equal(await api.refreshSession(), "refused");
  store.dropSession(store.SESSION_EXPIRED);
  await settled();
  assert.equal(inside(ALICE), false);
});

test("a session dropped without a refusal of the server keeps its entry", async () => {
  await signedIn();
  store.dropSession(store.SESSION_EXPIRED);
  await settled();
  assert.equal(inside(ALICE), true);
  store.dropSession(null);
  await settled();
});

test("deleting the account and leaving for another server take out the right entry", async () => {
  await signedIn(TWIN);
  assert.deepEqual(await actions.deleteOwnAccount("mot de passe"), { ok: true, value: [] });
  await settled();
  assert.deepEqual([inside(ALICE), inside(TWIN)], [false, true]);
  await signedIn(TWIN);
  assert.equal(await guilds.switchServer(WORK), null);
  await settled();
  assert.deepEqual([inside(ALICE), inside(TWIN)], [false, true]);
});

test("an account taken off the list leaves the vault, on this server and on another with the same number", async () => {
  await signedIn(BOB, TWIN);
  const saved = JSON.parse(page.getItem("rcord.accounts") ?? "[]");
  await accounts.forget(saved[2]);
  await settled();
  assert.deepEqual([inside(ALICE), inside(BOB), inside(TWIN)], [true, true, false]);
  await accounts.forget(saved[1]);
  await settled();
  assert.deepEqual([inside(ALICE), inside(BOB)], [true, false]);
});

test("a change of account in front of a silent vault, a proxy or a refusal tells them apart", async () => {
  await signedIn(BOB);
  const [, bob] = accounts.savedAccounts();
  coffer.mute = true;
  assert.match((await accounts.switchTo(bob)) ?? "", /coffre de Windows ne répond pas/);
  coffer.mute = false;
  door = (path) => (path === "/auth/refresh" ? { status: 403, body: "<html>" } : null);
  assert.match((await accounts.switchTo(bob)) ?? "", /Serveur injoignable/);
  assert.equal(inside(BOB), true);
  door = () => null;
  assert.equal(await accounts.switchTo(bob), null);
  await settled();
  assert.equal(get(store.app).user?.id, BOB.id);
  assert.deepEqual([inside(ALICE), inside(BOB)], [true, true]);
  const [alice] = accounts.savedAccounts();
  closeEverywhere();
  assert.match((await accounts.switchTo(alice)) ?? "", /a expiré sur cet appareil/);
  await settled();
  assert.equal(inside(ALICE), false);
});

test("a start in front of a silent vault says so, keeps the person and goes on when it answers", async () => {
  await signedIn();
  store.dropSession(store.SESSION_EXPIRED);
  await settled();
  living.clear();
  page.setItem("rcord.token", "access 1");
  coffer.mute = true;
  await store.restoreSession();
  await settled();
  assert.match(get(store.app).error ?? "", /coffre de Windows ne répond pas, mais rien n'a été effacé : nouvelle tentative/);
  assert.equal(get(store.app).token, "access 1");
  assert.deepEqual(JSON.parse(page.getItem(RECORD_KEY) ?? "{}").owed, []);
  coffer.mute = false;
  mock.timers.tick(2_000);
  await settled();
  assert.equal(get(store.app).user?.id, ALICE.id);
  assert.equal(inside(ALICE), true);
  assert.deepEqual(instance.thefts, []);
});

test("a server whose settings refuse the application is named, and the session waits for it", async () => {
  await signedIn(BOB);
  const reasons = [[40066, /La configuration de ce serveur refuse cette application/], [40030, /n'accepte plus que son adresse https/]] as const;
  for (const [code, reason] of reasons) {
    door = (path) => (path === "/auth/refresh" ? told(403, { code, message: "refused" }) : null);
    assert.equal(await api.refreshSession(), "unavailable");
    assert.match(api.renewalIssue()?.message ?? "", reason);
    const [, bob] = accounts.savedAccounts();
    assert.match((await accounts.switchTo(bob)) ?? "", reason);
    assert.deepEqual([inside(ALICE), inside(BOB)], [true, true]);
  }
  store.dropSession(store.SESSION_EXPIRED);
  await settled();
  living.clear();
  page.setItem("rcord.token", "access 1");
  await store.restoreSession();
  await settled();
  assert.match(get(store.app).error ?? "", /n'accepte plus que son adresse https.* : nouvelle tentative de connexion automatique/);
  door = () => null;
  mock.timers.tick(2_000);
  await settled();
  assert.equal(get(store.app).user?.id, ALICE.id, "the session comes back by itself once the server is corrected");
  assert.equal(api.renewalIssue(), null);
});
