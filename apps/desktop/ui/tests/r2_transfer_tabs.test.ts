import assert from "node:assert/strict";
import { afterEach, mock, test } from "node:test";
import { EngineTab, MEMORY, closeWorld, fileOf, openWorld, turns, until } from "./support/transferRig.ts";
import type { World } from "./support/transferRig.ts";

afterEach(closeWorld);

const ELSEWHERE = "Cet envoi se poursuit, ou s'est terminé, dans un autre onglet.";

async function sendingInFirstTab(world: World): Promise<{ first: EngineTab; done: Promise<string>; key: number }> {
  const first = await new EngineTab().open();
  world.server.frozen = true;
  const { key, done } = first.start(fileOf("film.bin", 4));
  await until(() => world.server.pending.size === 3, "first pieces");
  world.server.thaw(1);
  await turns();
  return { first, done, key };
}

async function interruptedInTwoTabs(world: World): Promise<[EngineTab, EngineTab]> {
  const { first } = await sendingInFirstTab(world);
  world.server.abandon();
  if (world.locks === null) {
    first.tabs.letAllTransfersGo();
  } else {
    world.locks.closeTab();
  }
  const pair: [EngineTab, EngineTab] = [await new EngineTab().open(), await new EngineTab().open()];
  for (const tab of pair) {
    await tab.engine.restoreTransfers();
    assert.equal(tab.only().state, "interrupted");
  }
  return pair;
}

for (const withLocks of [true, false]) {
  const how = withLocks ? "with Web Locks" : "without Web Locks";

  test(`a second tab does not show the live upload of the first as interrupted, ${how}`, async () => {
    const world = openWorld(withLocks);
    const { done } = await sendingInFirstTab(world);
    const second = await new EngineTab().open();
    await second.engine.restoreTransfers();
    await turns();
    assert.deepEqual(second.list(), []);
    world.server.thaw();
    assert.equal(await done, "9101");
    await turns();
    assert.deepEqual(second.list(), [], "a finished upload is not proposed either");
    assert.ok(!world.server.calls.some((call) => call.startsWith("DELETE")));
  });

  test(`the tab that has the file resumes alone, and the other one says where the upload went, ${how}`, async () => {
    const world = openWorld(withLocks);
    const [left, right] = await interruptedInTwoTabs(world);
    const [waiting] = left.engine.claimTransfers("channel:20", 10);
    const told = left.engine.outcome(waiting.key).then(
      () => "sent",
      (failure: Error) => failure.message,
    );
    const done = right.engine.outcome(right.only().key);
    const both = await Promise.all([right.engine.resumeWith(right.only().key, fileOf("film.bin", 4)), told]);
    assert.deepEqual(both, [null, ELSEWHERE]);
    assert.deepEqual(left.list(), []);
    assert.equal((await done).attachment.id, "9101");
    await turns();
    assert.deepEqual([...world.server.puts].sort(), [0, 1, 2, 3].map((piece) => `film.bin#${piece}`));
    assert.deepEqual(left.list(), []);
    assert.equal(world.page.local.getItem(MEMORY), null);
  });

  test(`two tabs that resume the same upload at once never send it twice, ${how}`, async () => {
    const world = openWorld(withLocks);
    const [left, right] = await interruptedInTwoTabs(world);
    for (const tab of [left, right]) {
      tab.engine.outcome(tab.only().key).catch(() => undefined);
    }
    const answers = await Promise.all([left, right].map((tab) => tab.engine.resumeWith(tab.only().key, fileOf("film.bin", 4))));
    assert.deepEqual(answers.sort(), [ELSEWHERE, null].sort());
    await until(() => world.server.sessions.size === 0, "the upload ends");
    await turns();
    assert.deepEqual([...world.server.puts].sort(), [0, 1, 2, 3].map((piece) => `film.bin#${piece}`));
  });

  test(`a choice of spoiler and a cancellation reach the other tab, ${how}`, async () => {
    const world = openWorld(withLocks);
    const [left, right] = await interruptedInTwoTabs(world);
    const veils: boolean[] = [];
    right.engine.watchVeil(right.only().key, (spoiler) => veils.push(spoiler));
    left.engine.markTransferSpoiler(left.only().key, true);
    await until(() => right.only().spoiler, "the veil arrives");
    right.engine.markTransferSpoiler(right.only().key, false);
    await until(() => !left.only().spoiler, "and comes back");
    assert.deepEqual(veils, [true]);
    right.engine.cancelTransfer(right.only().key);
    await until(() => left.list().length === 0, "the cancellation arrives");
    await turns();
    assert.deepEqual([left.list(), right.list()], [[], []]);
    assert.equal(world.server.calls.filter((call) => call.startsWith("DELETE")).length, 1);
  });
}

test("when the tab that sends closes, the other one proposes the upload at once and finishes it", async () => {
  const world = openWorld();
  await sendingInFirstTab(world);
  const second = await new EngineTab().open();
  await second.engine.restoreTransfers();
  assert.deepEqual(second.list(), []);
  world.server.abandon();
  world.locks?.closeTab();
  await until(() => second.list().length === 1, "proposed without a reload");
  assert.equal(second.only().state, "interrupted");
  const done = second.engine.outcome(second.only().key);
  assert.equal(await second.engine.resumeWith(second.only().key, fileOf("film.bin", 4)), null);
  assert.equal((await done).attachment.id, "9101");
  assert.deepEqual([...world.server.puts].sort(), [0, 1, 2, 3].map((piece) => `film.bin#${piece}`));
});

test("a tab that never sent anything learns of an upload born after it, and takes it over", async () => {
  const world = openWorld();
  const quiet = await new EngineTab().enter();
  await sendingInFirstTab(world);
  await until(() => {
    let loaded = false;
    quiet.store.transferEngineLoaded.subscribe((value) => (loaded = value))();
    return loaded;
  }, "the engine loads by itself");
  await quiet.open();
  await turns();
  assert.deepEqual(quiet.list(), []);
  world.server.abandon();
  world.locks?.closeTab();
  await until(() => quiet.list().length === 1, "proposed");
});

test("a file already received is proposed by one tab only, and by the other once that one is closed", async () => {
  const world = openWorld();
  const [left, right] = await interruptedInTwoTabs(world);
  for (const tab of [left, right]) {
    tab.engine.outcome(tab.only().key).catch(() => undefined);
  }
  const [session] = world.server.sessions.values();
  session.state = "done";
  session.attachment = { id: "9101", filename: "film.bin", spoiler: false };
  const third = await new EngineTab().open();
  const fourth = await new EngineTab().open();
  await Promise.all([third.engine.restoreTransfers(), fourth.engine.restoreTransfers()]);
  assert.deepEqual([...third.list(), ...fourth.list()].map((entry) => entry.state), ["done"]);
  const [owner, other] = third.list().length === 1 ? [third, fourth] : [fourth, third];
  world.locks?.closeTab();
  await until(() => other.list().length === 1, "taken over");
  other.engine.releaseTransfer(other.only().key);
  assert.equal(world.page.local.getItem(MEMORY), null);
  assert.equal(owner.list().length, 1);
});

test("without Web Locks, a tab that closes frees its upload, and one that crashes does so within 90 seconds", async () => {
  const world = openWorld(false);
  const { first, key } = await sendingInFirstTab(world);
  const { LEASES_KEY, LEASE_MS, LEASE_RENEW_MS } = first.tabs;
  assert.ok(LEASE_MS > 60_000 + LEASE_RENEW_MS, "a hidden tab, whose timers run once a minute, keeps its upload");
  world.page.window.dispatchEvent(new Event("pagehide"));
  assert.equal(world.page.local.getItem(LEASES_KEY), null);
  world.page.window.dispatchEvent(new Event("pageshow"));
  assert.match(world.page.local.getItem(LEASES_KEY) ?? "", /"101"/);
  first.engine.pauseTransfer(key);
  await turns();
  const second = await new EngineTab().open();
  assert.deepEqual([...(await second.tabs.heldElsewhere())], ["101"]);
  mock.timers.enable({ apis: ["Date"], now: Date.now() + LEASE_MS + 1 });
  try {
    assert.deepEqual([...(await second.tabs.heldElsewhere())], []);
    await second.engine.restoreTransfers();
    assert.equal(second.only().state, "interrupted");
  } finally {
    mock.timers.reset();
    first.tabs.letAllTransfersGo();
  }
});
