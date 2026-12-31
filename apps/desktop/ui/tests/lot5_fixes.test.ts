import assert from "node:assert/strict";
import { test } from "node:test";
import { get } from "svelte/store";
import { STANDARD_VAD_THRESHOLD } from "../src/lib/audioPrefs.ts";
import { acceptedService, changedElsewhere, draftOf, editsOf } from "../src/lib/instanceAiDraft.ts";
import { DRAFT_BACK, DRAFT_STALE, dropSettingsDrafts, keepSettingsDraft, takeSettingsDraft } from "../src/lib/settingsDrafts.ts";
import type { InstanceAiSettings } from "../src/lib/systemApi.ts";
import { IDLE_DETECTOR, stepSlowDetector } from "../src/lib/voiceGate.ts";
import { storageEvent } from "./support/dom.ts";
import type { FakePage } from "./support/dom.ts";
import { SERVER, Tab, pass, scene, settle } from "./support/modTab.ts";

type Outbox = typeof import("../src/lib/outbox.ts");

const ROOM = { id: "20", guild_id: "5", name: "general", kind: "text", parent_id: null, position: 0 };

class Socket extends EventTarget {
  send(): void {
    this.dispatchEvent(new Event("sent"));
  }

  close(): void {
    this.dispatchEvent(new Event("close"));
  }
}

function browser(locks: boolean): void {
  let turn: Promise<unknown> = Promise.resolve();
  const request = (_name: string, work: () => Promise<void>): Promise<void> => {
    const mine = turn.then(work);
    turn = mine.catch(() => undefined);
    return mine;
  };
  const navigator = { onLine: true, userAgent: "", language: "fr", languages: ["fr"], platform: "", ...(locks ? { locks: { request } } : {}) };
  Object.defineProperty(globalThis, "navigator", { configurable: true, value: navigator });
  Object.defineProperty(globalThis, "WebSocket", { configurable: true, value: Socket });
}

async function writer(page: FakePage): Promise<Tab> {
  const tab = await new Tab(page).open();
  tab.listen();
  void tab.store.startSession("jeton", { id: "7", username: "alice" } as never).catch(() => undefined);
  await settle();
  connect(tab, false);
  return tab;
}

function connect(tab: Tab, online: boolean): void {
  tab.store.app.update(
    (state) => ({ ...state, mode: "guild", channels: [ROOM], activeGuildId: "5", activeChannelId: "20", gatewayStatus: online ? "online" : "offline" }) as never,
  );
}

const waiting = (tab: Tab): string[] => get(tab.store.app).outbox.map((item) => item.body);

test("a message left by a closed tab leaves from the one that stays open", async () => {
  await scene(async (page) => {
    browser(true);
    const sent: string[] = [];
    const closed = await writer(page);
    const open = await writer(page);
    connect(open, true);
    open.serve = (path, init) => {
      if (init.method !== "POST" || path !== "/channels/20/messages") {
        return null;
      }
      const body = JSON.parse(String(init.body)) as { content: string };
      sent.push(body.content);
      return { status: 200, body: { id: "901", channel_id: "20", author_id: "7", content: body.content, created_at: 5 } };
    };
    const { outboxStorageKey } = await closed.load<Outbox>("outbox");
    assert.equal(await closed.store.postMessage("laissé"), true);
    page.window.dispatchEvent(storageEvent(outboxStorageKey(SERVER, "7")));
    assert.deepEqual(waiting(open), ["laissé"]);
    await pass(20_000);
    assert.deepEqual(sent, ["laissé"]);
    assert.deepEqual(waiting(open), []);
  });
});

for (const locks of [true, false]) {
  test(`two tabs share the messages that wait and each leaves once, ${locks ? "with" : "without"} the locks of the browser`, async () => {
    await scene(async (page) => {
      browser(locks);
      const sent: string[] = [];
      const serve = (path: string, init: RequestInit) => {
        if (init.method !== "POST" || path !== "/channels/20/messages") {
          return null;
        }
        const body = JSON.parse(String(init.body)) as { content: string };
        sent.push(body.content);
        return { status: 200, body: { id: String(900 + sent.length), channel_id: "20", author_id: "7", content: body.content, created_at: 5 } };
      };
      const first = await writer(page);
      const second = await writer(page);
      first.serve = serve;
      second.serve = serve;
      const { outboxStorageKey } = await first.load<Outbox>("outbox");
      const key = outboxStorageKey(SERVER, "7");
      assert.equal(await first.store.postMessage("un"), true);
      assert.equal(await second.store.postMessage("deux"), true);
      page.window.dispatchEvent(storageEvent(key));
      assert.deepEqual(waiting(first), ["un", "deux"]);
      assert.deepEqual(waiting(second), ["un", "deux"]);
      connect(first, true);
      connect(second, true);
      const flushed = Promise.all([first.store.flushOutbox(), second.store.flushOutbox()]);
      await pass(6_000);
      await flushed;
      await pass(30_000);
      page.window.dispatchEvent(storageEvent(key));
      assert.deepEqual(sent, ["un", "deux"]);
      assert.deepEqual([waiting(first), waiting(second)], [[], []]);
      assert.equal(page.local.getItem(key), null);
    });
  });
}

const enter = async (tab: Tab, token: string, id: string): Promise<void> => {
  tab.store.dropSession(null);
  tab.api.configure({ token });
  void tab.store.startSession(token, { id, username: `compte${id}` } as never).catch(() => undefined);
  await settle();
  connect(tab, true);
};

for (const moment of ["while the server is asked about it", "while it is on its way"]) {
  test(`a message never leaves under the account that replaced its own ${moment}`, async () => {
    await scene(async (page) => {
      browser(true);
      const sent: string[] = [];
      const tab = await writer(page);
      tab.serve = (path, init) => {
        if (path !== "/channels/20/messages" && !path.startsWith("/channels/20/messages?")) {
          return null;
        }
        if (init.method !== "POST") {
          return { status: 200, body: [] };
        }
        sent.push((init.headers as Record<string, string>).authorization);
        return { status: 200, body: { id: "901", channel_id: "20", author_id: "7", content: "à moi", created_at: 5 } };
      };
      connect(tab, true);
      if (moment === "while it is on its way") {
        const reached = globalThis.fetch;
        const cut = new EventTarget();
        const lost = (): Promise<never> =>
          new Promise((_, reject) => cut.addEventListener("cut", () => reject(new TypeError("Failed to fetch"))));
        const stalled = (input: string, init: RequestInit = {}): Promise<Response> => (init.method === "POST" ? lost() : reached(input, init));
        Object.defineProperty(globalThis, "fetch", { configurable: true, value: stalled });
        const posting = tab.store.postMessage("à moi");
        await settle();
        Object.defineProperty(globalThis, "fetch", { configurable: true, value: reached });
        await enter(tab, "autre", "8");
        cut.dispatchEvent(new Event("cut"));
        assert.equal(await posting, true);
      } else {
        assert.equal(tab.store.queueMessage({ kind: "channel", id: "20", guildId: "5" }, "à moi", "à moi", null, [], true, "900", {}), true);
        void tab.store.flushOutbox();
        await pass(1_000);
        await enter(tab, "autre", "8");
      }
      await pass(30_000);
      assert.deepEqual(sent, []);
      assert.deepEqual(waiting(tab), []);
      await enter(tab, "jeton", "7");
      assert.deepEqual(waiting(tab), ["à moi"]);
      void tab.store.flushOutbox();
      await pass(30_000);
      assert.deepEqual(sent, ["Bearer jeton"]);
      assert.deepEqual(waiting(tab), []);
    });
  });
}

test("a message that the storage refuses stays in its tab", async () => {
  await scene(async (page) => {
    browser(true);
    const tab = await writer(page);
    const { outboxStorageKey } = await tab.load<Outbox>("outbox");
    const key = outboxStorageKey(SERVER, "7");
    page.local.refuse = (name) => name === key;
    assert.equal(await tab.store.postMessage("gardé"), true);
    assert.deepEqual(waiting(tab), ["gardé"]);
    page.window.dispatchEvent(storageEvent(key));
    assert.deepEqual(waiting(tab), ["gardé"]);
    page.local.refuse = false;
  });
});

test("an account removed from this browser leaves nothing of its own behind", async () => {
  await scene(async (page) => {
    const tab = await new Tab(page).open();
    tab.signIn("7");
    const mine = ["rcord.place:7", "rcord.userVolumes.synced:7", "rcord.inbox.seen:7", "rcord.transfers.v1:7", "rcord.sealed.v1:7", "rcord.secretDms.v1:7", "rcord.recentCommands.v1:7", "rcord.drafts.7", `rcord.outbox:${SERVER}:7`];
    const theirs = mine.map((key) => key.replace(/7$/, "17"));
    for (const key of [...mine, ...theirs]) {
      page.local.setItem(key, "trace");
    }
    page.local.setItem("rcord.userVolumes", "{}");
    page.local.setItem("rcord.userVolumes.owner", "7");
    const { forgetLook } = await tab.load<{ forgetLook: (owner: string) => Promise<unknown> }>("lookMove");
    await forgetLook(`${SERVER}|7`);
    assert.deepEqual(mine.filter((key) => page.local.getItem(key) !== null), []);
    assert.deepEqual(theirs.filter((key) => page.local.getItem(key) === null), []);
    assert.equal(page.local.getItem("rcord.userVolumes"), null);
  });
});

test("the reading aloud stops with the account it speaks for", async () => {
  await scene(async (page) => {
    const tab = await new Tab(page).open();
    const { followSpeaker } = await tab.load<typeof import("../src/lib/tts.ts")>("tts");
    let tell: (state: { user: { id: string } | null }) => void = () => undefined;
    let hushed = 0;
    followSpeaker((listener) => (tell = listener), () => (hushed += 1));
    tell({ user: null });
    tell({ user: { id: "7" } });
    tell({ user: { id: "7" } });
    assert.equal(hushed, 0);
    tell({ user: { id: "8" } });
    assert.equal(hushed, 1);
    tell({ user: null });
    assert.equal(hushed, 2);
  });
});

test("a file link is asked again once the server has closed the old ones, and only then", async () => {
  await scene(async (page) => {
    const tab = await new Tab(page).open();
    const links = await tab.load<typeof import("../src/lib/linkAge.ts")>("linkAge");
    const { relinked } = await tab.load<typeof import("../src/lib/relink.ts")>("relink");
    const file = links.dated({ id: "1" });
    const answer = await links.arriving(Promise.resolve([{ message: { attachments: [{ id: "2" }] } }]));
    const inner = answer[0].message.attachments[0];
    const url = `${SERVER}/fichier?exp=${Math.floor(Date.now() / 1000) + 3_600}`;
    tab.panels.relayDispatch("MESSAGE_CREATE", {});
    assert.deepEqual([links.linkClosed(file, url), links.linkClosed(inner, url)], [false, false]);
    tab.panels.relayDispatch("ATTACHMENT_LINKS_CLOSED", {});
    assert.deepEqual([links.linkClosed(file, url), links.linkClosed(inner, url)], [true, true]);
    const fresh = links.dated({ id: "1" }) as never;
    assert.deepEqual(relinked({ id: "9", attachments: [file as never] }, "9", [fresh]).attachments, [fresh]);
    assert.deepEqual(relinked({ id: "8", attachments: [file as never] }, "9", [fresh]).attachments, [file]);
  });
});

const AI = {
  enabled: true,
  automod: false,
  external: true,
  external_confirmed: true,
  external_service: "a.example",
  summary_window_minutes: 30,
  summary_burst_messages: 20,
  summary_retention_days: 30,
  engine: { service: "a.example" },
} as unknown as InstanceAiSettings;

test("the screen of the instance ai sends only what was changed in it, and sees what someone else changed", () => {
  const draft = { ...draftOf(AI), summary_retention_days: 7 };
  assert.deepEqual(editsOf(AI, draft), { summary_retention_days: 7 });
  assert.equal(changedElsewhere(AI, { ...AI }), false);
  assert.equal(changedElsewhere(AI, { ...AI, automod: true }), true);
  const moved = { ...AI, engine: { service: "b.example" } } as unknown as InstanceAiSettings;
  assert.deepEqual([acceptedService(AI), acceptedService(moved)], [true, false]);
  assert.equal(changedElsewhere(AI, moved), true);
});

test("the audit log says what changed in an automod rule and marks an address as private", async () => {
  await scene(async (page) => {
    const tab = await new Tab(page).open();
    const { changeLines } = await tab.load<typeof import("../src/lib/auditChanges.ts")>("auditChanges");
    const lines = changeLines({ min_confidence: { old: 80, new: 60 }, actions: { old: ["send_alert"], new: ["send_alert", "delete_message"] }, slug: { old: "ancien", new: "nouveau" } });
    assert.deepEqual(lines.map((line) => line.address), [false, false, true]);
    assert.match(lines[0].text, /^Seuil de certitude \(%\) : 80 → 60$/);
    assert.match(lines[1].text, /^Actions : alerter → alerter, supprimer$/);
  });
});

test("a settings page left without saving gives back what was typed, unless the server changed meanwhile", () => {
  const base = { welcome: "Bonjour", tasks: [{ id: "1" }] };
  keepSettingsDraft("guide:5", base, base);
  assert.deepEqual(takeSettingsDraft("guide:5", base), { draft: null, notice: null });
  const typed = { welcome: "Bienvenue", tasks: [{ id: "1" }, { id: "2" }] };
  keepSettingsDraft("guide:5", base, typed);
  assert.deepEqual(takeSettingsDraft("guide:6", base), { draft: null, notice: null });
  assert.deepEqual(takeSettingsDraft("guide:5", base), { draft: typed, notice: DRAFT_BACK });
  assert.deepEqual(takeSettingsDraft("guide:5", base), { draft: null, notice: null });
  keepSettingsDraft("guide:5", base, typed);
  assert.deepEqual(takeSettingsDraft("guide:5", { ...base, welcome: "Salut" }), { draft: null, notice: DRAFT_STALE });
  keepSettingsDraft("guide:5", base, typed);
  dropSettingsDrafts();
  assert.deepEqual(takeSettingsDraft("guide:5", base), { draft: null, notice: null });
});

function litAfter(levels: number[]): boolean[] {
  let state = IDLE_DETECTOR;
  return levels.map((level, index) => (state = stepSlowDetector(state, level, STANDARD_VAD_THRESHOLD, index * 80)).open);
}

test("without a gate, the speaking ring follows a quiet voice above the room and ignores the room itself", () => {
  const room = Array.from({ length: 40 }, () => 0.001);
  assert.equal(litAfter(room).includes(true), false);
  assert.equal(litAfter([...room, 0.012, 0.013, 0.012, 0.013]).at(-1), true);
  assert.equal(litAfter([...room, 0.012, 0.001, 0.001, 0.001]).includes(true), false);
  assert.equal(litAfter([...room, 0.05])[40], true);
  assert.equal(litAfter([...room, 0.05, 0.001, 0.001, 0.001, 0.001]).at(-1), false);
});
