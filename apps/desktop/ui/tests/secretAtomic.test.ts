import assert from "node:assert/strict";
import { test } from "node:test";
import { decodeBase64url, encodeBase64url } from "../src/lib/e2ee.ts";
import { removeDevice } from "../src/lib/secretEngine.ts";
import { FakeDisk } from "./support/indexedDb.ts";
import { DAY_MS, FakeServer, person } from "./support/secretServer.ts";
import type { Clock, Person } from "./support/secretServer.ts";
import { Browser, cutAt, mismatched, outline } from "./support/secretTab.ts";
import type { Code, Message, SecretTab } from "./support/secretTab.ts";

const STORES = ["devices", "prekeys", "sessions", "opened", "replays", "floors"];

type World = { server: FakeServer; clock: Clock; alice: Person; bob: Person; a: Browser; b: Browser; from: SecretTab; to: SecretTab };

async function world(code: Code = "current"): Promise<World> {
  const server = new FakeServer();
  const clock = { now: 1_000 * DAY_MS };
  const alice = await person("2001");
  const bob = await person("2002");
  const a = new Browser(server, alice, clock);
  const b = new Browser(server, bob, clock);
  const from = await a.tab(code);
  await from.setUp();
  const to = await b.tab(code);
  await to.setUp();
  return { server, clock, alice, bob, a, b, from, to };
}

function onCopy(browser: Browser): Browser {
  return new Browser(browser.server, browser.owner, browser.clock, browser.disk.copy());
}

async function loaded(browser: Browser, code: Code = "current"): Promise<SecretTab> {
  const tab = await browser.tab(code);
  await tab.load();
  return tab;
}

function everything(browser: Browser): Record<string, Record<string, unknown>[]> {
  return Object.fromEntries(STORES.map((name) => [name, browser.rows(name)]));
}

function resent(message: Message): Message {
  return { ...message, id: String(BigInt(message.id) + (9_000n << 22n)) };
}

function ratchetSlot(message: Message, deviceId: string): string {
  const entry = message.sealed.keys.find((candidate) => candidate.device_id === deviceId);
  const header = decodeBase64url(entry?.header ?? "") ?? new Uint8Array();
  return Buffer.from(header.slice(2, 91)).toString("hex");
}

type Reception = { name: string; message: Message; next: Message; text: string; oneTime: boolean };

async function receptions(at: World): Promise<{ base: Browser; cases: Reception[] }> {
  const first = await at.from.send(at.bob, "premier");
  const second = await at.from.send(at.bob, "deuxième");
  const unread = onCopy(at.b);
  await at.to.open(first);
  await at.to.open(second);
  const reply = await at.to.send(at.alice, "réponse");
  await at.from.open(reply);
  const skipped = await at.from.send(at.bob, "sauté");
  const turned = await at.from.send(at.bob, "après la réponse");
  const later = await at.from.send(at.bob, "suite");
  const settled = onCopy(at.b);
  const ahead = onCopy(at.b);
  const tab = await loaded(ahead);
  assert.equal(await tab.open(turned), "après la réponse");
  return {
    base: unread,
    cases: [
      { name: "first message of a session", message: first, next: second, text: "premier", oneTime: true, disk: unread },
      { name: "message after a reply", message: turned, next: later, text: "après la réponse", oneTime: false, disk: settled },
      { name: "late message overtaken by another", message: skipped, next: later, text: "sauté", oneTime: false, disk: ahead },
    ] as (Reception & { disk: Browser })[],
  };
}

async function interruptions(at: World, code: Code): Promise<{ tried: number; lost: string[] }> {
  const { cases } = await receptions(at);
  const lost: string[] = [];
  let tried = 0;
  for (const entry of cases as (Reception & { disk: Browser })[]) {
    for (let step = 0; ; step += 1) {
      const trial = onCopy(entry.disk);
      const halves = trial.rows("prekeys").length;
      const tab = await loaded(trial, code);
      const outcome = await cutAt(trial, step, () => tab.open(entry.message));
      if (outcome !== "cut") {
        assert.equal(outcome, entry.text);
        break;
      }
      tried += 1;
      trial.restart();
      const again = await loaded(trial, code);
      const reopened = await again.open(entry.message);
      if (reopened !== entry.text) {
        lost.push(`${entry.name}, cut before step ${step}: ${reopened}`);
        continue;
      }
      assert.equal(await again.open(resent(entry.message)), "<replayed>", `${entry.name}: refused under another id after a cut before step ${step}`);
      assert.equal(await again.open(entry.next), entry.next === later(entry) ? "suite" : "deuxième");
      assert.equal(trial.rows("prekeys").length, halves - (entry.oneTime ? 1 : 0), "only the private half that was used is erased");
    }
  }
  return { tried, lost };
}

function later(entry: Reception): Message | null {
  return entry.oneTime ? null : entry.next;
}

test("a tab closed at any point while a message arrives never loses it nor lets it be replayed", async () => {
  const { tried, lost } = await interruptions(await world(), "current");
  assert.ok(tried >= 24, `every read, write and commit is interrupted once (${tried})`);
  assert.deepEqual(lost, []);
});

test("the previous code did lose messages under the same interruptions", async () => {
  const { lost } = await interruptions(await world(), "previous");
  assert.ok(lost.length >= 6, `the interruptions reach the unprotected window (${lost.length})`);
});

test("a forged message is refused without an exception nor a change on the disk", async () => {
  const at = await world();
  const { cases } = await receptions(at);
  let forged = 0;
  for (const entry of cases as (Reception & { disk: Browser })[]) {
    const trial = onCopy(entry.disk);
    const tab = await loaded(trial);
    await tab.list(at.alice);
    const before = everything(trial);
    const own = tab.device?.id ?? "";
    const target = entry.message.sealed.keys.find((candidate) => candidate.device_id === own);
    const header = decodeBase64url(target?.header ?? "") ?? new Uint8Array();
    const wrapped = decodeBase64url(target?.key ?? "") ?? new Uint8Array();
    const altered = (bytes: Uint8Array, at: number, value: number): string => {
      const copy = new Uint8Array(bytes);
      copy[at] = value;
      return encodeBase64url(copy);
    };
    const keys = (change: { header?: string; key?: string }) => entry.message.sealed.keys.map((candidate) => (candidate.device_id === own ? { ...candidate, ...change } : candidate));
    const variants = [
      ...Array.from(header, (byte, index) => ({ keys: keys({ header: altered(header, index, byte ^ 0xff) }) })),
      ...Array.from(wrapped, (byte, index) => ({ keys: keys({ key: altered(wrapped, index, byte ^ 1) }) })).slice(0, 4),
      { keys: keys({ header: encodeBase64url(header.slice(0, 40)) }) },
      { keys: keys({ header: "" }) },
      { keys: keys({ key: "" }) },
      { nonce: encodeBase64url(new Uint8Array(3)) },
      { nonce: "*" },
      { ciphertext: encodeBase64url(new Uint8Array(1)) },
      { sender_device_id: own },
      { sender_key_id: "0".repeat(16) },
    ];
    for (const variant of variants) {
      const message = { ...entry.message, sealed: { ...entry.message.sealed, ...variant } };
      assert.match(await tab.open(message), /^<(failed|absent)>$/);
      forged += 1;
    }
    assert.deepEqual(everything(trial), before);
    assert.equal(await tab.open(entry.message), entry.text, "the genuine message still opens");
  }
  assert.ok(forged > 300, `every byte of the header is altered (${forged})`);
});

test("a refused write leaves the disk untouched and the message opens once there is room", async () => {
  const at = await world();
  const { cases } = await receptions(at);
  for (const entry of cases as (Reception & { disk: Browser })[]) {
    for (const refusal of ["sessions", "replays", "opened", "commit"]) {
      const trial = onCopy(entry.disk);
      const tab = await loaded(trial);
      await tab.list(at.alice);
      const before = everything(trial);
      trial.disk.refusePut = (store) => store === refusal;
      trial.disk.refuseCommit = () => refusal === "commit";
      await assert.rejects(tab.open(entry.message), /espace de stockage de cet appareil est plein/);
      assert.deepEqual(everything(trial), before, `${entry.name}: nothing is written when ${refusal} is refused`);
      trial.disk.refusePut = null;
      trial.disk.refuseCommit = null;
      assert.equal(await tab.open(entry.message), entry.text, `${entry.name}: opens after ${refusal} was refused`);
      assert.equal(await tab.open(resent(entry.message)), "<replayed>");
    }
  }
});

test("a send that cannot be recorded never leaves, and the next one opens", async () => {
  const at = await world();
  await at.to.open(await at.from.send(at.bob, "bonjour"));
  for (const refusal of ["sessions", "opened", "commit"]) {
    await at.from.list(at.bob);
    const before = everything(at.a);
    at.a.disk.refusePut = (store) => store === refusal;
    at.a.disk.refuseCommit = () => refusal === "commit";
    await assert.rejects(at.from.seal(at.bob, "refusé"), /espace de stockage de cet appareil est plein/);
    assert.deepEqual(everything(at.a), before, `nothing is written when ${refusal} is refused`);
    at.a.disk.refusePut = null;
    at.a.disk.refuseCommit = null;
    assert.equal(await at.to.open(await at.from.send(at.bob, `après ${refusal}`)), `après ${refusal}`);
  }
});

test("a tab closed at any point while sending keeps one copy of the text, erased with its message", async () => {
  const at = await world();
  await at.to.open(await at.from.send(at.bob, "bonjour"));
  let tried = 0;
  for (let step = 0; ; step += 1) {
    const trial = onCopy(at.a);
    const tab = await loaded(trial);
    let posted: Message | null = null;
    const outcome = await cutAt(trial, step, async () => {
      posted = await tab.seal(at.bob, "envoyé");
      await tab.record(posted);
      return "done";
    });
    if (outcome !== "cut") {
      break;
    }
    tried += 1;
    trial.restart();
    const again = await loaded(trial);
    const reader = await loaded(onCopy(at.b));
    if (posted !== null) {
      const message = posted as Message;
      assert.equal(await again.open(message), "envoyé", `the sender still reads its message after a cut before step ${step}`);
      assert.equal(await reader.open(message), "envoyé");
      assert.equal(Object.values(trial.texts()).filter((text) => text === "envoyé").length, 1, "one copy of the text is kept");
      await again.forget([message]);
    }
    assert.ok(!Object.values(trial.texts()).includes("envoyé") || posted === null, "no copy outlives the deleted message");
    const next = await again.send(at.bob, "suivant");
    assert.equal(await reader.open(next), "suivant", `the conversation goes on after a cut before step ${step}`);
    if (posted !== null) {
      assert.notEqual(ratchetSlot(posted, at.to.device?.id ?? ""), ratchetSlot(next, at.to.device?.id ?? ""), "a message key is used once");
    }
  }
  assert.ok(tried >= 8, `every read, write and commit is interrupted once (${tried})`);
});

test("a power cut right after a send never makes two messages share a key", async () => {
  const at = await world();
  await at.to.open(await at.from.send(at.bob, "bonjour"));
  const first = await at.from.seal(at.bob, "parti");
  at.a.disk.losePower();
  at.a.restart();
  const back = await loaded(at.a);
  const second = await back.send(at.bob, "après la coupure");
  const device = at.to.device?.id ?? "";
  assert.notEqual(ratchetSlot(first, device), ratchetSlot(second, device));
  assert.equal(await at.to.open(first), "parti");
  assert.equal(await at.to.open(second), "après la coupure");
  assert.equal(await back.open(first), "parti", "the text of the message that left is still there");
});

test("a power cut after publishing keys never leaves a public half without its private half", async () => {
  const server = new FakeServer();
  const browser = new Browser(server, await person("2001"), { now: 1_000 * DAY_MS });
  const tab = await browser.tab();
  const device = await tab.setUp();
  browser.disk.losePower();
  browser.restart();
  const back = await browser.tab();
  assert.equal((await back.load()).id, device.id, "the device key survives");
  assert.equal(mismatched(browser), 0);
  assert.equal(browser.rows("prekeys").length, 31);
});

test("a device being set up can be interrupted anywhere and still ends up usable and listed once", async () => {
  let tried = 0;
  const friend = await person("2002");
  for (let step = 0; ; step += 1) {
    const server = new FakeServer();
    const clock = { now: 1_000 * DAY_MS };
    const browser = new Browser(server, await person("2001"), clock);
    const tab = await browser.tab();
    if ((await cutAt(browser, step, () => tab.setUp())) !== "cut") {
      break;
    }
    tried += 1;
    browser.restart();
    const back = await browser.tab();
    await back.setUp();
    assert.equal((await back.list(browser.owner)).devices.length, 1, `one device after a cut before step ${step}`);
    assert.equal(mismatched(browser), 0, `every published key has its private half after a cut before step ${step}`);
    const other = await new Browser(server, friend, clock).tab();
    await other.setUp();
    assert.equal(await back.open(await other.send(browser.owner, "bienvenue")), "bienvenue");
  }
  assert.ok(tried >= 40, `every read, write and commit is interrupted once (${tried})`);
});

test("a device removed then added again drops the sessions of the old one, keeps its texts and still writes and reads", async () => {
  const at = await world();
  const before = await at.from.send(at.bob, "avant");
  assert.equal(await at.to.open(before), "avant");
  assert.equal(await at.from.open(await at.to.send(at.alice, "réponse")), "réponse");
  const old = at.a.rows("devices")[0].id as string;
  const other = await new Browser(at.server, at.alice, at.clock).tab();
  await other.setUp();
  await removeDevice(other.engine, at.alice.signing, at.alice.identityKeyId, old);
  await assert.rejects(at.from.setUp(), /retiré de votre liste/);
  assert.equal(at.a.rows("sessions").length, 1, "nothing is erased before the user asks for it");
  const halves = (): string[] => at.a.rows("prekeys").map((row) => JSON.stringify(row.pair));
  const known = new Set(halves());
  assert.ok(known.size > 1, "each half can be told apart");
  const again = await at.from.setUp(true);
  assert.notEqual(again.id, old);
  assert.deepEqual(at.a.rows("sessions"), []);
  assert.deepEqual(halves().filter((half) => known.has(half)), [], "the private halves of the old device are erased");
  assert.deepEqual(Object.values(at.a.texts()).sort(), ["avant", "réponse"]);
  const after = await at.from.send(at.bob, "après");
  assert.equal(await at.to.open(after), "après");
  assert.equal(await other.open(after), "après");
  assert.equal(await at.from.open(await at.to.send(at.alice, "reçu")), "reçu");
});

test("two tabs that receive the same message both show it, and the conversation goes on from either", async () => {
  for (const other of ["current", "previous"] as Code[]) {
    const at = await world();
    const second = await loaded(at.b, other);
    for (const text of ["un", "deux", "trois"]) {
      const message = await at.from.send(at.bob, text);
      assert.deepEqual(await Promise.all([at.to.open(message), second.open(message)]), [text, text]);
      const replies = await Promise.all([at.to.send(at.alice, `${text} premier onglet`), second.send(at.alice, `${text} second onglet`)]);
      assert.deepEqual([await at.from.open(replies[0]), await at.from.open(replies[1])], [`${text} premier onglet`, `${text} second onglet`]);
    }
    assert.equal(at.b.rows("replays").length, 3);
    assert.deepEqual([...at.b.locks.names], ["rcord-e2ee-v3:2002"], "both versions wait for each other on the same lock");
  }
});

test("closing one of two tabs in the middle of its work never harms the other", async () => {
  const at = await world();
  await at.to.open(await at.from.send(at.bob, "bonjour"));
  const message = await at.from.send(at.bob, "à deux");
  const next = await at.from.send(at.bob, "suite");
  let tried = 0;
  for (let step = 0; ; step += 1) {
    const trial = onCopy(at.b);
    const closing = await loaded(trial);
    const staying = await loaded(trial);
    let kept: Promise<string> = Promise.resolve("");
    const outcome = await cutAt(
      trial,
      step,
      () => {
        const closed = closing.open(message);
        kept = staying.open(message);
        return Promise.all([closed, kept]);
      },
      () => closing.close(),
    );
    if (outcome !== "cut") {
      break;
    }
    tried += 1;
    assert.equal(await kept, "à deux", `the other tab shows the message when the first closes before step ${step}`);
    assert.equal(await staying.open(next), "suite");
  }
  assert.ok(tried >= 11, `the first tab is closed at every point (${tried})`);
});

test("a message delivered twice or again after a reconnection opens once and reads the same", async () => {
  const at = await world();
  const message = await at.from.send(at.bob, "une seule fois");
  assert.deepEqual(await Promise.all([at.to.open(message), at.to.open(message)]), ["une seule fois", "une seule fois"]);
  const consumed = everything(at.b);
  assert.equal(await at.to.open(message), "une seule fois");
  at.b.restart();
  const back = await loaded(at.b);
  assert.equal(await back.open(message), "une seule fois", "the text survives a new connection");
  assert.deepEqual(everything(at.b), consumed, "a second delivery changes nothing on the disk");
  assert.equal(await back.open(resent(message)), "<replayed>");
  assert.equal(await back.open(await at.from.send(at.bob, "ensuite")), "ensuite");
});

test("a base written by the previous version keeps every conversation, and that version can read it back", async () => {
  const at = await world("previous");
  const read: [Message, string][] = [];
  for (let round = 0; round < 3; round += 1) {
    const sent = await at.from.send(at.bob, `alice ${round}`);
    assert.equal(await at.to.open(sent), `alice ${round}`);
    const back = await at.to.send(at.alice, `bob ${round}`);
    assert.equal(await at.from.open(back), `bob ${round}`);
    read.push([sent, `alice ${round}`], [back, `bob ${round}`]);
  }
  const waiting = [await at.from.send(at.bob, "en attente 1"), await at.from.send(at.bob, "en attente 2"), await at.from.send(at.bob, "en attente 3")];
  const unanswered = await at.to.seal(at.alice, "réponse du serveur jamais reçue");
  at.a.restart();
  at.b.restart();
  const alice = await loaded(at.a);
  const bob = await loaded(at.b);
  await alice.setUp();
  await bob.setUp();
  assert.equal(at.server.lists.get("2002")?.version, 1, "the device already there is kept");
  for (const [message, text] of read) {
    assert.equal(await bob.open(message), text, "a message opened before the update is still readable");
    assert.equal(await alice.open(message), text);
  }
  assert.equal(await bob.open(waiting[1]), "en attente 2", "messages received before the update open in any order");
  assert.equal(await bob.open(waiting[0]), "en attente 1");
  assert.equal(await bob.open(unanswered), "réponse du serveur jamais reçue", "a message sent just before the update keeps its text");
  assert.equal(await alice.open(unanswered), "réponse du serveur jamais reçue");
  const fresh = await alice.send(at.bob, "nouvelle version");
  assert.equal(await bob.open(fresh), "nouvelle version");
  const answer = await bob.send(at.alice, "réponse nouvelle version");
  assert.equal(await alice.open(answer), "réponse nouvelle version");
  at.a.restart();
  at.b.restart();
  const oldAlice = await loaded(at.a, "previous");
  const oldBob = await loaded(at.b, "previous");
  assert.equal(await oldBob.open(fresh), "nouvelle version", "the previous version reads what the new one wrote");
  assert.equal(await oldBob.open(waiting[2]), "en attente 3");
  assert.equal(await oldAlice.open(await oldBob.send(at.alice, "retour en arrière")), "retour en arrière");
  assert.equal(await oldBob.open(await oldAlice.send(at.bob, "aller")), "aller");
});

test("both versions store the same rows", async () => {
  const shapes = async (code: Code): Promise<Record<string, unknown>> => {
    const at = await world(code);
    const first = await at.from.send(at.bob, "un");
    await at.to.open(first);
    await at.from.open(await at.to.send(at.alice, "deux"));
    await at.to.open(resent(first));
    assert.equal(at.b.disk.databases.get("rcord-e2ee-v3")?.version, 1);
    return Object.fromEntries(STORES.map((name) => [name, [...new Set(at.b.rows(name).map((row) => JSON.stringify(outline(row))))].sort()]));
  };
  assert.deepEqual(await shapes("current"), await shapes("previous"));
});

test("a message half written by the previous version stays lost but harms nothing else", async () => {
  const at = await world("previous");
  const opened = await at.from.send(at.bob, "déjà lu");
  await at.to.open(opened);
  await at.from.open(await at.to.send(at.alice, "réponse"));
  const broken = await at.from.send(at.bob, "coupé");
  const next = await at.from.send(at.bob, "suivant");
  let halves = 0;
  for (let step = 0; ; step += 1) {
    const trial = onCopy(at.b);
    const tab = await loaded(trial, "previous");
    if ((await cutAt(trial, step, () => tab.open(broken))) !== "cut") {
      break;
    }
    trial.restart();
    const updated = await loaded(trial);
    await updated.setUp();
    halves += (await updated.open(broken)) === "<failed>" ? 1 : 0;
    assert.equal(await updated.open(opened), "déjà lu");
    assert.equal(await updated.open(next), "suivant", `the conversation goes on from the state left before step ${step}`);
    assert.equal(await updated.open(await at.from.send(at.bob, "encore")), "encore");
  }
  assert.ok(halves >= 2, `half written states are covered (${halves})`);
});

test("two signals of a low stock at once never publish a key whose private half is lost", async () => {
  for (const tabs of [1, 2]) {
    const at = await world();
    const second = tabs === 1 ? at.to : await loaded(at.b);
    const published = at.server.devices.get("2002")?.get(at.to.device?.id ?? "");
    published?.opks.splice(0, 21);
    at.clock.now += 8 * DAY_MS;
    const stocks = await Promise.all([at.to.topUp(), second.topUp(), at.to.topUp()]);
    assert.deepEqual(stocks.map((stock) => stock.one_time_prekeys), [30, 30, 30], "the second signal finds the stock already full");
    assert.equal(mismatched(at.b), 0, `every published key opens with ${tabs} tab(s)`);
    for (let index = 0; index < 30; index += 1) {
      const friend = await new Browser(at.server, await person(String(3_000 + index)), at.clock).tab();
      await friend.setUp();
      assert.equal(await at.to.open(await friend.send(at.bob, `ami ${index}`)), `ami ${index}`);
    }
  }
});

test("the previous code published keys whose private half was already overwritten", async () => {
  const at = await world("previous");
  at.server.devices.get("2002")?.get(at.to.device?.id ?? "")?.opks.splice(0, 21);
  await Promise.allSettled([at.to.topUp(), at.to.topUp()]);
  assert.equal(mismatched(at.b), 21);
});

test("a device away for three weeks still opens the first message of a session started meanwhile", async () => {
  const at = await world();
  at.clock.now += 10 * DAY_MS;
  const message = await at.from.send(at.bob, "pendant votre absence");
  at.clock.now += 11 * DAY_MS;
  at.b.restart();
  const back = await at.b.tab();
  await back.setUp();
  assert.equal(await back.open(message), "pendant votre absence");
  const old = at.b.rows("prekeys").filter((row) => row.kind === "spk").length;
  assert.equal(old, 2, "the replaced signed prekey is kept for late messages");
  at.clock.now += 14 * DAY_MS;
  await back.topUp();
  assert.ok(at.b.rows("prekeys").filter((row) => row.kind === "spk").every((row) => Number(row.createdAt) > 1_000 * DAY_MS), "and erased two weeks after its replacement");
});

test("two tabs that verify different device lists keep the highest version", async () => {
  const at = await world();
  const lists = [];
  for (let tablet = 0; tablet < 2; tablet += 1) {
    await (await new Browser(at.server, at.alice, at.clock, new FakeDisk()).tab()).setUp();
    const past = new FakeServer();
    past.lists = new Map(at.server.lists);
    lists.push(past);
  }
  for (const order of [lists, [...lists].reverse()]) {
    const trial = onCopy(at.b);
    const tabs = [await loaded(trial), await loaded(trial)];
    await Promise.all(tabs.map((tab, index) => tab.listFrom(order[index], at.alice)));
    const floor = trial.rows("floors").find((row) => String(row.key).startsWith("2002:2001:"))?.value as { version: number };
    assert.equal(floor.version, 3);
    assert.equal(await tabs[0].listFrom(lists[0], at.alice), null, "the older list is refused afterwards");
    assert.ok((await tabs[1].listFrom(lists[1], at.alice)) !== null);
  }
  const known = (await at.to.engine.store.device("2002"))?.id ?? "";
  for (const versions of [[7, 6], [6, 7]]) {
    const trial = onCopy(at.b);
    const stores = [(await loaded(trial)).engine.store, (await loaded(trial)).engine.store];
    const raised = await Promise.all(versions.map((version, index) => stores[index].raiseFloor("2002", `2001:${known}`, { version, signingKeyId: "clé" })));
    const floor = trial.rows("floors").find((row) => row.key === `2002:2001:${known}`)?.value as { version: number };
    assert.equal(floor.version, 7, "a lower version read at the same time never wins");
    assert.deepEqual(raised, versions[0] === 7 ? [true, false] : [true, true]);
  }
});

test("an ephemeral text whose answer never came is purged, an ordinary one is kept", async () => {
  const at = await world();
  const brief = await at.from.seal(at.bob, "éphémère", 60);
  const lasting = await at.from.seal(at.bob, "durable");
  const store = at.from.engine.store;
  const nowSecs = Math.floor(at.clock.now / 1000);
  assert.equal(await store.purgeOpened("2001", nowSecs + 60), 0, "nothing is purged while the message can still arrive");
  assert.equal(await store.purgeOpened("2001", nowSecs + 3_600), 1);
  assert.deepEqual(Object.values(at.a.texts()), ["durable"]);
  assert.equal(await at.from.open(lasting), "durable");
  assert.equal(await at.from.open(brief), "<absent>");
});

test("an ephemeral text whose outcome is unknown still goes at its own time, not a month later", async () => {
  const at = await world();
  await at.from.doubt(await at.from.seal(at.bob, "éphémère", 60));
  assert.deepEqual(Object.values(at.a.texts()), ["éphémère"]);
  const nowSecs = Math.floor(at.clock.now / 1000);
  assert.equal(await at.from.engine.store.purgeOpened("2001", nowSecs + 3_600), 1);
  assert.deepEqual(Object.values(at.a.texts()), []);
});

test("a send whose outcome is unknown keeps its text for a month, a refused one keeps nothing", async () => {
  const at = await world();
  const unsure = await at.from.seal(at.bob, "peut-être parti");
  await at.from.doubt(unsure);
  const refused = await at.from.seal(at.bob, "refusé par le serveur");
  await at.from.drop(refused);
  assert.deepEqual(Object.values(at.a.texts()), ["peut-être parti"]);
  const store = at.from.engine.store;
  const nowSecs = Math.floor(at.clock.now / 1000);
  assert.equal(await store.purgeOpened("2001", nowSecs + 29 * 24 * 3_600), 0);
  assert.equal(await at.from.open(unsure), "peut-être parti", "the message that did leave shows its text");
  assert.equal(await store.purgeOpened("2001", nowSecs + 31 * 24 * 3_600), 0, "and then follows the message, not the deadline");
  const never = await at.from.seal(at.bob, "jamais parti");
  await at.from.doubt(never);
  assert.equal(await store.purgeOpened("2001", nowSecs + 31 * 24 * 3_600), 1);
});

test("the store never overwrites a private half and never keeps part of a change it cannot write", async () => {
  const at = await world();
  await at.to.open(await at.from.send(at.bob, "bonjour"));
  const store = at.to.engine.store;
  const before = everything(at.b);
  const known = (await store.prekeys("2002")).find((entry) => entry.kind === "opk");
  assert.ok(known !== undefined);
  const other = (await at.from.engine.store.prekeys("2001")).find((entry) => entry.kind === "opk");
  await assert.rejects(store.commit("2002", { newPrekeys: [{ ...known, pair: other?.pair ?? known.pair }] }), /pas pu lire ou enregistrer/);
  assert.equal((await store.prekeys("2002")).length, before.prekeys.length);
  assert.deepEqual(everything(at.b), before);
  const device = at.from.device?.id ?? "";
  const files = [() => "impossible à copier"] as never[];
  const record = { status: "ok" as const, text: "partiel", files, sentAt: 0, expiresAt: null };
  await assert.rejects(store.commit("2002", { sessions: [{ peerUser: "2001", peerDevice: device, kept: [] }], opened: [{ key: "m:1", record }] }), /pas pu lire ou enregistrer/);
  assert.equal((await store.sessions("2002", "2001", device)).length, 1, "the session is not emptied by half a change");
  assert.deepEqual(everything(at.b), before);
});
