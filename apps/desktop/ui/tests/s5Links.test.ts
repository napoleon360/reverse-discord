import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { installPage } from "./support/dom.ts";
import { sharedModule } from "./support/render.ts";

installPage();
const { relayDispatch } = await sharedModule<typeof import("../src/lib/panels.ts")>("lib/panels");
const { dated, linkClosed, reopened } = await sharedModule<typeof import("../src/lib/linkAge.ts")>("lib/linkAge");

const FAR = `https://rcord.test/api/v1/attachments/1/download?exp=${Math.floor(Date.now() / 1000) + 3_600}&sig=ab`;
const PAST = "https://rcord.test/api/v1/attachments/1/download?exp=1000&sig=ab";
const source = (path: string): string => readFileSync(new URL(`../../../../${path}`, import.meta.url), "utf8");

function closedBy(event: string): boolean {
  const file = dated({ id: "1" });
  assert.equal(linkClosed(file, FAR), false, `${event}: a link just received is open`);
  relayDispatch(event, {});
  assert.equal(linkClosed(dated({ id: "1" }), FAR), false, `${event}: a link received afterwards is open`);
  return linkClosed(file, FAR);
}

test("a file link received before a departure or a change of rights is asked for again", () => {
  const dispatcher = source("crates/rcord-server/src/gateway/dispatcher.rs");
  const [, listed = ""] = /const PERMISSION_EVENTS: \[&str; \d+\] = \[([^\]]+)\]/.exec(dispatcher) ?? [];
  const closing = [...listed.matchAll(/[A-Z_]+/g)].map(([name]) => name);
  assert.ok(closing.length >= 8, `events read: ${closing.length}`);
  for (const event of [...closing, "GUILD_MEMBER_REMOVE", "DM_UPDATE"]) {
    assert.equal(closedBy(event), true, event);
  }
  for (const event of ["MESSAGE_CREATE", "TYPING_START", "PRESENCE_UPDATE", "CHANNEL_CREATE", "RESUMED"]) {
    assert.equal(closedBy(event), false, event);
  }
});

test("a session opened again asks for the links again, and the first one does not", () => {
  assert.equal(closedBy("READY"), false);
  assert.equal(closedBy("READY"), true);
});

test("a link past its date stays closed whatever was received", () => {
  assert.equal(linkClosed(dated({ id: "1" }), PAST), true);
  assert.equal(linkClosed(dated({ id: "1" }), "not an address"), false);
});

test("a file whose arrival is unknown is judged on its date alone", () => {
  relayDispatch("GUILD_UPDATE", {});
  assert.equal(linkClosed({ id: "1" }, FAR), false);
  assert.equal(linkClosed({ id: "1" }, PAST), true);
});

test("a link that cannot be asked for again stays usable until its date", async () => {
  const fresh = `${FAR}cd`;
  const answers = async (url: string, refreshed: boolean, current: string | null): Promise<string | null> =>
    reopened(url, () => Promise.resolve(refreshed), () => current);
  assert.equal(await answers(FAR, true, fresh), fresh);
  assert.equal(await answers(PAST, true, fresh), fresh);
  assert.equal(await answers(FAR, true, null), null, "the file is gone");
  assert.equal(await answers(FAR, false, fresh), FAR);
  assert.equal(await answers(PAST, false, fresh), null);
});

test("the files of a thread are dated too, however they arrive", async () => {
  const threads = await sharedModule<typeof import("../src/lib/threads.ts")>("lib/threads");
  const { get } = await import("svelte/store");
  const file = (id: string): Record<string, unknown> => ({ id, filename: `${id}.zip`, url: FAR });
  const thread = { id: "20", parent_channel_id: "10", last_message_at: null, archived: false };
  const replies: Record<string, unknown> = {
    "/channels/10/threads": [thread],
    "/threads/20": thread,
    "/threads/20/messages?limit=100": [{ id: "30", channel_id: "20", attachments: [file("1")] }],
    "/threads/20/messages": { id: "31", channel_id: "20", attachments: [file("2")] },
    "/channels/20/messages/30/attachments": [file("1")],
  };
  globalThis.fetch = ((address: string) => {
    const path = String(address).split("/api/v1")[1] ?? "";
    return Promise.resolve(new Response(JSON.stringify(replies[path] ?? null), { status: path in replies ? 200 : 404, headers: { "content-type": "application/json" } }));
  }) as typeof fetch;
  const files = (): object[] => get(threads.threadState).messages.flatMap((message) => message.attachments ?? []);
  await threads.showThreads("10", "20");
  await threads.sendThreadMessage("20", "bonjour", ["2"]);
  relayDispatch("MESSAGE_CREATE", { id: "32", channel_id: "20", thread_id: "20", attachments: [file("3")] });
  assert.equal(files().length, 3);
  assert.deepEqual(files().map((entry) => linkClosed(entry, FAR)), [false, false, false]);
  relayDispatch("GUILD_ROLE_UPDATE", {});
  assert.deepEqual(files().map((entry) => linkClosed(entry, FAR)), [true, true, true]);
  const [first] = get(threads.threadState).messages;
  assert.ok(first !== undefined);
  assert.equal(await threads.refreshThreadAttachments(first), true);
  assert.deepEqual(files().map((entry) => linkClosed(entry, FAR)), [false, true, true]);
});

test("the files of a history, of pins and of the messages one sends are dated too, from the moment they are asked for", async () => {
  const api = await sharedModule<typeof import("../src/lib/api.ts")>("lib/api");
  const { searchMessages } = await sharedModule<typeof import("../src/lib/apiExtra.ts")>("lib/apiExtra");
  let hold = Promise.resolve();
  globalThis.fetch = (async (address: string, init?: { method?: string }) => {
    await hold;
    const message = { id: "30", attachments: [{ id: "1", url: FAR }] };
    const found = { total: 1, hits: [{ message, channel_name: "general" }] };
    const answer = init?.method === "POST" ? message : String(address).includes("/search?") ? found : [message, { id: "31" }];
    return new Response(JSON.stringify(String(address).includes("/api/v1/") ? answer : null), { headers: { "content-type": "application/json" } });
  }) as typeof fetch;
  const ways: Record<string, () => Promise<unknown>> = {
    history: () => api.listMessages("10"),
    "private history": () => api.listDmMessages("10"),
    pins: () => api.listPins("10"),
    "private pins": () => api.listDmPins("10"),
    search: async () => (await searchMessages("10", { query: "zip" })).hits[0]?.message,
    sent: () => api.sendMessage("10", "", null, ["1"]),
    "sent in private": () => api.sendDmMessage("10", "", null, ["1"]),
  };
  api.configure({ hooks: { secret: () => false } });
  for (const [name, ask] of Object.entries(ways)) {
    const [first] = [await ask()].flat() as { attachments: object[] }[];
    const file = first?.attachments[0] ?? {};
    assert.equal(linkClosed(file, FAR), false, `${name}: just received`);
    relayDispatch("DM_UPDATE", {});
    assert.equal(linkClosed(file, FAR), true, `${name}: after a departure`);
    let release = (): void => undefined;
    hold = new Promise((resolve) => (release = resolve));
    const slow = ask();
    await new Promise((resolve) => setImmediate(resolve));
    relayDispatch("DM_UPDATE", {});
    release();
    const [late] = [await slow].flat() as { attachments: object[] }[];
    assert.equal(linkClosed(late?.attachments[0] ?? {}, FAR), true, `${name}: signed before a departure, received after it`);
  }
});

test("a file, its full size picture and every message received go through that check", () => {
  const files = source("apps/desktop/ui/src/components/MessageAttachments.svelte");
  const body = (name: string): string => files.slice(files.indexOf(`async function ${name}(`)).split("\n  }\n")[0] ?? "";
  for (const name of ["openAttachment", "zoomAttachment"]) {
    assert.match(body(name), /linkClosed\(attachment, url\)/, name);
  }
  const store = source("apps/desktop/ui/src/lib/store.ts");
  const reader = store.slice(store.indexOf("function readAttachment("), store.indexOf("export function readAttachments("));
  assert.match(reader, /return dated\(\{/);
});
