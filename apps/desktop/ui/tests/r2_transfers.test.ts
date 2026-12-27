import assert from "node:assert/strict";
import { afterEach, test } from "node:test";
import { EngineTab, MEMORY, closeWorld, fileOf, openWorld, turns, until } from "./support/transferRig.ts";

afterEach(closeWorld);

test("files leave in the order they were chosen, two at a time, three pieces at a time each", async () => {
  const { server } = openWorld();
  const tab = await new EngineTab().open();
  server.frozen = true;
  const sent = ["a.bin", "b.bin", "c.bin", "d.bin"].map((name) => tab.start(fileOf(name, 4)));
  await until(() => server.pending.size === 6, "two files in flight");
  await turns();
  assert.deepEqual([...server.sessions.values()].map((session) => session.filename).sort(), ["a.bin", "b.bin"]);
  assert.deepEqual(tab.list().map((entry) => [entry.name, entry.state]), [["a.bin", "sending"], ["b.bin", "sending"], ["c.bin", "queued"], ["d.bin", "queued"]]);
  server.thaw();
  const done = await Promise.all(sent.map((entry) => entry.done));
  assert.equal(new Set(done).size, 4);
  assert.ok(server.most <= 6, `${server.most} pieces at once`);
  const order = server.puts.map((put) => put.split("#")[0]);
  assert.ok(order.indexOf("c.bin") < order.indexOf("d.bin"));
  assert.deepEqual([...server.puts].sort(), ["a", "b", "c", "d"].flatMap((name) => [0, 1, 2, 3].map((piece) => `${name}.bin#${piece}`)));
});

test("a pause stops the pieces in flight, keeps the ones received, and the resume sends only the others", async () => {
  const { server, page } = openWorld();
  const tab = await new EngineTab().open();
  server.frozen = true;
  const sent = tab.start(fileOf("film.bin", 5));
  await until(() => server.pending.size === 3, "first pieces");
  server.thaw(2);
  await turns();
  tab.engine.pauseTransfer(sent.key);
  await until(() => tab.only().state === "paused", "paused");
  assert.equal(server.pending.size, 0);
  assert.equal(server.puts.length, 2);
  assert.ok(!server.calls.some((call) => call.startsWith("DELETE")), "a pause cancels nothing on the server");
  assert.match(page.local.getItem(MEMORY) ?? "", /"id":"101"/);
  server.frozen = false;
  await turns();
  assert.equal(server.puts.length, 2, "nothing leaves during the pause");
  tab.engine.resumeTransfer(sent.key);
  assert.equal(await sent.done, "9101");
  assert.deepEqual([...server.puts].sort(), [0, 1, 2, 3, 4].map((piece) => `film.bin#${piece}`));
  assert.equal(page.local.getItem(MEMORY), null);
});

test("a paused file lets the next one of the queue leave", async () => {
  const { server } = openWorld();
  const tab = await new EngineTab().open();
  server.frozen = true;
  const [first, , third] = ["a.bin", "b.bin", "c.bin"].map((name) => tab.start(fileOf(name, 2)));
  await until(() => server.pending.size === 4, "two files in flight");
  tab.engine.pauseTransfer(first.key);
  await until(() => server.sessions.size === 3, "the third one starts");
  server.thaw();
  assert.match(await third.done, /^9/);
  assert.equal(tab.list().find((entry) => entry.key === first.key)?.state, "paused");
  tab.engine.resumeTransfer(first.key);
  assert.match(await first.done, /^9/);
});

test("a network cut waits for the network, says so, and starts again where the server stands", async () => {
  const { server, page } = openWorld();
  const tab = await new EngineTab().open();
  server.frozen = true;
  const sent = tab.start(fileOf("film.bin", 5));
  await until(() => server.pending.size === 3, "first pieces");
  server.thaw(1);
  await turns();
  server.cut();
  await until(() => tab.only().state === "offline", "offline");
  assert.equal(tab.only().error, null);
  page.window.dispatchEvent(new Event("online"));
  await turns();
  assert.equal(tab.only().state, "offline", "the server still does not answer");
  server.reachable = true;
  page.window.dispatchEvent(new Event("online"));
  assert.equal(await sent.done, "9101");
  assert.deepEqual([...server.puts].sort(), [0, 1, 2, 3, 4].map((piece) => `film.bin#${piece}`));
});

test("after a reload the file is proposed again, refuses another file, and sends only what is missing", async () => {
  const { server, locks } = openWorld();
  const before = await new EngineTab().open();
  server.frozen = true;
  void before.start(fileOf("film.bin", 4), true);
  await until(() => server.pending.size === 3, "first pieces");
  server.thaw(2);
  await turns();
  server.abandon();
  locks?.closeTab();
  const after = await new EngineTab().open();
  await after.engine.restoreTransfers();
  const found = after.only();
  assert.deepEqual([found.state, found.name, found.place, found.spoiler, found.claimed], ["interrupted", "film.bin", "#photos", true, false]);
  assert.equal(server.puts.length, 2);
  assert.match((await after.engine.resumeWith(found.key, fileOf("court.bin", 2))) ?? "", /ne correspond pas à l'envoi interrompu/);
  assert.match((await after.engine.resumeWith(found.key, fileOf("autre.bin", 4, 2))) ?? "", /n'est pas le même fichier/);
  assert.equal(after.only().state, "interrupted");
  assert.equal(server.puts.length, 2);
  const done = after.engine.outcome(found.key);
  assert.equal(await after.engine.resumeWith(found.key, fileOf("renomme.bin", 4)), null);
  assert.equal((await done).attachment.id, "9101");
  assert.deepEqual([...server.puts].sort(), [0, 1, 2, 3].map((piece) => `film.bin#${piece}`));
  assert.equal(after.only().spoiler, true, "the veil chosen before the reload is still there");
});

test("a cancelled file leaves the server, the list and the memory, and the next one takes its turn", async () => {
  const { server, page } = openWorld();
  const tab = await new EngineTab().open();
  server.frozen = true;
  const [first, second, third] = ["a.bin", "b.bin", "c.bin"].map((name) => tab.start(fileOf(name, 2)));
  await until(() => server.pending.size === 4, "two files in flight");
  tab.engine.cancelTransfer(first.key);
  tab.engine.cancelTransfer(third.key);
  assert.equal(await first.done, "Envoi annulé");
  assert.equal(await third.done, "Envoi annulé");
  await until(() => server.calls.includes("DELETE /uploads/sessions/101"), "the server is told");
  assert.deepEqual(tab.list().map((entry) => entry.name), ["b.bin"]);
  assert.doesNotMatch(page.local.getItem(MEMORY) ?? "", /"101"/);
  server.thaw();
  assert.equal(await second.done, "9102");
  assert.equal(server.sessions.size, 0);
  assert.ok(!server.puts.some((put) => put.startsWith("c.bin")));
});

test("a full storage refuses the file with its reason and lets the queue go on", async () => {
  const { server, page } = openWorld();
  const tab = await new EngineTab().open();
  server.allowance = 1_000;
  assert.match(await tab.start(fileOf("gros.bin", 2)).done, /^Espace de stockage insuffisant : il reste/);
  assert.ok(!server.calls.includes("POST /uploads/sessions"));
  server.allowance = 1e12;
  server.refuseSession = { status: 413, code: 40063 };
  const refused = tab.start(fileOf("gros.bin", 2));
  assert.equal(await refused.done, "Espace de stockage insuffisant pour ce fichier.");
  assert.deepEqual(tab.list().map((entry) => entry.state), ["failed", "failed"]);
  assert.equal(page.local.getItem(MEMORY), null);
  server.refuseSession = null;
  assert.match(await tab.start(fileOf("petit.bin", 1)).done, /^9/);
  tab.engine.releaseTransfer(refused.key);
  assert.equal(tab.list().length, 2);
});

test("a session the server forgot says so, during a pause as well as during the sending", async () => {
  const { server, page } = openWorld();
  const tab = await new EngineTab().open();
  server.frozen = true;
  const paused = tab.start(fileOf("a.bin", 4));
  await until(() => server.pending.size === 3, "first pieces");
  tab.engine.pauseTransfer(paused.key);
  await until(() => tab.only().state === "paused", "paused");
  server.sessions.clear();
  tab.engine.resumeTransfer(paused.key);
  await until(() => tab.only().state === "failed", "failed");
  assert.equal(tab.only().error, "Cet envoi a expiré ou n'existe plus sur le serveur.");
  assert.equal(page.local.getItem(MEMORY), null);
  assert.equal(await paused.done, "Cet envoi a expiré ou n'existe plus sur le serveur.");
  const live = tab.start(fileOf("b.bin", 4));
  await until(() => server.pending.size === 3, "second file");
  server.sessions.clear();
  server.thaw();
  assert.equal(await live.done, "Cet envoi a expiré ou n'existe plus sur le serveur.");
  assert.ok(!server.calls.some((call) => call.startsWith("DELETE")), "nothing is left to delete");
  assert.equal(page.local.getItem(MEMORY), null);
});

test("an encrypted file is never written in the memory of the browser nor proposed again", async () => {
  const { server, page, locks } = openWorld();
  const tab = await new EngineTab().open();
  server.frozen = true;
  void tab.engine.startTransfer({ target: { dmId: "30" }, file: fileOf("secret.bin", 2), sealFor: "30", held: true }).done.catch(() => undefined);
  await until(() => server.pending.size > 0, "sealed pieces");
  assert.equal(tab.only().sealed, true);
  assert.equal(page.local.getItem(MEMORY), null);
  assert.deepEqual(locks?.names(), []);
  server.abandon();
  const after = await new EngineTab().open();
  await after.engine.restoreTransfers();
  assert.equal(after.list().length, 0);
});
