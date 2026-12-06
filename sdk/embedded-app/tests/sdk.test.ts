import assert from "node:assert/strict";
import { test } from "node:test";
import {
  ACTION_MAX_BYTES,
  BRIDGE_VERSION,
  BridgeError,
  EmbeddedApp,
  TOKEN_PARAM,
  TOKEN_PATTERN,
  connect,
  encodedBytes,
  tokenFromFragment,
} from "../src/index.ts";
import type {
  ActivityContext,
  ActivityEvent,
  BridgeMessageEvent,
  BridgeRequest,
  BridgeTarget,
  BridgeWindow,
} from "../src/index.ts";

const TOKEN = "0123456789abcdef".repeat(4);

const CONTEXT: ActivityContext = {
  version: 1,
  session_id: "900",
  activity_id: "app:500",
  channel: { id: "50", name: "général", kind: "text", guild_id: "7", guild_name: "Jeux" },
  user: {
    id: "1",
    username: "alice",
    display_name: "Alice",
    avatar_url: null,
    role: "player",
    ready: false,
    connected: true,
    host: true,
  },
  participants: [],
  state: "lobby",
  max_players: 4,
  settings: {},
  shared_state: {},
  locale: "fr",
  theme: "dark",
  layout: "focused",
};

class FakeParent implements BridgeTarget {
  readonly sent: Array<{ message: BridgeRequest; targetOrigin: string }> = [];

  postMessage(message: unknown, targetOrigin: string): void {
    this.sent.push({ message: structuredClone(message) as BridgeRequest, targetOrigin });
  }
}

class FakeFrame implements BridgeWindow {
  readonly parent = new FakeParent();
  readonly location: BridgeWindow["location"];
  readonly replaced: string[] = [];
  readonly history = {
    replaceState: (_data: unknown, _unused: string, url?: string): void => {
      this.replaced.push(url ?? "");
    },
  };
  #listeners: Array<(event: BridgeMessageEvent) => void> = [];
  #timers = new Map<number, () => void>();
  #nextTimer = 1;

  constructor(hash: string, ancestor?: string) {
    this.location = {
      hash,
      pathname: "/play/",
      search: "?mode=duo",
      ancestorOrigins: ancestor ? [ancestor] : [],
    };
  }

  addEventListener(_type: "message", listener: (event: BridgeMessageEvent) => void): void {
    this.#listeners.push(listener);
  }

  removeEventListener(_type: "message", listener: (event: BridgeMessageEvent) => void): void {
    this.#listeners = this.#listeners.filter((known) => known !== listener);
  }

  setTimeout(handler: () => void, _timeout: number): unknown {
    const id = this.#nextTimer;
    this.#nextTimer += 1;
    this.#timers.set(id, handler);
    return id;
  }

  clearTimeout(handle: never): void {
    this.#timers.delete(handle as number);
  }

  get listening(): number {
    return this.#listeners.length;
  }

  get timers(): number {
    return this.#timers.size;
  }

  expire(): void {
    const due = [...this.#timers.values()];
    this.#timers.clear();
    for (const handler of due) {
      handler();
    }
  }

  deliver(data: unknown, source: unknown = this.parent): void {
    for (const listener of [...this.#listeners]) {
      listener({ source, data });
    }
  }

  last(): BridgeRequest {
    const entry = this.parent.sent.at(-1);
    assert.ok(entry, "a message was posted");
    return entry.message;
  }

  answer(result: unknown): void {
    this.deliver({ rcord: BRIDGE_VERSION, type: "response", id: this.last().id, ok: true, result });
  }

  refuse(code: string, message: string): void {
    this.deliver({
      rcord: BRIDGE_VERSION,
      type: "response",
      id: this.last().id,
      ok: false,
      error: { code, message },
    });
  }
}

function frame(ancestor?: string): FakeFrame {
  return new FakeFrame(`#${TOKEN_PARAM}=${TOKEN}`, ancestor);
}

test("the bridge token is read from the url fragment only when it is 256 bits of lowercase hexadecimal", () => {
  assert.equal(TOKEN.length, 64);
  assert.ok(TOKEN_PATTERN.test(TOKEN));
  assert.equal(tokenFromFragment(`#${TOKEN_PARAM}=${TOKEN}`), TOKEN);
  assert.equal(tokenFromFragment(`${TOKEN_PARAM}=${TOKEN}`), TOKEN);
  assert.equal(tokenFromFragment(`#lang=fr&${TOKEN_PARAM}=${TOKEN}&v=1`), TOKEN);
  for (const refused of [
    "",
    "#",
    `#${TOKEN}`,
    `#token=${TOKEN}`,
    `#${TOKEN_PARAM}=`,
    `#${TOKEN_PARAM}=${TOKEN.slice(1)}`,
    `#${TOKEN_PARAM}=${TOKEN}0`,
    `#${TOKEN_PARAM}=${TOKEN.toUpperCase()}`,
    `#${TOKEN_PARAM}=${"g".repeat(64)}`,
    `#x${TOKEN_PARAM}=${TOKEN}`,
    `?${TOKEN_PARAM}=${TOKEN}`,
  ]) {
    assert.equal(tokenFromFragment(refused), null, refused);
  }
});

test("without a token nothing is created, listened to or posted", () => {
  for (const hash of ["", "#", `#${TOKEN_PARAM}=abc`, `#${TOKEN_PARAM}=${TOKEN.toUpperCase()}`]) {
    const host = new FakeFrame(hash);
    assert.throws(
      () => new EmbeddedApp({ window: host }),
      (error: unknown) => error instanceof BridgeError && error.code === "missing_token",
      hash,
    );
    assert.equal(host.parent.sent.length, 0, hash);
    assert.equal(host.listening, 0, hash);
    assert.deepEqual(host.replaced, [], hash);
  }
  assert.throws(
    () => new EmbeddedApp({ window: undefined }),
    (error: unknown) => error instanceof BridgeError && error.code === "unavailable",
  );
});

test("every request to the parent carries the exact token, a fresh id and the version", async () => {
  const host = frame("https://rcord.example.org");
  const app = connect({ window: host });
  assert.ok(app.fragmentCleared);
  assert.deepEqual(host.replaced, ["/play/?mode=duo"], "the token leaves the address");
  assert.equal(app.context, null);

  const ready = app.ready();
  assert.deepEqual(host.last(), { rcord: 1, token: TOKEN, id: 1, type: "ready" });
  assert.equal(host.parent.sent[0]?.targetOrigin, "https://rcord.example.org");
  host.answer(CONTEXT);
  assert.deepEqual(await ready, CONTEXT);
  assert.deepEqual(app.context, CONTEXT);

  const action = app.sendAction({ move: "e4" });
  assert.deepEqual(host.last(), { rcord: 1, token: TOKEN, id: 2, type: "sendAction", payload: { move: "e4" } });
  host.answer(null);
  await action;

  const flagged = app.setReady();
  assert.deepEqual(host.last(), { rcord: 1, token: TOKEN, id: 3, type: "setReady", payload: { ready: true } });
  host.answer(null);
  await flagged;
  const unflagged = app.setReady(false);
  assert.deepEqual(host.last().payload, { ready: false });
  host.answer(null);
  await unflagged;

  const context = app.getContext();
  assert.equal(host.last().type, "getContext");
  host.answer({ ...CONTEXT, state: "playing" });
  assert.equal((await context).state, "playing");

  const code = app.authorize();
  assert.equal(host.last().type, "authorize");
  host.answer({ code: "c".repeat(64), expires_in: 60 });
  assert.deepEqual(await code, { code: "c".repeat(64), expires_in: 60 });

  const leave = app.requestLeave();
  assert.equal(host.last().type, "requestLeave");
  host.answer(null);
  await leave;

  assert.equal(host.parent.sent.length, 7);
  assert.ok(host.parent.sent.every((entry) => entry.message.token === TOKEN && entry.message.rcord === 1));
  assert.deepEqual(
    host.parent.sent.map((entry) => entry.message.id),
    [1, 2, 3, 4, 5, 6, 7],
  );
  assert.equal(host.timers, 0, "every answered request dropped its timer");
  const wildcard = frame();
  const lone = connect({ window: wildcard });
  void lone.ready().catch(() => undefined);
  assert.equal(wildcard.parent.sent[0]?.targetOrigin, "*");
  const pinned = frame("https://rcord.example.org");
  const fixed = connect({ window: pinned, hostOrigin: "https://chat.example.net" });
  void fixed.ready().catch(() => undefined);
  assert.equal(pinned.parent.sent[0]?.targetOrigin, "https://chat.example.net");
  lone.close();
  fixed.close();
});

test("answers and events are accepted from the parent window only and in the bridge shape only", async () => {
  const host = frame();
  const app = connect({ window: host });
  const seen: string[] = [];
  const stop = app.onEvent((event: ActivityEvent) => seen.push(event.type));
  const pending = app.ready();
  let settled = false;
  void pending.then(() => {
    settled = true;
  });

  const stranger = new FakeParent();
  host.deliver({ rcord: 1, type: "response", id: 1, ok: true, result: { ...CONTEXT, session_id: "666" } }, stranger);
  host.deliver({ rcord: 1, type: "event", event: "closed", data: { reason: "forged" } }, stranger);
  host.deliver({ rcord: 1, type: "event", event: "closed", data: { reason: "forged" } }, null);
  host.deliver({ rcord: 2, type: "response", id: 1, ok: true, result: CONTEXT });
  host.deliver({ type: "response", id: 1, ok: true, result: CONTEXT });
  host.deliver({ rcord: 1, type: "response", id: "1", ok: true, result: CONTEXT });
  host.deliver({ rcord: 1, type: "response", id: 99, ok: true, result: CONTEXT });
  host.deliver("ready");
  host.deliver(null);
  host.deliver([1, 2, 3]);
  host.deliver({ rcord: 1, type: "event", event: "unknown", data: {} });
  host.deliver({ rcord: 1, type: "event", event: "action", data: "texte" });
  host.deliver({ rcord: 1, type: "event", event: 7, data: {} });
  await Promise.resolve();
  assert.equal(settled, false, "no forged answer resolves a request");
  assert.deepEqual(seen, []);

  host.answer(CONTEXT);
  assert.equal((await pending).session_id, "900");
  host.deliver({ rcord: 1, type: "event", event: "action", data: { user_id: "2", seq: 4, payload: { move: "d5" } } });
  host.deliver({ rcord: 1, type: "event", event: "layout", data: { layout: "pip" } });
  host.deliver({ rcord: 1, type: "event", event: "context", data: { ...CONTEXT, max_players: 2 } });
  assert.deepEqual(seen, ["action", "layout", "context"]);
  assert.equal(app.context?.max_players, 2, "a context event refreshes the cached context");
  stop();
  host.deliver({ rcord: 1, type: "event", event: "closed", data: { reason: "closed" } });
  assert.equal(seen.length, 3, "an unsubscribed listener hears nothing");
});

test("refusals, oversized actions, timeouts and a closed bridge reject with a typed error", async () => {
  const host = frame();
  const app = connect({ window: host, timeoutMs: 50 });
  const code = (expected: string) => (error: unknown) => error instanceof BridgeError && error.code === expected;

  const refused = app.sendAction({ move: "e4" });
  host.refuse("rate_limited", "trop d'actions");
  await assert.rejects(refused, code("rate_limited"));
  const anonymous = app.authorize();
  host.deliver({ rcord: 1, type: "response", id: host.last().id, ok: false });
  await assert.rejects(anonymous, code("refused"));
  const empty = app.authorize();
  host.answer({ code: 12 });
  await assert.rejects(empty, code("refused"));
  const hollow = app.getContext();
  host.answer(null);
  await assert.rejects(hollow, code("refused"));

  const before = host.parent.sent.length;
  assert.equal(encodedBytes({ blob: "é" }), 13);
  await assert.rejects(app.sendAction({ blob: "x".repeat(ACTION_MAX_BYTES) }), code("payload_too_large"));
  await assert.rejects(app.sendAction(() => 1), code("payload_too_large"));
  const cyclic: Record<string, unknown> = {};
  cyclic.self = cyclic;
  await assert.rejects(app.sendAction(cyclic), code("payload_too_large"));
  assert.equal(host.parent.sent.length, before, "an oversized action never leaves the frame");
  const fitting = app.sendAction({ blob: "x".repeat(ACTION_MAX_BYTES - 11) });
  host.answer(null);
  await fitting;

  const slow = app.getContext();
  host.expire();
  await assert.rejects(slow, code("timeout"));
  const late = host.last().id;
  host.deliver({ rcord: 1, type: "response", id: late, ok: true, result: CONTEXT });

  const cut = app.getContext();
  app.close();
  await assert.rejects(cut, code("closed"));
  await assert.rejects(app.ready(), code("closed"));
  assert.equal(host.listening, 0);
  assert.equal(host.timers, 0);
  app.close();
});
