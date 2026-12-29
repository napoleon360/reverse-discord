import assert from "node:assert/strict";
import { test } from "node:test";
import { get } from "svelte/store";
import { scene, settle, Tab } from "./support/modTab.ts";
import type { FakePage } from "./support/dom.ts";

type Accounts = typeof import("../src/lib/accounts.ts");
type Actions = typeof import("../src/lib/accountActions.ts");
type Chat = typeof import("../src/lib/chatActions.ts");
type Events = typeof import("../src/lib/guildEvents.ts");
type Invites = typeof import("../src/lib/voiceInvites.ts");
type Asked = { method: string; path: string; bearer: string | null };
type Answer = { status: number; body: unknown };

const FIRST = "Bearer jeton";
const NOTHING: Answer = { status: 200, body: [] };
const guild = (id: string, name: string) => ({ id, name, owner_id: "7", icon_url: null });
const conversation = (id: string, username: string) => ({ id, kind: "direct", recipients: [{ id: `9${id}`, username }], is_encrypted: false });

class Socket extends EventTarget {
  close(): void {
    this.dispatchEvent(new Event("close"));
  }

  send(): void {
    this.dispatchEvent(new Event("sent"));
  }
}

class Network {
  readonly asked: Asked[] = [];
  readonly held: (() => void)[] = [];
  slow: (asked: Asked) => boolean = () => false;
  answer: (asked: Asked) => Answer = () => NOTHING;

  install(): void {
    Object.defineProperty(globalThis, "navigator", { configurable: true, value: { onLine: true, userAgent: "", language: "fr", languages: ["fr"], platform: "" } });
    Object.defineProperty(globalThis, "WebSocket", { configurable: true, value: Socket });
    Object.defineProperty(globalThis, "fetch", {
      configurable: true,
      value: async (input: string, init: RequestInit = {}) => {
        const headers = (init.headers ?? {}) as Record<string, string>;
        const asked = { method: init.method ?? "GET", path: input.replace("https://rcord.test/api/v1", ""), bearer: headers.authorization ?? null };
        this.asked.push(asked);
        const reply = this.answer(asked);
        if (this.slow(asked)) {
          await new Promise<void>((done) => this.held.push(done));
        }
        return new Response(JSON.stringify(reply.body), { status: reply.status, headers: { "content-type": "application/json" } });
      },
    });
  }

  async release(): Promise<void> {
    this.held.splice(0).forEach((done) => done());
    await settle();
  }
}

const user = (id: string) => ({ id, username: `compte${id}`, display_name: null, avatar_url: null }) as never;

async function open(page: FakePage, network: Network): Promise<Tab> {
  const tab = await new Tab(page).open();
  network.install();
  tab.api.configure({ account: "7", refresh: "renouvellement-7" });
  void tab.store.startSession("jeton", user("7")).catch(() => undefined);
  await settle();
  return tab;
}

async function replace(tab: Tab): Promise<void> {
  const { switchTo } = await tab.load<Accounts>("accounts");
  const refused = await switchTo({ server: "https://rcord.test", id: "8", username: "compte8", display_name: null, avatar_url: null, refresh: "renouvellement-8", saved_at: 1 });
  assert.equal(refused, null);
  await settle();
}

const session = (id: string, token: string): Answer => ({
  status: 200,
  body: { token, refresh_token: `suite-${id}`, expires_at: null, user: user(id) },
});

test("the lists asked for one account never show under the next one", async () => {
  await scene(async (page) => {
    const network = new Network();
    network.slow = (asked) => asked.bearer === FIRST && ["/guilds", "/dms", "/friends", "/read-states"].includes(asked.path);
    network.answer = (asked) => {
      const first = asked.bearer === FIRST;
      switch (asked.path) {
        case "/auth/refresh":
          return session("8", "autre");
        case "/guilds":
          return { status: 200, body: first ? [guild("70", "serveur de 7")] : [] };
        case "/dms":
          return { status: 200, body: first ? [conversation("71", "amie de 7")] : [conversation("81", "ami de 8")] };
        default:
          return NOTHING;
      }
    };
    const tab = await open(page, network);
    await replace(tab);
    const shown = () => {
      const state = get(tab.store.app);
      return [state.user?.id, state.guilds.map((entry) => entry.id), state.dms.map((entry) => entry.id), state.error];
    };
    assert.deepEqual(shown(), ["8", [], ["81"], null]);
    assert.ok(network.held.length >= 2);
    await network.release();
    assert.deepEqual(shown(), ["8", [], ["81"], null]);
  });
});

test("a renewal that ends after the change never gives its token to the next account", async () => {
  await scene(async (page) => {
    const network = new Network();
    network.answer = (asked) => {
      if (asked.path === "/auth/refresh") {
        return session("7", "jeton-suivant");
      }
      if (asked.path === "/channels/20/typing" && asked.bearer === FIRST) {
        return { status: 401, body: { code: 40001, message: "expired" } };
      }
      return NOTHING;
    };
    network.slow = (asked) => asked.path === "/auth/refresh";
    const tab = await open(page, network);
    const typed = tab.api.sendTyping("20").then(
      () => "sent",
      (failure: unknown) => (failure instanceof tab.api.UnreachableError ? "stopped" : "failed"),
    );
    await settle();
    assert.equal(network.held.length, 1);
    const { enterSession, leaveSession } = await tab.load<Actions>("accountActions");
    leaveSession();
    void enterSession(session("8", "autre").body as never).catch(() => undefined);
    await settle();
    await network.release();
    assert.equal(await typed, "stopped");
    assert.equal(tab.api.getToken(), "autre");
    assert.equal(get(tab.store.app).token, "autre");
    assert.equal(page.local.getItem("rcord.token"), "autre");
    assert.deepEqual(network.asked.filter((asked) => asked.path === "/channels/20/typing").map((asked) => asked.bearer), [FIRST]);
  });
});

test("an answer refused to one account never signs the next one out", async () => {
  await scene(async (page) => {
    const network = new Network();
    network.answer = (asked) => {
      if (asked.path === "/auth/refresh") {
        return session("8", "autre");
      }
      return asked.bearer === FIRST && asked.method === "POST" ? { status: 401, body: { code: 40067, message: "closed" } } : NOTHING;
    };
    network.slow = (asked) => asked.bearer === FIRST && asked.method === "POST";
    const tab = await open(page, network);
    const acked = tab.store.sendAck("channel", "20");
    const typed = tab.store.run(() => tab.api.sendTyping("20"));
    await settle();
    await replace(tab);
    assert.equal(network.held.length, 2);
    await network.release();
    assert.deepEqual([await acked, await typed], [false, undefined]);
    const state = get(tab.store.app);
    assert.deepEqual([state.user?.id, state.token, state.error], ["8", "autre", null]);
  });
});

test("a confirmation given after the change does not start the action of the account before", async () => {
  await scene(async (page) => {
    const network = new Network();
    network.answer = (asked) => {
      if (asked.path === "/auth/refresh") {
        return session("8", "autre");
      }
      return asked.path === "/guilds/5" && asked.bearer === FIRST ? { status: 403, body: { code: 40058, message: "sudo" } } : NOTHING;
    };
    const tab = await open(page, network);
    const { hooks } = tab.api;
    let confirm: (given: boolean) => void = () => undefined;
    tab.api.configure({ hooks: { ...hooks, sudo: () => new Promise((done) => (confirm = done)) } });
    const removed = tab.store.run(() => tab.api.request("DELETE", "/guilds/5"));
    await settle();
    await replace(tab);
    confirm(true);
    await settle();
    assert.equal(await removed, undefined);
    assert.deepEqual(network.asked.filter((asked) => asked.path === "/guilds/5").map((asked) => asked.bearer), [FIRST]);
    assert.equal(get(tab.store.app).error, null);
  });
});

test("the favourites, stickers, events and invitations of one account are gone under the next one", async () => {
  await scene(async (page) => {
    const network = new Network();
    network.answer = (asked) => {
      const first = asked.bearer === FIRST;
      switch (asked.path) {
        case "/auth/refresh":
          return session("8", "autre");
        case "/users/@me/gif-favorites":
          return { status: 200, body: [{ key: first ? "de-7" : "de-8" }] };
        case "/users/@me/stickers":
          return { status: 200, body: [{ id: first ? "17" : "18", guild_id: "5" }] };
        case "/users/@me/reactions/frequent":
          return { status: 200, body: { emojis: first ? ["🦆"] : [] } };
        case "/guilds/5/events":
          return { status: 200, body: [{ id: "31", guild_id: "5", name: "de 7", status: "scheduled", starts_at: 1, ends_at: null }] };
        default:
          return NOTHING;
      }
    };
    const tab = await open(page, network);
    const chat = await tab.load<Chat>("chatActions");
    const events = await tab.load<Events>("guildEvents");
    const invites = await tab.load<Invites>("voiceInvites");
    await Promise.all([chat.loadFavorites(), chat.loadStickers(), chat.loadQuickReactions(), events.watchGuildEvents("5")]);
    invites.voiceInvites.set([{ id: "41" }] as never);
    chat.noteReaction("🦊");
    assert.ok(get(chat.quickReactions).includes("🦊"));
    assert.deepEqual(Object.keys(get(events.guildEvents)), ["5"]);
    await replace(tab);
    assert.deepEqual([get(chat.gifFavorites), get(chat.myStickers), get(events.guildEvents), get(invites.voiceInvites)], [null, null, {}, []]);
    await chat.loadQuickReactions();
    assert.deepEqual(get(chat.quickReactions).filter((emoji) => ["🦆", "🦊"].includes(emoji)), []);
    assert.deepEqual((await chat.loadFavorites()).map((entry) => entry.key), ["de-8"]);
    assert.deepEqual((await chat.loadStickers()).map((entry) => entry.id), ["18"]);
  });
});
