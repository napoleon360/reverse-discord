import assert from "node:assert/strict";
import { test } from "node:test";
import { get } from "svelte/store";
import { BIG, CHANNEL, CLOSED, PLAIN, SECRET, WAYS, fresh, hold, outcome, scene, written } from "./support/secretWays.ts";
import type { Dm } from "./support/secretWays.ts";
import { moduleOf } from "./support/modules.ts";
import { TEXT, clear, during, pieces, sentTo, wire, witness } from "./support/wire.ts";

test("nothing readable leaves for a secret conversation, whatever the way", async () => {
  await scene(async (parts) => {
    for (const [name, send] of WAYS) {
      fresh();
      const told = await outcome(send(parts, SECRET));
      assert.deepEqual(written(), [], name);
      assert.match(told, /secrète/, name);
    }
  });
});

test("a conversation this device does not know is asked for first, and nothing leaves without a clear answer", async () => {
  await scene(async (parts, answers) => {
    const cases: [string, Dm | null, RegExp][] = [
      ["secret", { id: CLOSED, is_encrypted: true }, /secrète/],
      ["missing", null, /n'a pas pu être vérifiée/],
      ["another conversation", { id: PLAIN }, /n'a pas pu être vérifiée/],
    ];
    for (const [why, answer, told] of cases) {
      if (answer !== null) {
        answers.set(CLOSED, answer);
      } else {
        answers.delete(CLOSED);
      }
      for (const [name, send] of WAYS) {
        fresh();
        assert.match(await outcome(send(parts, CLOSED)), told, `${name}, ${why}`);
        assert.deepEqual(written(), [], `${name}, ${why}`);
      }
    }
    parts.app.trouble = (method, path) => (method === "GET" && path === `/dms/${CLOSED}` ? "unreachable" : null);
    fresh();
    await assert.rejects(parts.api.sendDmMessage(CLOSED, TEXT), parts.api.UnreachableError);
    assert.deepEqual(written(), []);
  });
});

test("ordinary conversations, closed ones and channels receive everything as before", async () => {
  await scene(async (parts, answers) => {
    answers.set(CLOSED, { id: CLOSED });
    for (const [name, send] of WAYS) {
      for (const dmId of [PLAIN, CLOSED]) {
        fresh();
        assert.equal(await outcome(send(parts, dmId)), "sent", `${name} ${dmId}`);
        assert.equal(written().length > 0, true, name);
        assert.equal(wire.some((entry) => entry.path === `/dms/${dmId}`), dmId === CLOSED, `${name}: only an unknown conversation is asked for`);
      }
    }
    fresh();
    await parts.api.uploadFile({ channelId: CHANNEL }, witness(4_096), () => undefined).done;
    await parts.api.uploadFile({ channelId: CHANNEL }, witness(BIG), () => undefined).done;
    await parts.api.sendMessage(CHANNEL, TEXT);
    assert.equal(wire.some((entry) => entry.path.startsWith("/dms/")), false);
    assert.equal(sentTo("/chunks/"), 3);
    assert.equal(clear().includes(`POST /channels/${CHANNEL}/messages`), true);
  });
});

test("a conversation seen as secret stays closed to readable content, even if the server says otherwise later", async () => {
  await scene(async (parts, answers) => {
    answers.set(SECRET, { id: SECRET });
    for (const dms of [[{ id: SECRET }], []]) {
      hold(parts, dms);
      for (const [name, send] of WAYS) {
        fresh();
        assert.match(await outcome(send(parts, SECRET)), /secrète/, name);
        assert.deepEqual(written(), [], name);
      }
    }
  });
});

test("a conversation that turns secret while it is asked for, or between two pieces of a file, stops there", async () => {
  await scene(async (parts, answers) => {
    answers.set(CLOSED, { id: CLOSED });
    const turned = (id: string): void => hold(parts, [{ id, is_encrypted: true }]);
    parts.app.trouble = (_, path) => {
      if (path === `/dms/${CLOSED}`) {
        turned(CLOSED);
      }
      return null;
    };
    await assert.rejects(parts.api.sendDmMessage(CLOSED, TEXT), /secrète/);
    assert.deepEqual(written(), []);

    parts.app.trouble = () => null;
    hold(parts, [{ id: PLAIN }]);
    fresh();
    during.sent = () => turned(PLAIN);
    await assert.rejects(parts.api.uploadFile({ dmId: PLAIN }, witness(5 * BIG), () => undefined).done, /secrète/);
    assert.equal(pieces.length > 0 && pieces.length <= 3, true, "only the pieces already on their way left");
    assert.equal(written().some((entry) => entry.endsWith("/complete")), false);
  });
});

test("an upload given up while its conversation is asked for never starts", async () => {
  await scene(async (parts, answers) => {
    answers.set(CLOSED, { id: CLOSED });
    const handle = parts.api.uploadFile({ dmId: CLOSED }, witness(4_096), () => undefined);
    handle.abort();
    await assert.rejects(handle.done, /Envoi annulé/);
    assert.deepEqual(written(), []);
  });
});

test("a sealed file says neither its name nor its type, whatever its size", async () => {
  await scene(async (parts) => {
    assert.equal(await parts.app.secret.provisionIdentity(), "ready");
    for (const size of [4_096, BIG]) {
      fresh();
      const { attachment, error } = await parts.app.secret.startSecretUpload(parts.app.channel, witness(size), () => undefined).done;
      assert.deepEqual([error, attachment === null], [null, false]);
      assert.equal(written().length > 0, true);
      assert.deepEqual(clear(), [], `${size} bytes`);
      assert.equal(wire.some((entry) => entry.text.includes("image/png")), false);
      fresh();
      assert.equal(await parts.app.secret.sendSecretMessage(parts.app.channel, TEXT, {}, [attachment?.id ?? ""]), true);
      assert.deepEqual([written(), clear()], [[`POST /dms/${SECRET}/messages`], []]);
    }
  });
});

test("a sealed message that also carries something readable does not leave", async () => {
  await scene(async (parts) => {
    const post = (body: Record<string, unknown>): Promise<unknown> => parts.api.request("POST", `/dms/${SECRET}/messages`, { content: "", encrypted: { sealed: "AAAA" }, ...body });
    for (const readable of [{ content: TEXT }, { poll: { question: TEXT } }, { sticker_ids: ["33"] }]) {
      await assert.rejects(post(readable), /secrète/);
      assert.deepEqual(written(), []);
    }
    await post({ reply_to: "9001", attachment_ids: ["7001"] });
    assert.deepEqual([written(), clear()], [[`POST /dms/${SECRET}/messages`], []]);
  });
});

test("what a secret conversation still tells the server goes through", async () => {
  await scene(async (parts) => {
    await parts.reminders.createReminder({ kind: "dm", dmId: SECRET, messageId: "9001" }, 1_900_000_000);
    await parts.api.ackDm(SECRET, "9001");
    await parts.extra.saveBookmark({ dmId: SECRET }, "9001", null);
    await parts.extra.addDmReaction(SECRET, "9001", "👍");
    await parts.api.request("POST", `/dms/${SECRET}/close`, {});
    assert.equal(written().length, 5);
    assert.equal(wire.some((entry) => entry.path === `/dms/${SECRET}`), false);
  });
});

test("a file and its caption take the way of their conversation", async () => {
  await scene(async (parts) => {
    const { deliver, dmPlace } = await moduleOf<typeof import("../src/lib/delivery.ts")>("delivery", parts.app.tab);
    assert.equal(await parts.app.secret.provisionIdentity(), "ready");
    fresh();
    await deliver(dmPlace(SECRET), witness(4_096), TEXT);
    assert.deepEqual([written(), clear()], [["POST /uploads", `POST /dms/${SECRET}/messages`], []]);
    assert.equal(wire.filter((entry) => entry.method === "POST" && entry.sealed).length, 2);
    for (const place of [dmPlace(PLAIN), { kind: "channel" as const, id: CHANNEL }]) {
      fresh();
      await deliver(place, witness(4_096), TEXT);
      assert.deepEqual(clear(), ["POST /uploads", `POST /${place.kind === "dm" ? "dms" : "channels"}/${place.id}/messages`]);
    }
    fresh();
    during.sent = () => hold(parts, [{ id: PLAIN, is_encrypted: true }]);
    await assert.rejects(deliver(dmPlace(PLAIN), witness(4_096), TEXT), /secrète/);
    assert.deepEqual(clear(), ["POST /uploads"]);
    assert.equal(wire.some((entry) => entry.method === "DELETE" && entry.path.startsWith("/uploads/")), true);
  });
});

test("a conversation seen as secret stays so after a reload, whatever the server says of it", async () => {
  await scene(async (parts) => {
    const { app } = parts;
    const stored = globalThis.localStorage;
    const tab = "reloaded";
    const load = <T>(path: string): Promise<T> => moduleOf<T>(path, tab);
    const api = await load<typeof parts.api>("api");
    const store = await load<typeof app.store>("store");
    assert.equal(globalThis.localStorage, stored);
    api.configure({ baseUrl: "https://rcord.test", token: "jeton" });
    const reloaded: typeof parts = {
      app: Object.assign(Object.create(app) as typeof app, { store, tab }),
      api,
      extra: await load("apiExtra"),
      reminders: await load("reminders"),
      share: await load("clips/share"),
    };
    const listed = (user: string): void =>
      store.app.update((state) => ({
        ...state,
        user: { id: user, username: `compte${user}` },
        instance: { max_file_bytes: 1e9 },
        dms: [SECRET, PLAIN].map((id) => ({ ...app.channel, id, is_encrypted: undefined })),
      }) as unknown as typeof state);
    listed(app.userId);
    assert.deepEqual(get(store.app).dms.map((dm) => [dm.id, dm.is_encrypted === true]), [[SECRET, true], [PLAIN, false]]);
    for (const [name, send] of WAYS) {
      fresh();
      assert.match(await outcome(send(reloaded, SECRET)), /secrète/, name);
      assert.deepEqual(written(), [], name);
      assert.equal(await outcome(send(reloaded, PLAIN)), "sent", name);
    }
  });
});

test("what a device remembers of secret conversations belongs to one account, and goes with it", async () => {
  await scene(async () => {
    const memory = await import("../src/lib/secretMemory.ts");
    memory.noteSecrets("1", ["10", "11"]);
    memory.noteSecrets("1", ["11", "12"]);
    memory.noteSecrets("2", ["20"]);
    assert.deepEqual([memory.knownSecrets("1"), memory.knownSecrets("2")], [["10", "11", "12"], ["20"]]);
    memory.forgetSecrets("1");
    assert.deepEqual([memory.knownSecrets("1"), memory.knownSecrets("2")], [[], ["20"]]);
    localStorage.setItem(memory.secretsKey("2"), '{"20":true}');
    assert.deepEqual(memory.knownSecrets("2"), []);
    memory.noteSecrets("2", Array.from({ length: memory.SECRETS_MAX + 5 }, (_, index) => String(1_000 + index)));
    assert.equal(memory.knownSecrets("2").length, memory.SECRETS_MAX);
    assert.equal(memory.knownSecrets("2").at(-1), String(1_000 + memory.SECRETS_MAX + 4));
  });
});
