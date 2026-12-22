import assert from "node:assert/strict";
import { mock, test } from "node:test";
import { PREKEY_ID_MAX, RANDOM_PREKEY_IDS, randomPrekeyIds } from "../src/lib/e2ee.ts";
import { DAY_MS, FakeServer, person } from "./support/secretServer.ts";
import type { Clock, Person } from "./support/secretServer.ts";
import { Browser, mismatched } from "./support/secretTab.ts";
import type { Code, Message, SecretTab } from "./support/secretTab.ts";

type Target = { server: FakeServer; clock: Clock; bob: Person; browser: Browser };

let friends = 0;

async function target(ascending = false): Promise<Target> {
  const server = new FakeServer(ascending);
  const clock = { now: 1_000 * DAY_MS };
  const bob = await person("2002");
  return { server, clock, bob, browser: new Browser(server, bob, clock) };
}

async function started(at: Target, code: Code): Promise<SecretTab> {
  at.browser.restart();
  const tab = await at.browser.tab(code);
  await tab.setUp();
  return tab;
}

function published(at: Target, tab: SecretTab): { ids: number[]; high: number } {
  const stock = at.server.devices.get("2002")?.get(tab.device?.id ?? "");
  return { ids: (stock?.opks ?? []).map((opk) => opk.id), high: stock?.high ?? 0 };
}

function held(at: Target): number[] {
  return at.browser.rows("prekeys").filter((row) => row.kind === "opk").map((row) => Number(row.id));
}

function privateHalves(at: Target): Map<string, string> {
  return new Map(at.browser.rows("prekeys").map((row) => [String(row.key), (row.pair as { publicJwk: { x: string } }).publicJwk.x]));
}

async function firstMessages(at: Target, count: number): Promise<Message[]> {
  const messages: Message[] = [];
  for (let index = 0; index < count; index += 1) {
    friends += 1;
    const friend = await new Browser(at.server, await person(String(10_000 + friends)), at.clock).tab();
    await friend.setUp();
    messages.push(await friend.send(at.bob, `bonjour ${friends}`));
  }
  return messages;
}

async function opensAll(tab: SecretTab, messages: Message[]): Promise<void> {
  for (const message of messages) {
    assert.match(await tab.open(message), /^bonjour \d+$/);
  }
}

test("a device publishes ids drawn at random, and a refill falls among the earlier ones", async () => {
  const at = await target();
  const tab = await started(at, "current");
  const first = published(at, tab).ids;
  assert.equal(new Set(first).size, 30);
  assert.ok(first.every((id) => id >= 1 && id < 2 ** 30), "half of the possible ids stay free for an older client");
  assert.notDeepEqual(first, [...first].sort((left, right) => left - right));
  assert.ok(first.filter((id) => first.includes(id + 1)).length < 3, "ids do not follow one another");
  const top = Math.max(...first);
  await opensAll(tab, await firstMessages(at, 21));
  assert.equal(published(at, tab).ids.length, 9);
  await tab.topUp();
  const refilled = published(at, tab).ids;
  const added = refilled.filter((id) => !first.includes(id));
  assert.equal(added.length, 21);
  assert.ok(added.some((id) => id < top), "new ids are not all above the ones already handed out");
  assert.deepEqual([...held(at)].sort(), [...refilled].sort(), "every published id has its private half, and only those");
  assert.equal(mismatched(at.browser), 0);
});

test("an id already held or already drawn is never used again", async () => {
  const at = await target();
  const tab = await started(at, "current");
  const real = globalThis.crypto.getRandomValues.bind(globalThis.crypto);
  const draws = [0, RANDOM_PREKEY_IDS, 17, 17 + RANDOM_PREKEY_IDS, 42, 42, 42 + 2 * RANDOM_PREKEY_IDS, 5, 4_294_967_295];
  const stub = mock.method(globalThis.crypto, "getRandomValues", (values: Uint32Array<ArrayBuffer>) => {
    const next = values instanceof Uint32Array ? draws.shift() : undefined;
    if (next === undefined) {
      return real(values);
    }
    values[0] = next;
    return values;
  });
  try {
    assert.deepEqual(randomPrekeyIds(3, [17]), [42, 5, RANDOM_PREKEY_IDS - 1]);
    assert.equal(draws.length, 0);
    const before = privateHalves(at);
    const stock = at.server.devices.get("2002")?.get(tab.device?.id ?? "");
    const gone = stock?.opks.splice(0, 21).map((opk) => opk.id) ?? [];
    draws.push(...gone, 77);
    assert.equal((await tab.topUp()).one_time_prekeys, 30);
    assert.equal(draws.length, 0);
    const after = privateHalves(at);
    assert.ok([...before].every(([key, half]) => after.get(key) === half), "a private half waiting for its message is never replaced");
    assert.ok(published(at, tab).ids.includes(77));
  } finally {
    stub.mock.restore();
  }
  assert.deepEqual(randomPrekeyIds(0, []), []);
});

test("a device that is not updated goes on publishing, receiving and using its prekeys", async () => {
  const at = await target();
  const tab = await started(at, "previous");
  assert.deepEqual(published(at, tab).ids, Array.from({ length: 30 }, (_, index) => index + 1));
  for (const high of [51, 72, 93]) {
    await opensAll(tab, await firstMessages(at, 21));
    const stock = await tab.topUp();
    assert.equal(stock.one_time_prekeys, 30);
    assert.equal(stock.highest_one_time_prekey_id, high, "its ids still go up by one");
    assert.equal(mismatched(at.browser), 0);
  }
  await opensAll(tab, await firstMessages(at, 32));
  assert.equal(published(at, tab).ids.length, 0, "and the signed prekey alone answers once the stock is empty");
});

test("a device keeps its earlier prekeys when it is updated, goes back, and is updated again", async () => {
  const at = await target();
  let tab = await started(at, "previous");
  const waiting = await firstMessages(at, 12);
  let high = 0;
  for (const code of ["current", "previous", "current", "previous"] as const) {
    const late = await firstMessages(at, 10);
    const before = held(at);
    const last = Math.max(high, ...before);
    tab = await started(at, code);
    await tab.topUp();
    const stock = published(at, tab);
    assert.equal(stock.ids.length, 30, `${code} refills the stock`);
    assert.ok(stock.high > high, "the mark always moves");
    assert.ok(before.every((id) => held(at).includes(id)), "a refill never erases a private half that may still be needed");
    const added = stock.ids.filter((id) => !before.includes(id));
    const next = added.map((_, index) => last + index + 1);
    (code === "previous" ? assert.deepEqual : assert.notDeepEqual)(added, next);
    assert.equal(mismatched(at.browser), 0);
    high = stock.high;
    await opensAll(tab, late);
    await opensAll(tab, await firstMessages(at, 12));
  }
  await opensAll(tab, waiting);
});

test("an updated device on a server that is not updated keeps ids that go up", async () => {
  const at = await target(true);
  const tab = await started(at, "current");
  assert.deepEqual(published(at, tab).ids, Array.from({ length: 30 }, (_, index) => index + 1));
  await opensAll(tab, await firstMessages(at, 21));
  const stock = await tab.topUp();
  assert.equal(stock.highest_one_time_prekey_id, 51);
  await opensAll(tab, await firstMessages(at, 30));
  assert.equal(mismatched(at.browser), 0);
});

test("an answer lost while publishing, or a second tab without locks, never leaves a key without its private half", async () => {
  const at = await target();
  let tab = await started(at, "current");
  at.server.devices.get("2002")?.get(tab.device?.id ?? "")?.opks.splice(0, 21);
  const publish = tab.engine.api.publishPrekeys;
  let bodies = 0;
  tab.engine.api.publishPrekeys = async (deviceId, body) => {
    bodies += 1;
    await publish(deviceId, body);
    throw new TypeError("Failed to fetch");
  };
  await assert.rejects(tab.topUp());
  tab.engine.api.publishPrekeys = publish;
  assert.equal((await tab.topUp()).one_time_prekeys, 30);
  assert.equal(bodies, 1, "the stock is full: nothing is sent again");
  assert.equal(mismatched(at.browser), 0);

  at.server.devices.get("2002")?.get(tab.device?.id ?? "")?.opks.splice(0, 21);
  const twin = await new Browser(at.server, at.bob, at.clock, at.browser.disk).tab();
  await twin.load();
  const outcomes = await Promise.allSettled([tab.topUp(), twin.topUp()]);
  assert.ok(outcomes.some((outcome) => outcome.status === "fulfilled"));
  assert.equal(published(at, tab).ids.length, 30, "one of the two requests is refused as a whole");
  assert.equal(mismatched(at.browser), 0);
  tab = await started(at, "current");
  await opensAll(tab, await firstMessages(at, 30));
});

test("a device at the last possible id still renews its signed prekey", async () => {
  for (const ascending of [false, true]) {
    const at = await target(ascending);
    const tab = await started(at, "current");
    const stock = at.server.devices.get("2002")?.get(tab.device?.id ?? "");
    stock?.opks.splice(0);
    Object.assign(stock ?? {}, { high: PREKEY_ID_MAX });
    at.clock.now += 8 * DAY_MS;
    const left = await tab.topUp();
    assert.equal(left.one_time_prekeys, 0);
    assert.equal(left.signed_prekey_id, 2);
    await opensAll(tab, await firstMessages(at, 2));
  }
});
