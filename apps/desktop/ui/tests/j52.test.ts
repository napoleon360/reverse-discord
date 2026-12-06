import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import {
  ACTION_MAX_BYTES,
  BRIDGE_VERSION as SDK_VERSION,
  BridgeError,
  EmbeddedApp,
  TOKEN_PARAM,
  TOKEN_PATTERN,
  tokenFromFragment,
} from "../../../../sdk/embedded-app/src/index.ts";
import type { BridgeMessageEvent, BridgeWindow } from "../../../../sdk/embedded-app/src/index.ts";
import { activityIdsIn, activityLinkOf, activityLinkOnly } from "../src/lib/activityState.ts";
import {
  BRIDGE_ACTION_MAX_BYTES,
  BRIDGE_MESSAGE_MAX_BYTES,
  BRIDGE_RATE_LIMIT,
  BRIDGE_RATE_WINDOW_MS,
  BRIDGE_TOKEN_BYTES,
  BRIDGE_TOKEN_PARAM,
  BRIDGE_TOKEN_PATTERN,
  BRIDGE_VERSION,
  BridgeGate,
  BridgeHost,
  BridgeRefusal,
  FORBIDDEN_SANDBOX_FLAGS,
  FRAME_ALLOW,
  FRAME_REFERRER_POLICY,
  FRAME_SANDBOX,
  approvedEntry,
  buildContext,
  createBridgeToken,
  frameUrl,
  publicAddress,
  parseBridgeRequest,
  sandboxIsStrict,
  tokensMatch,
} from "../src/lib/embeddedBridge.ts";
import type { BridgeHandlers, CatalogEntry } from "../src/lib/embeddedBridge.ts";
import { plainExcerpt } from "../src/lib/markdown.ts";

const TOKEN = "ab".repeat(32);
const OTHER = "cd".repeat(32);
const APP: CatalogEntry = {
  activity_id: "app:42",
  name: "Quiz",
  kind: "application",
  launch: "session",
  min_players: 1,
  max_players: 4,
  application_id: "42",
  entry_url: "https://jeux.exemple.org/quiz/",
  origin: "https://jeux.exemple.org",
};
const WHITEBOARD: CatalogEntry = {
  activity_id: "rcord:whiteboard",
  name: "Tableau blanc",
  kind: "collaborative",
  launch: "session",
  min_players: 1,
  max_players: 25,
};

function component(name: string): string {
  return readFileSync(new URL(`../src/components/${name}`, import.meta.url), "utf8");
}

function request(extra: Record<string, unknown>): Record<string, unknown> {
  return { rcord: BRIDGE_VERSION, token: TOKEN, id: 1, type: "getContext", ...extra };
}

test("the frame sandbox never grants the same origin, top navigation or escaping popups", () => {
  assert.equal(FRAME_SANDBOX, "allow-scripts allow-forms allow-pointer-lock");
  assert.equal(FRAME_ALLOW, "autoplay");
  assert.equal(FRAME_REFERRER_POLICY, "no-referrer");
  assert.ok(sandboxIsStrict(FRAME_SANDBOX));
  for (const flag of FORBIDDEN_SANDBOX_FLAGS) {
    assert.equal(sandboxIsStrict(`${FRAME_SANDBOX} ${flag}`), false, flag);
    assert.equal(FRAME_SANDBOX.includes(flag), false, flag);
  }
  assert.equal(sandboxIsStrict("allow-scripts allow-forms"), false);
  for (const flag of ["allow-same-origin", "allow-top-navigation", "allow-popups-to-escape-sandbox"]) {
    assert.ok((FORBIDDEN_SANDBOX_FLAGS as readonly string[]).includes(flag), flag);
  }
});

test("the only third-party iframe takes its attributes from the strict constants", () => {
  const frame = component("EmbeddedActivityFrame.svelte");
  assert.equal(frame.split("<iframe").length - 1, 1);
  assert.ok(frame.includes("sandbox={FRAME_SANDBOX}"));
  assert.ok(frame.includes("allow={FRAME_ALLOW}"));
  assert.ok(frame.includes("referrerpolicy={FRAME_REFERRER_POLICY}"));
  assert.ok(/title=\{`Application \$\{name\}`\}/.test(frame));
  for (const forbidden of ["allow-same-origin", "allow-top-navigation", "allow-popups", "srcdoc", "{@html"]) {
    assert.equal(frame.includes(forbidden), false, forbidden);
  }
  assert.equal(/event\.origin/.test(frame), false, "the opaque origin is never compared");
  for (const other of ["ActivityStageShell.svelte", "ActivityLauncherModal.svelte", "ActivityInviteCard.svelte"]) {
    assert.equal(component(other).includes("<iframe"), false, other);
  }
});

test("a bridge token is 256 random bits carried by the fragment only", () => {
  let asked = 0;
  const token = createBridgeToken((bytes) => {
    asked = bytes.length;
    return bytes.fill(0xa5);
  });
  assert.equal(asked, 32);
  assert.equal(BRIDGE_TOKEN_BYTES, 32);
  assert.equal(token, "a5".repeat(32));
  const first = createBridgeToken();
  const second = createBridgeToken();
  assert.match(first, BRIDGE_TOKEN_PATTERN);
  assert.notEqual(first, second);
  const entry = approvedEntry([APP], "app:42");
  assert.ok(entry !== null);
  const address = frameUrl(entry, first);
  assert.ok(address !== null);
  const url = new URL(address);
  assert.equal(url.search, "");
  assert.equal(url.hash, `#${BRIDGE_TOKEN_PARAM}=${first}`);
  assert.equal(`${url.origin}${url.pathname}`, "https://jeux.exemple.org/quiz/");
  assert.equal(frameUrl(entry, "short"), null);
  assert.equal(frameUrl(entry, first.toUpperCase()), null);
  assert.equal(frameUrl({ url: "https://jeux.exemple.org/quiz/#x", origin: "https://jeux.exemple.org" }, first), null);
  assert.equal(frameUrl({ url: "https://ailleurs.exemple.org/", origin: "https://jeux.exemple.org" }, first), null);
});

test("an application is refused before any mount unless the catalog approves its exact https origin", () => {
  assert.deepEqual(approvedEntry([WHITEBOARD, APP], "app:42"), { url: APP.entry_url, origin: APP.origin });
  assert.equal(approvedEntry([WHITEBOARD], "app:42"), null);
  assert.equal(approvedEntry([], "app:42"), null);
  assert.equal(approvedEntry([WHITEBOARD, APP], "rcord:whiteboard"), null);
  assert.equal(approvedEntry([{ ...APP, activity_id: "app:43" }], "app:42"), null);
  const refused: Array<Partial<CatalogEntry>> = [
    { entry_url: null },
    { origin: null },
    { kind: "game" },
    { entry_url: "http://jeux.exemple.org/quiz/" },
    { entry_url: "https://jeux.exemple.org/quiz/", origin: "https://autre.exemple.org" },
    { entry_url: "https://user:pass@jeux.exemple.org/quiz/" },
    { entry_url: "https://jeux.exemple.org:8443/quiz/", origin: "https://jeux.exemple.org:8443" },
    { entry_url: "https://jeux.exemple.org/quiz/#jeton" },
    { entry_url: "https://127.0.0.1/quiz/", origin: "https://127.0.0.1" },
    { entry_url: "https://localhost/quiz/", origin: "https://localhost" },
    { entry_url: "javascript:alert(1)" },
  ];
  for (const change of refused) {
    assert.equal(approvedEntry([{ ...APP, ...change }], "app:42"), null, JSON.stringify(change));
  }
});

test("every incoming message must come from the frame window and carry the exact token", () => {
  const gate = new BridgeGate(TOKEN);
  const frame = { name: "frame" };
  const stranger = { name: "stranger" };
  assert.deepEqual(gate.admit({ source: frame, data: request({}) }, frame, 0), { id: 1, type: "getContext", payload: undefined });
  assert.equal(gate.admit({ source: stranger, data: request({}) }, frame, 1), null);
  assert.equal(gate.admit({ source: null, data: request({}) }, frame, 2), null);
  assert.equal(gate.admit({ source: frame, data: request({}) }, null, 3), null);
  assert.equal(gate.admit({ source: undefined, data: request({}) }, undefined, 4), null);
  const { token: _removed, ...tokenless } = request({});
  assert.equal(gate.admit({ source: frame, data: tokenless }, frame, 5), null);
  const wrong = [OTHER, `${TOKEN.slice(0, 63)}c`, TOKEN.slice(0, 63), `${TOKEN}a`, TOKEN.toUpperCase(), "", 42, null, [TOKEN], { token: TOKEN }];
  for (const token of wrong) {
    assert.equal(gate.admit({ source: frame, data: request({ token }) }, frame, 6), null, JSON.stringify(token));
  }
  for (const data of [null, undefined, "ready", 7, [request({})]]) {
    assert.equal(gate.admit({ source: frame, data }, frame, 7), null);
  }
  assert.ok(gate.admit({ source: frame, data: request({ id: 2 }) }, frame, 8) !== null);
  assert.throws(() => new BridgeGate("not-a-token"));
  assert.equal(tokensMatch(TOKEN, TOKEN), true);
  assert.equal(tokensMatch(TOKEN, "short"), false);
});

test("a message with an invalid shape is dropped even with the right source and token", () => {
  const valid: Array<Record<string, unknown>> = [
    { type: "ready" },
    { type: "getContext" },
    { type: "requestLeave" },
    { type: "authorize" },
    { type: "setReady", payload: { ready: true } },
    { type: "sendAction", payload: { move: "e4" } },
    { type: "sendAction", payload: null },
  ];
  for (const extra of valid) {
    assert.ok(parseBridgeRequest(request(extra)) !== null, JSON.stringify(extra));
  }
  const invalid: Array<Record<string, unknown>> = [
    { rcord: 2 },
    { rcord: "1" },
    { id: 0 },
    { id: -1 },
    { id: 1.5 },
    { id: "1" },
    { type: "eval" },
    { type: "response" },
    { type: 3 },
    { type: "ready", payload: {} },
    { type: "getContext", extra: true },
    { type: "setReady" },
    { type: "setReady", payload: { ready: "yes" } },
    { type: "setReady", payload: { ready: true, also: 1 } },
    { type: "sendAction" },
    { type: "sendAction", payload: "x".repeat(BRIDGE_ACTION_MAX_BYTES) },
  ];
  for (const extra of invalid) {
    assert.equal(parseBridgeRequest(request(extra)), null, JSON.stringify(extra).slice(0, 80));
  }
  assert.ok(parseBridgeRequest(request({ type: "sendAction", payload: "x".repeat(BRIDGE_ACTION_MAX_BYTES - 2) })) !== null);
  const gate = new BridgeGate(TOKEN);
  const frame = {};
  assert.equal(gate.admit({ source: frame, data: request({ type: "eval" }) }, frame, 0), null);
  assert.equal(gate.admit({ source: frame, data: request({ filler: "y".repeat(BRIDGE_MESSAGE_MAX_BYTES) }) }, frame, 0), null);
  const loop: Record<string, unknown> = request({ type: "sendAction" });
  loop.payload = loop;
  assert.equal(gate.admit({ source: frame, data: loop }, frame, 0), null);
  assert.equal(gate.dropped, 3);
});

test("the host drops what exceeds its rate limit and recovers on the next window", () => {
  const gate = new BridgeGate(TOKEN);
  const frame = {};
  let admitted = 0;
  for (let index = 0; index < BRIDGE_RATE_LIMIT + 25; index += 1) {
    if (gate.admit({ source: frame, data: request({ id: index + 1 }) }, frame, 10) !== null) {
      admitted += 1;
    }
  }
  assert.equal(admitted, BRIDGE_RATE_LIMIT);
  assert.equal(gate.dropped, 25);
  assert.equal(gate.admit({ source: frame, data: request({}) }, frame, 10 + BRIDGE_RATE_WINDOW_MS - 1), null);
  assert.ok(gate.admit({ source: frame, data: request({}) }, frame, 10 + BRIDGE_RATE_WINDOW_MS) !== null);
  const quiet = new BridgeGate(TOKEN, 2, 1000);
  for (let index = 0; index < 50; index += 1) {
    quiet.admit({ source: frame, data: request({ token: OTHER }) }, frame, 0);
  }
  assert.ok(quiet.admit({ source: frame, data: request({}) }, frame, 0) !== null, "forged traffic does not spend the budget");
});

test("the context names the session and its people and nothing of the account", () => {
  const secrets = {
    token: "rcord-user-token",
    refresh_token: "refresh-secret",
    email: "a@exemple.org",
    e2ee_private_key: "private-key-material",
    cookie: "session-cookie",
  };
  const context = buildContext({
    session: {
      session_id: "900",
      activity_id: "app:42",
      host_id: "1",
      state: "lobby",
      participants: [
        { user_id: "1", role: "player", ready: true, connected: true },
        { user_id: "2", role: "spectator" },
      ],
      max_players: 4,
      settings: { rounds: 3 },
      shared_state: { board: [1, 2] },
      ...secrets,
    } as never,
    selfId: "2",
    user: (id) => ({ id, username: `user${id}`, display_name: id === "1" ? "Alice" : null, avatar_url: null, ...secrets }) as never,
    channel: { id: "30", name: "général", kind: "text", guild_id: "20", guild_name: "Atelier", ...secrets } as never,
    locale: "fr",
    theme: "dark",
    layout: "focused",
  });
  assert.ok(context !== null);
  assert.deepEqual(Object.keys(context).sort(), [
    "activity_id",
    "channel",
    "layout",
    "locale",
    "max_players",
    "participants",
    "session_id",
    "settings",
    "shared_state",
    "state",
    "theme",
    "user",
    "version",
  ]);
  assert.deepEqual(context.user, {
    id: "2",
    username: "user2",
    display_name: null,
    avatar_url: null,
    role: "spectator",
    ready: false,
    connected: false,
    host: false,
  });
  assert.deepEqual(context.channel, { id: "30", name: "général", kind: "text", guild_id: "20", guild_name: "Atelier" });
  const flat = JSON.stringify(context);
  for (const secret of Object.values(secrets)) {
    assert.equal(flat.includes(secret), false, secret);
  }
  assert.equal(/token|cookie|e2ee|email/.test(flat), false);
  assert.equal(
    buildContext({
      session: { session_id: "900", activity_id: "app:42", host_id: "1", state: "lobby", participants: [], max_players: 4 },
      selfId: "2",
      user: () => null,
      channel: { id: "30", name: "g", kind: "text", guild_id: null, guild_name: null },
      locale: "fr",
      theme: "dark",
      layout: "pip",
    }),
    null,
  );
});

type Listener = (event: BridgeMessageEvent) => void;

function pair(handlers: Partial<BridgeHandlers> = {}, hash = `#${BRIDGE_TOKEN_PARAM}=${TOKEN}`) {
  const listeners = new Set<Listener>();
  const frameWindow = { name: "frame.contentWindow" };
  const delivered: Array<Record<string, unknown>> = [];
  const calls = { actions: [] as unknown[], ready: [] as boolean[], left: 0, cleared: "" };
  let host: BridgeHost;
  const parent = {
    postMessage(message: unknown): void {
      host.receive({ source: frameWindow, data: structuredClone(message) }, frameWindow, clock.now);
    },
  };
  const clock = { now: 0 };
  host = new BridgeHost(
    TOKEN,
    (message) => {
      delivered.push(message);
      for (const listener of [...listeners]) {
        listener({ source: parent, data: structuredClone(message) });
      }
    },
    {
      context: () => ({ session_id: "900", user: { id: "2" }, participants: [] }),
      action: (payload) => {
        calls.actions.push(payload);
        return true;
      },
      setReady: async (ready) => {
        calls.ready.push(ready);
      },
      leave: () => {
        calls.left += 1;
      },
      authorize: async () => ({ code: "c0de".repeat(16), expires_in: 60 }),
      ...handlers,
    },
  );
  const child: BridgeWindow = {
    parent,
    location: { hash, pathname: "/quiz/", search: "" },
    history: {
      replaceState: (_data, _unused, url) => {
        calls.cleared = url ?? "";
      },
    },
    addEventListener: (_type, listener) => listeners.add(listener),
    removeEventListener: (_type, listener) => listeners.delete(listener),
    setTimeout: (handler, timeout) => setTimeout(handler, timeout),
    clearTimeout: (handle) => clearTimeout(handle),
  };
  return { host, child, parent, frameWindow, delivered, calls, listeners, clock };
}

test("the real sdk and the host bridge agree on the protocol end to end", async () => {
  assert.equal(SDK_VERSION, BRIDGE_VERSION);
  assert.equal(TOKEN_PARAM, BRIDGE_TOKEN_PARAM);
  assert.equal(TOKEN_PATTERN.source, BRIDGE_TOKEN_PATTERN.source);
  assert.equal(ACTION_MAX_BYTES, BRIDGE_ACTION_MAX_BYTES);
  const entry = approvedEntry([APP], "app:42");
  assert.ok(entry !== null);
  assert.equal(tokenFromFragment(new URL(frameUrl(entry, TOKEN) ?? "").hash), TOKEN);

  const { host, child, calls, delivered } = pair();
  const app = new EmbeddedApp({ window: child, timeoutMs: 500 });
  assert.equal(calls.cleared, "/quiz/");
  assert.equal(host.ready, false);
  assert.equal(host.emit("action", { seq: 1 }), false);
  const context = await app.ready();
  assert.equal(context.session_id, "900");
  assert.equal(host.ready, true);
  assert.equal((await app.getContext()).session_id, "900");
  await app.sendAction({ move: "e4" });
  assert.deepEqual(calls.actions, [{ move: "e4" }]);
  await app.setReady(true);
  await app.setReady(false);
  assert.deepEqual(calls.ready, [true, false]);
  assert.deepEqual(await app.authorize(), { code: "c0de".repeat(16), expires_in: 60 });
  const seen: string[] = [];
  app.onEvent((event) => seen.push(event.type));
  assert.equal(host.emit("action", { user_id: "1", seq: 2, payload: { move: "e5" } }), true);
  assert.equal(host.emit("state", { user_id: "1", seq: 3, set: {}, unset: [] }), true);
  assert.equal(host.emit("rejected", { reason: "rate_limited" }), true);
  assert.deepEqual(seen, ["action", "state", "rejected"]);
  await app.requestLeave();
  assert.equal(calls.left, 1);
  for (const message of delivered) {
    assert.equal("token" in message, false, "the host never echoes the token");
    assert.equal(JSON.stringify(message).includes(TOKEN), false);
  }
  app.close();
});

test("the host answers nothing to a frame without the token, a wrong token or another window", async () => {
  const { host, child, frameWindow, delivered, parent } = pair({}, "#autre=1");
  assert.throws(() => new EmbeddedApp({ window: child }), (error: unknown) => error instanceof BridgeError && error.code === "missing_token");
  parent.postMessage({ rcord: BRIDGE_VERSION, id: 1, type: "ready" });
  parent.postMessage({ rcord: BRIDGE_VERSION, token: OTHER, id: 2, type: "ready" });
  assert.equal(host.receive({ source: { name: "popup" }, data: request({ type: "ready" }) }, frameWindow, 0), false);
  assert.equal(host.receive({ source: frameWindow, data: request({ type: "ready" }) }, null, 0), false);
  assert.equal(delivered.length, 0);
  assert.equal(host.ready, false);
  assert.equal(host.gate.dropped, 2);
  assert.equal(host.emit("context", { session_id: "900" }), false);

  const wrong = pair({}, `#${BRIDGE_TOKEN_PARAM}=${OTHER}`);
  const app = new EmbeddedApp({ window: wrong.child, timeoutMs: 40 });
  await assert.rejects(app.ready(), (error: unknown) => error instanceof BridgeError && error.code === "timeout");
  assert.equal(wrong.delivered.length, 0);
  assert.equal(wrong.host.ready, false);
  app.close();
});

test("a reloaded frame must greet again and never receives a late answer", async () => {
  let release: (value: { code: string; expires_in: number }) => void = () => undefined;
  const slow = new Promise<{ code: string; expires_in: number }>((resolve) => {
    release = resolve;
  });
  const { host, child, delivered } = pair({ authorize: () => slow });
  const app = new EmbeddedApp({ window: child, timeoutMs: 60 });
  await app.ready();
  const pending = app.authorize();
  host.reset();
  assert.equal(host.ready, false);
  assert.equal(host.emit("action", { seq: 9 }), false);
  release({ code: "c0de".repeat(16), expires_in: 60 });
  await assert.rejects(pending, (error: unknown) => error instanceof BridgeError && error.code === "timeout");
  assert.equal(JSON.stringify(delivered).includes("c0de"), false);
  await assert.rejects(app.getContext(), (error: unknown) => error instanceof BridgeError && error.code === "not_ready");
  await app.ready();
  assert.equal(host.ready, true);
  app.close();
});

test("handler refusals reach the app as coded errors", async () => {
  const { child } = pair({
    action: () => false,
    setReady: async () => {
      throw new BridgeRefusal("refused", "full");
    },
    authorize: async () => {
      throw new Error("boom");
    },
    context: () => null,
  });
  const app = new EmbeddedApp({ window: child, timeoutMs: 200 });
  await assert.rejects(app.ready(), (error: unknown) => error instanceof BridgeError && error.code === "unavailable");
  const open = pair({
    action: () => false,
    setReady: async () => {
      throw new BridgeRefusal("refused", "full");
    },
    authorize: async () => {
      throw new Error("boom");
    },
  });
  const second = new EmbeddedApp({ window: open.child, timeoutMs: 200 });
  await second.ready();
  await assert.rejects(second.sendAction({}), (error: unknown) => error instanceof BridgeError && error.code === "unavailable");
  await assert.rejects(second.setReady(), (error: unknown) => error instanceof BridgeError && error.message === "full");
  await assert.rejects(second.authorize(), (error: unknown) => error instanceof BridgeError && error.code === "refused");
  app.close();
  second.close();
});

test("an invitation link is recognised in a message and named in previews", () => {
  assert.deepEqual(activityIdsIn("rcord://activity/123071902611673088"), ["123071902611673088"]);
  assert.deepEqual(activityIdsIn("venez rcord://activity/12 puis rcord://activity/12, rcord://activity/13."), ["12", "13"]);
  assert.deepEqual(activityIdsIn("`rcord://activity/12` ||rcord://activity/13|| ```\nrcord://activity/14\n```"), []);
  assert.deepEqual(activityIdsIn("rcord://activity/1 rcord://activity/2 rcord://activity/3 rcord://activity/4"), ["1", "2", "3"]);
  assert.deepEqual(activityIdsIn("rcord://activity/abc rcord://invite/12 https://exemple.org/activity/12"), []);
  assert.deepEqual(activityIdsIn("rcord://activity/12/extra rcord://activity/12x"), []);
  assert.equal(activityLinkOnly(" rcord://activity/12\n"), true);
  assert.equal(activityLinkOnly("rcord://activity/12 venez"), false);
  assert.equal(activityLinkOf("rcord://activity/12"), "12");
  assert.equal(activityLinkOf("rcord://activity/"), null);
  assert.equal(plainExcerpt("rcord://activity/123071902611673088"), "Invitation à une activité");
});

test("an avatar address handed to the application is absolute, because the frame resolves against its own origin", () => {
  assert.equal(
    publicAddress("/api/v1/avatars/7_00ff00ff00ff00ff", "https://rcord.exemple.org"),
    "https://rcord.exemple.org/api/v1/avatars/7_00ff00ff00ff00ff",
  );
  assert.equal(
    publicAddress("https://rcord.exemple.org/api/v1/avatars/7_ab", "https://ailleurs.exemple.org"),
    "https://rcord.exemple.org/api/v1/avatars/7_ab",
  );
  assert.equal(publicAddress(null, "https://rcord.exemple.org"), null);
  assert.equal(publicAddress("", "https://rcord.exemple.org"), null);
  assert.equal(publicAddress("javascript:alert(1)", "https://rcord.exemple.org"), null);
  assert.equal(publicAddress("data:image/png;base64,AAAA", "https://rcord.exemple.org"), null);
  assert.equal(publicAddress("/api/v1/avatars/7_ab", "pas une origine"), null);
});
