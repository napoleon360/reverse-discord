import assert from "node:assert/strict";
import { mock, test } from "node:test";
import { get } from "svelte/store";
import { installPage } from "./support/dom.ts";
import type { FakePage, FakeStorage } from "./support/dom.ts";
import { FakeDisk, mountIndexedDb } from "./support/indexedDb.ts";
import { FREE_SHA, PACK_SHA, PLUGIN_SHA, SERVER, THEME_SHA, pack, plugin, theme } from "./support/modTab.ts";
import { moduleOf } from "./support/modules.ts";

type Look = typeof import("../src/lib/look.ts");
type Move = typeof import("../src/lib/lookMove.ts");
type Panels = typeof import("../src/lib/panels.ts");

const ALICE = `${SERVER}|7`;
const BRUNO = `${SERVER}|8`;
const PICTURE = "data:image/jpeg;base64,QUJD";
const IMAGE = Uint8Array.from({ length: 4_096 }, (_, index) => (index * 31) % 256);
const INSTALLED = { "42": { modId: "42", manifestId: "test.piege", kind: "theme", localId: "piege", versionId: "7", version: "1.0.0", sha256: THEME_SHA, name: "Piège", installedAt: 1 } };
const BLOCKED = { "plugin:test.horloge": { modId: "9", name: "Horloge", reason: "Vole les jetons", revokedAt: 5 } };

const FORMER: Readonly<Record<string, string>> = {
  "rcord.appearance": JSON.stringify({ theme: "abyssal_cyan", fontScale: 110, accent: 0x336699 }),
  "rcord.avatarMotion": "always",
  "rcord.appIcon": "ember",
  "rcord.typingIndicator": "wave",
  "rcord.display": JSON.stringify({ accessibility: { contrast: "high" } }),
  "rcord.profileLook": JSON.stringify({ mode: "reduce" }),
  "rcord.customCss.compiled": ":root{--libre:1}",
  "rcord.customCss.version": "3",
  "rcord.customCss.wallpaper": "1",
  "rcord.customCss.guided": JSON.stringify({ wallpaper: true }),
  "rcord.customCss.revision": "r1",
  "rcord.mods.soundPacks": "1",
  "rcord.mods.revision": "r2",
  "rcord.plugins.on": "1",
  "rcord.plugins.revision": "r3",
  "rcord.cameraBackdrop": PICTURE,
  "rcord.chess.prefs": JSON.stringify({ theme: "wood" }),
  "rcord.poker.prefs": JSON.stringify({ fourColor: true }),
  "mod_kv:test.horloge": JSON.stringify({ tours: 3 }),
};
const SHARED: Readonly<Record<string, string>> = { "rcord.customCss.safe": "1", "rcord.streamer": "{}", "rcord.soundfx": "{}", "rcord.keybinds": "{}" };
const SYNCED = ["rcord.appearance", "rcord.avatarMotion", "rcord.appIcon", "rcord.typingIndicator"];
const BASES = ["rcord-studio", "rcord-mods", "rcord-plugins", "rcord-camera"];

const LONG_WAIT_MS = 1_000;
const realTimeout = globalThis.setTimeout;
globalThis.setTimeout = ((run: () => void, wait?: number, ...rest: []) => {
  const timer = realTimeout(run, wait, ...rest);
  if ((wait ?? 0) >= LONG_WAIT_MS) {
    timer.unref();
  }
  return timer;
}) as typeof setTimeout;

let pages = 0;

function formerDisk(): FakeDisk {
  const made = new FakeDisk();
  made.seed("rcord-studio", 1, {
    items: {
      keyPath: "id",
      rows: [
        { id: "themes", themes: [theme("libre", "Libre", FREE_SHA), theme("piege", "Piège", THEME_SHA)] },
        { id: "wallpaper", name: "plage.png", type: "image/png", size: IMAGE.length, blob: new Blob([IMAGE], { type: "image/png" }) },
      ],
    },
  });
  made.seed("rcord-mods", 1, {
    packs: { keyPath: "id", rows: [pack("carillon", PACK_SHA)] },
    sounds: { keyPath: "key", rows: [{ key: "carillon/chat.message", bytes: IMAGE.slice().buffer }] },
    state: { keyPath: "id", rows: [{ id: "stack", entries: [{ id: "carillon", enabled: true, normalize: false }] }] },
  });
  made.seed("rcord-plugins", 1, { plugins: { keyPath: "id", rows: [plugin("test.horloge", PLUGIN_SHA)] }, archives: { keyPath: "id", rows: [{ id: "test.horloge", bytes: IMAGE.slice().buffer }] } });
  made.seed("rcord-camera", 1, { backdrops: { keyPath: null, rows: [{ key: "personal", value: PICTURE }] } });
  made.flush();
  return made;
}

function formerStorage(storage: FakeStorage): void {
  for (const [key, value] of Object.entries({ ...FORMER, ...SHARED })) {
    storage.setItem(key, value);
  }
  storage.setItem("rcord.market.v1", JSON.stringify({ installed: INSTALLED, blocked: BLOCKED, revokedHashes: [PLUGIN_SHA], cursors: { [ALICE]: "c1" } }));
}

class Locks {
  private tail: Promise<unknown> = Promise.resolve();

  request<T>(_: string, run: () => Promise<T>): Promise<T> {
    const next = this.tail.then(run, run);
    this.tail = next.catch(() => undefined);
    return next;
  }
}

class Visit {
  readonly page: FakePage;
  readonly id: string;
  readonly disk: FakeDisk;
  readonly locks: Locks | null;
  look!: Look;
  move!: Move;

  constructor(disk: FakeDisk, local: FakeStorage | null, locks: Locks | null = null) {
    this.disk = disk;
    this.locks = locks;
    pages += 1;
    this.id = `look${pages}`;
    this.page = installPage();
    if (local !== null) {
      this.page.local = local;
    }
    this.front();
  }

  front(): void {
    Object.defineProperty(globalThis, "localStorage", { configurable: true, writable: true, value: this.page.local });
    Object.defineProperty(globalThis, "navigator", { configurable: true, writable: true, value: this.locks === null ? {} : { locks: this.locks } });
    mountIndexedDb(this.disk);
  }

  async open(): Promise<this> {
    this.look = await moduleOf<Look>("look", this.id);
    this.move = await moduleOf<Move>("lookMove", this.id);
    return this;
  }

  settle(owner: string, last: string | null = null): Promise<boolean> {
    return this.move.settleLook(owner, owner.slice(owner.indexOf("|") + 1), last);
  }

  keys(owner: string): Record<string, string> {
    const tail = `@${owner}`;
    return Object.fromEntries([...this.page.local.values].filter(([key]) => key.endsWith(tail)).map(([key, value]) => [key.slice(0, -tail.length), value]));
  }

  async toasts(): Promise<string[]> {
    return get((await moduleOf<Panels>("panels", this.id)).toasts).map((toast) => toast.title);
  }
}

async function contents(disk: FakeDisk, tail: string): Promise<Record<string, unknown>> {
  const found: Record<string, unknown> = {};
  for (const base of BASES) {
    for (const [store, { rows }] of disk.databases.get(`${base}${tail}`)?.stores ?? []) {
      for (const [key, row] of rows) {
        const blob = (row as Record<string, unknown>)?.blob;
        found[`${base}/${store}/${key}`] = blob instanceof Blob ? { ...row, blob: [blob.type, ...new Uint8Array(await blob.arrayBuffer())] } : row;
      }
    }
  }
  return found;
}

function storageOf(from: FakeStorage): FakeStorage {
  const copy = new (from.constructor as new () => FakeStorage)();
  for (const [key, value] of from.values) {
    copy.values.set(key, value);
  }
  return copy;
}

const EXPECTED = await contents(formerDisk(), "");

async function arrived(visit: Visit, owner: string, what: string): Promise<void> {
  assert.deepEqual(visit.keys(owner), { ...FORMER, "rcord.market.installed": JSON.stringify({ installed: INSTALLED }) }, `${what}: every setting`);
  assert.deepEqual(await contents(visit.disk, `@${owner}`), EXPECTED, `${what}: every theme, picture, pack and mod`);
  assert.equal(visit.look.lookOpen(owner), true, what);
}

function leftBehind(visit: Visit): string[] {
  return [...visit.page.local.values.keys()].filter((key) => key in FORMER);
}

test("the look of the device goes to the first account signed in after the update, whole, and to no other", async () => {
  const visit = new Visit(formerDisk(), null);
  formerStorage(visit.page.local);
  await visit.open();
  assert.equal(await visit.settle(ALICE, "7"), true);
  await arrived(visit, ALICE, "first account");
  await new Promise((done) => setTimeout(done, 20));
  assert.deepEqual(leftBehind(visit), []);
  assert.deepEqual(BASES.filter((base) => visit.disk.databases.has(base)), [], "the shared bases are gone");
  for (const [key, value] of Object.entries(SHARED)) {
    assert.equal(visit.page.local.getItem(key), value, `${key} stays common to the device`);
  }
  const market = JSON.parse(visit.page.local.getItem("rcord.market.v1") ?? "{}");
  assert.deepEqual(market, { blocked: BLOCKED, revokedHashes: [PLUGIN_SHA], cursors: { [ALICE]: "c1" } }, "what was revoked stays known to every account");

  const next = await new Visit(visit.disk, visit.page.local).open();
  assert.equal(await next.settle(BRUNO, "7"), true);
  assert.deepEqual(next.keys(BRUNO), {});
  assert.deepEqual(await contents(next.disk, `@${BRUNO}`), {});
  await arrived(next, ALICE, "untouched by the second account");
});

test("an account that was not the last one used receives the look, but not the colours the server keeps for the other", async () => {
  const visit = new Visit(formerDisk(), null);
  formerStorage(visit.page.local);
  await visit.open();
  await visit.settle(BRUNO, "7");
  const kept = visit.keys(BRUNO);
  assert.deepEqual(Object.keys(FORMER).filter((key) => !(key in kept)), SYNCED);
  assert.deepEqual(leftBehind(visit), []);
  assert.deepEqual(await contents(visit.disk, `@${BRUNO}`), EXPECTED);
});

test("a move cut at any moment of the disk is taken up again by the next start, with nothing lost nor given twice", async () => {
  const whole = new Visit(formerDisk(), null);
  formerStorage(whole.page.local);
  const model = storageOf(whole.page.local);
  whole.front();
  await whole.open();
  await whole.settle(ALICE, "7");
  const steps = whole.disk.steps;
  assert.ok(steps > 30, `${steps} moments`);
  for (let cut = 0; cut <= steps; cut += 1) {
    const disk = formerDisk();
    const local = storageOf(model);
    const first = await new Visit(disk, local).open();
    const stopped = new Promise<void>((resolve) =>
      disk.stopBefore(cut, () => {
        disk.losePower();
        resolve();
      }),
    );
    const ended = first.settle(ALICE, "7").catch(() => false);
    await Promise.race([stopped, ended]);
    disk.resume();
    const survivors = { ...(await contents(disk, "")), ...(await contents(disk, `@${ALICE}`)) };
    assert.deepEqual(survivors, EXPECTED, `cut ${cut}: every row is somewhere`);

    const other = await new Visit(disk, local).open();
    if (cut % 5 === 4) {
      await other.settle(BRUNO, "7");
      assert.deepEqual([other.keys(BRUNO), await contents(disk, `@${BRUNO}`)], [{}, {}], `cut ${cut}: another account takes nothing of a move already begun`);
    }
    const back = await new Visit(disk, local).open();
    await back.settle(ALICE, "7");
    await arrived(back, ALICE, `cut ${cut}`);
    assert.deepEqual(leftBehind(back), [], `cut ${cut}`);
  }
});

test("a browser stopped before its settings reach the disk goes on from the copy kept in the base, whoever signs in first", async () => {
  const model = installPage().local;
  formerStorage(model);
  const past: FakeStorage[] = [storageOf(model)];
  const whole = new Visit(formerDisk(), storageOf(model));
  await whole.open();
  const set = whole.page.local.setItem.bind(whole.page.local);
  whole.page.local.setItem = (key: string, value: string): void => {
    set(key, value);
    past.push(storageOf(whole.page.local));
  };
  await whole.settle(ALICE, "7");
  assert.ok(past.length > 20);
  for (const [index, late] of past.entries()) {
    const disk = formerDisk();
    const first = await new Visit(disk, storageOf(model)).open();
    await first.settle(ALICE, "7");
    const local = storageOf(late);
    if (index % 2 === 0) {
      const other = await new Visit(disk, local).open();
      await other.settle(BRUNO, "7");
      assert.deepEqual([other.keys(BRUNO), await contents(disk, `@${BRUNO}`)], [{}, {}], `state ${index}`);
    }
    const back = await new Visit(disk, local).open();
    await back.settle(ALICE, "7");
    await arrived(back, ALICE, `state ${index}`);
    assert.deepEqual(leftBehind(back), [], `state ${index}`);
  }
  const disk = formerDisk();
  const local = storageOf(model);
  const first = await new Visit(disk, storageOf(model)).open();
  await first.settle(ALICE, "7");
  await first.move.forgetLook(ALICE);
  const back = await new Visit(disk, local).open();
  await back.settle(BRUNO, "7");
  assert.deepEqual([leftBehind(back), back.keys(ALICE), back.keys(BRUNO)], [[], {}, {}], "a forgotten account does not come back from the past");
});

test("a device that cannot note that the move is over neither brings back what was taken off since nor erases what a former tab wrote", async () => {
  const visit = new Visit(formerDisk(), null);
  formerStorage(visit.page.local);
  await visit.open();
  visit.page.local.refuse = (key) => key === "rcord.looks";
  await visit.settle(ALICE, "7");
  assert.equal(visit.page.local.getItem("rcord.looks"), null);
  assert.equal(visit.look.writeOwn("rcord.customCss.compiled", null), true);
  assert.equal(visit.look.writeOwn("rcord.cameraBackdrop", null), true);
  visit.page.local.setItem("rcord.display", "{\"locale\":\"en\"}");
  const back = await new Visit(visit.disk, visit.page.local).open();
  await back.settle(ALICE, "7");
  assert.deepEqual([back.look.readOwn("rcord.customCss.compiled"), back.look.readOwn("rcord.cameraBackdrop")], [null, null], "what was taken off stays off");
  assert.equal(back.look.readOwn("rcord.display"), FORMER["rcord.display"]);
  assert.equal(back.page.local.getItem("rcord.display"), "{\"locale\":\"en\"}", "the setting of the former tab is left where it is");
});

test("a page that dies between two settings loses none of them", async () => {
  const model = installPage().local;
  formerStorage(model);
  for (let writes = 0; writes < 60; writes += 1) {
    const disk = formerDisk();
    const local = storageOf(model);
    const first = new Visit(disk, local);
    await first.open();
    let left = writes;
    const alive = <Args extends unknown[]>(run: (...args: Args) => void) => (...args: Args): void => {
      left -= 1;
      if (left >= 0) {
        run(...args);
      }
    };
    const set = local.setItem.bind(local);
    const remove = local.removeItem.bind(local);
    local.setItem = alive(set);
    local.removeItem = alive(remove);
    await first.settle(ALICE, "7").catch(() => false);
    local.setItem = set;
    local.removeItem = remove;
    const back = await new Visit(disk, local).open();
    await back.settle(ALICE, "7");
    await arrived(back, ALICE, `after ${writes} writes`);
    assert.deepEqual(leftBehind(back), [], `after ${writes} writes`);
  }
});

test("a device that is full keeps the former look where it was, says so, and moves it once there is room", async () => {
  for (const [what, block] of [
    ["settings", (visit: Visit) => (visit.page.local.refuse = (key) => key.includes("customCss.compiled@"))],
    ["bases", (visit: Visit) => (visit.disk.refusePut = (store) => store === "sounds")],
    ["last moment", (visit: Visit) => (visit.disk.refuseCommit = (stores) => stores.includes("items"))],
    ["journal", (visit: Visit) => (visit.disk.refusePut = (store) => store === "journal")],
    ["refused base", (visit: Visit) => (visit.disk.refuseOpen = (name) => name.startsWith("rcord-plugins"))],
  ] as const) {
    const visit = new Visit(formerDisk(), null);
    formerStorage(visit.page.local);
    await visit.open();
    block(visit);
    assert.equal(await visit.settle(ALICE, "7"), true, `${what}: the session opens all the same`);
    assert.equal(visit.look.lookOpen(ALICE), false, what);
    assert.equal(visit.look.writeOwn("rcord.customCss.guided", "{}"), false, `${what}: nothing new covers what waits`);
    assert.deepEqual(await visit.toasts(), ["Votre personnalisation n'a pas pu être préparée"], what);
    assert.deepEqual({ ...(await contents(visit.disk, "")), ...(await contents(visit.disk, `@${ALICE}`)) }, EXPECTED, what);

    visit.page.local.refuse = false;
    visit.disk.refusePut = null;
    visit.disk.refuseCommit = null;
    visit.disk.refuseOpen = null;
    const back = await new Visit(visit.disk, visit.page.local).open();
    await back.settle(ALICE, "7");
    await arrived(back, ALICE, what);
  }
});

test("a base that never answers holds the session back four seconds, not more, and the look comes once it does", async () => {
  const visit = new Visit(formerDisk(), null);
  formerStorage(visit.page.local);
  await visit.open();
  mock.timers.enable({ apis: ["setTimeout"] });
  try {
    const real = indexedDB.open.bind(indexedDB);
    let release: () => void = () => undefined;
    const gate = new Promise<void>((resolve) => (release = resolve));
    indexedDB.open = ((name: string, version?: number) => {
      const held = { onsuccess: null, onerror: null, onupgradeneeded: null } as unknown as Record<string, unknown> & { onsuccess: () => void };
      void gate.then(() => {
        const request = real(name, version) as unknown as Record<string, () => void>;
        for (const event of ["onsuccess", "onerror", "onupgradeneeded"]) {
          request[event] = () => {
            Object.assign(held, { result: request.result, error: request.error, transaction: request.transaction });
            (held[event] as (event: unknown) => void)?.({});
          };
        }
      });
      return held;
    }) as unknown as typeof indexedDB.open;
    let opened = false;
    const session = visit.settle(ALICE, "7").then(() => (opened = true));
    await new Promise((done) => setImmediate(done));
    mock.timers.tick(3_900);
    await new Promise((done) => setImmediate(done));
    assert.equal(opened, false);
    mock.timers.tick(200);
    await session;
    assert.equal(visit.look.lookOwner(), ALICE);
    assert.equal(visit.look.readOwn("rcord.customCss.compiled"), null, "the default look while it waits");
    assert.deepEqual(await visit.toasts(), ["Votre personnalisation arrive"], "a change made now would not be kept, and the page says so");
    let dressed = 0;
    visit.look.onLook(() => (dressed += 1));
    release();
    for (let turn = 0; turn < 4_000 && dressed === 0; turn += 1) {
      await new Promise((done) => setImmediate(done));
    }
    assert.equal(dressed, 1, "worn as soon as it is ready, without a reload");
    assert.deepEqual(await visit.toasts(), []);
    await arrived(visit, ALICE, "late");
  } finally {
    mock.timers.reset();
  }
});

test("two tabs opened together move the look once, whether the browser offers locks or not, for one account or for two", async () => {
  for (const locks of [null, new Locks()]) {
    for (const second of [ALICE, BRUNO]) {
      for (let lead = 0; lead < 40; lead += 3) {
        const disk = formerDisk();
        const one = new Visit(disk, null, locks);
        formerStorage(one.page.local);
        const two = new Visit(disk, one.page.local, locks);
        await one.open();
        await two.open();
        const first = one.settle(ALICE, "7");
        for (let turn = 0; turn < lead; turn += 1) {
          await new Promise((done) => setImmediate(done));
        }
        await Promise.all([first, two.settle(second, "7")]);
        const what = `${locks === null ? "without" : "with"} locks, ${second === ALICE ? "same" : "other"} account, ${lead} later`;
        const heir = Object.keys(two.keys(ALICE)).length > 0 ? ALICE : BRUNO;
        const none = heir === ALICE ? BRUNO : ALICE;
        assert.deepEqual([two.keys(none), await contents(disk, `@${none}`)], [{}, {}], what);
        assert.deepEqual(await contents(disk, `@${heir}`), EXPECTED, what);
        assert.deepEqual(leftBehind(two), [], what);
        assert.equal(Object.keys(two.keys(heir)).length, Object.keys(FORMER).length + 1 - (heir === BRUNO ? SYNCED.length : 0), what);
      }
    }
  }
});

test("a tab still on the former version neither covers the look that was moved nor hands its own to another account", async () => {
  const visit = new Visit(formerDisk(), null);
  formerStorage(visit.page.local);
  await visit.open();
  await visit.settle(ALICE, "7");
  await new Promise((done) => setTimeout(done, 20));
  formerStorage(visit.page.local);
  visit.page.local.setItem("rcord.customCss.compiled", ":root{--vieux:1}");
  visit.disk.seed("rcord-studio", 1, { items: { keyPath: "id", rows: [{ id: "themes", themes: [] }] } });
  for (const owner of [ALICE, BRUNO]) {
    const next = await new Visit(visit.disk, visit.page.local).open();
    await next.settle(owner, "7");
    assert.equal(next.look.readOwn("rcord.customCss.compiled"), owner === ALICE ? FORMER["rcord.customCss.compiled"] : null);
    assert.deepEqual(await contents(next.disk, `@${owner}`), owner === ALICE ? EXPECTED : {});
  }
});

test("a new device asks for nothing and leaves no base behind", async () => {
  const visit = await new Visit(new FakeDisk(), null).open();
  await visit.settle(ALICE);
  assert.equal(visit.page.local.getItem("rcord.looks"), "1");
  assert.equal(visit.disk.databases.size, 0);
  assert.equal(visit.look.writeOwn("rcord.customCss.guided", "{}"), true);
});

test("a browser without a local base still keeps the settings of each account", async () => {
  const visit = new Visit(new FakeDisk(), null);
  formerStorage(visit.page.local);
  await visit.open();
  Object.defineProperty(globalThis, "indexedDB", {
    configurable: true,
    value: {
      open: () => {
        throw new DOMException("refused", "SecurityError");
      },
    },
  });
  await visit.settle(ALICE, "7");
  assert.equal(visit.look.readOwn("rcord.customCss.compiled"), FORMER["rcord.customCss.compiled"]);
  assert.deepEqual(leftBehind(visit), []);
  assert.equal(visit.look.writeOwn("rcord.display", "{}"), true);
});

test("forgetting an account erases its look, its pictures and its mods from the device, and nothing of the others", async () => {
  const visit = new Visit(formerDisk(), null);
  formerStorage(visit.page.local);
  await visit.open();
  await visit.settle(ALICE, "7");
  const camille = `https://autre.test|7`;
  for (const [base, { version, stores }] of [...visit.disk.databases].filter(([name]) => name.endsWith(`@${ALICE}`))) {
    visit.disk.databases.set(base.replace(ALICE, camille), { version, stores });
  }
  for (const [key, value] of Object.entries(visit.keys(ALICE))) {
    visit.page.local.setItem(`${key}@${camille}`, value);
  }
  visit.page.session.setItem(`rcord.market.view@${ALICE}`, "{}");
  await visit.move.forgetLook(ALICE);
  assert.deepEqual([visit.keys(ALICE), await contents(visit.disk, `@${ALICE}`)], [{}, {}]);
  assert.deepEqual([...visit.disk.databases.keys()].filter((name) => name.endsWith(ALICE)), []);
  assert.equal(visit.page.session.getItem(`rcord.market.view@${ALICE}`), null);
  assert.equal(visit.page.local.getItem("rcord.looks.erase"), null);
  await arrived({ ...visit, disk: visit.disk, look: visit.look, page: visit.page, keys: visit.keys.bind(visit) } as unknown as Visit, camille, "same number, other server");
});

test("an erasure cut half-way is taken up again at the next sign-in, whoever it is", async () => {
  for (let cut = 0; cut < 12; cut += 1) {
    const visit = new Visit(formerDisk(), null);
    formerStorage(visit.page.local);
    await visit.open();
    await visit.settle(ALICE, "7");
    await new Promise((done) => setTimeout(done, 5));
    const stopped = new Promise<void>((resolve) => visit.disk.stopBefore(cut, () => resolve()));
    await Promise.race([visit.move.forgetLook(ALICE), stopped]);
    visit.disk.losePower();
    visit.disk.resume();
    const back = await new Visit(visit.disk, visit.page.local).open();
    if (back.page.local.getItem("rcord.looks") !== "1") {
      await back.settle(BRUNO, "7");
    }
    await new Promise((done) => setTimeout(done, 5));
    assert.deepEqual([back.keys(ALICE), await contents(back.disk, `@${ALICE}`)], [{}, {}], `cut ${cut}`);
    assert.deepEqual([back.page.local.getItem("rcord.looks"), back.page.local.getItem("rcord.looks.erase")], ["1", null], `cut ${cut}`);
    assert.equal(JSON.stringify([...(back.disk.databases.get("rcord-looks")?.stores ?? [])].map(([, { rows }]) => [...rows])).includes(ALICE), false, `cut ${cut}: the journal no longer names the account`);
  }
});

test("a mark that announces erasures while none is left is put right at the next sign-in", async () => {
  const visit = new Visit(formerDisk(), null);
  await visit.open();
  visit.page.local.setItem("rcord.looks", "1+");
  await visit.settle(ALICE, "7");
  assert.equal(visit.page.local.getItem("rcord.looks"), "1");
});

test("a full device still erases the look of a forgotten account", async () => {
  const visit = new Visit(formerDisk(), null);
  formerStorage(visit.page.local);
  await visit.open();
  await visit.settle(ALICE, "7");
  visit.page.local.refuse = () => true;
  await visit.move.forgetLook(ALICE);
  assert.deepEqual([visit.keys(ALICE), await contents(visit.disk, `@${ALICE}`)], [{}, {}]);
});

test("a look that could not be erased is erased at the next sign-in, before anything of it is shown", async () => {
  const visit = new Visit(formerDisk(), null);
  formerStorage(visit.page.local);
  await visit.open();
  await visit.settle(ALICE, "7");
  visit.disk.refuseDelete = (name) => name.startsWith("rcord-studio@");
  await visit.move.forgetLook(ALICE);
  assert.deepEqual(visit.keys(ALICE), {});
  assert.notEqual(visit.page.local.getItem("rcord.looks"), "1", "the next sign-in has something to finish");
  assert.equal(visit.look.lookOpen(BRUNO), true, "the other accounts keep saving");
  visit.disk.refuseDelete = null;
  const back = await new Visit(visit.disk, visit.page.local).open();
  await back.settle(ALICE, "7");
  assert.deepEqual([back.keys(ALICE), await contents(back.disk, `@${ALICE}`)], [{}, {}]);
  assert.equal(back.page.local.getItem("rcord.looks"), "1");
});

test("forgetting the account whose move was cut erases what still waited for it", async () => {
  const disk = formerDisk();
  const first = new Visit(disk, null);
  formerStorage(first.page.local);
  await first.open();
  disk.stopBefore(12, () => disk.losePower());
  await Promise.race([first.settle(ALICE, "7"), new Promise((done) => setTimeout(done, 100))]);
  disk.resume();
  const back = await new Visit(disk, first.page.local).open();
  await back.settle(BRUNO, "7");
  await back.move.forgetLook(ALICE);
  await new Promise((done) => setTimeout(done, 20));
  assert.deepEqual([leftBehind(back), back.keys(ALICE), await contents(disk, ""), await contents(disk, `@${ALICE}`)], [[], {}, {}, {}]);
  assert.equal(JSON.parse(back.page.local.getItem("rcord.market.v1") ?? "{}").installed, undefined);
  assert.deepEqual(JSON.parse(back.page.local.getItem("rcord.market.v1") ?? "{}").revokedHashes, [PLUGIN_SHA]);
});

const STAYS = Object.fromEntries([...SYNCED, "rcord.display", "rcord.profileLook"].map((key) => [key, FORMER[key]]));

test("the list shown before a look is cleared names everything that leaves, and nothing that stays", async () => {
  installPage();
  const { CLEARED, CLEAR_KEEPS } = await moduleOf<typeof import("../src/lib/lookCleared.ts")>("lookCleared", "list");
  const { KEPT_KEYS, SYNCED_KEYS, TAB_KEYS } = await moduleOf<Move>("lookMove", "list");
  const { OWN_DATABASES } = await moduleOf<typeof import("../src/lib/ownDatabase.ts")>("ownDatabase", "list");
  const leaving = CLEARED.flatMap((part) => part.keys);
  assert.deepEqual([...leaving, ...CLEAR_KEEPS].sort(), [...KEPT_KEYS, ...TAB_KEYS, "rcord.market.installed"].sort());
  assert.deepEqual(OWN_DATABASES, BASES, "a new base needs its line in the list");
  assert.deepEqual(CLEAR_KEEPS, Object.keys(STAYS));
  assert.deepEqual(SYNCED_KEYS.filter((key) => !CLEAR_KEEPS.includes(key)), []);
});

test("clearing the look of a device keeps the drafts, the keys and the other accounts, and lets a new look be made", async () => {
  const visit = new Visit(formerDisk(), null);
  formerStorage(visit.page.local);
  await visit.open();
  await visit.settle(ALICE, "7");
  for (const [base, { version, stores }] of [...visit.disk.databases].filter(([name]) => name.endsWith(`@${ALICE}`))) {
    visit.disk.databases.set(base.replace(ALICE, BRUNO), { version, stores });
  }
  for (const [key, value] of Object.entries(visit.keys(ALICE))) {
    visit.page.local.setItem(`${key}@${BRUNO}`, value);
  }
  const others = [visit.keys(BRUNO), await contents(visit.disk, `@${BRUNO}`)];
  const kept = ["rcord.drafts.7", "rcord.outbox:onglet:7", "rcord.sealed.v1:7", "rcord.secretDms.v1:7", "rcord.recentCommands.v1:7", "rcord.place:7", "rcord.transfers.v1:7"];
  kept.forEach((key) => visit.page.local.setItem(key, "x"));
  visit.page.session.setItem(`rcord.market.view@${ALICE}`, "{}");
  const market = visit.page.local.getItem("rcord.market.v1");
  assert.equal(await visit.move.clearLook(ALICE), true);
  assert.deepEqual([visit.keys(ALICE), await contents(visit.disk, `@${ALICE}`)], [STAYS, {}]);
  assert.equal(visit.page.session.getItem(`rcord.market.view@${ALICE}`), null);
  assert.deepEqual(kept.map((key) => visit.page.local.getItem(key)), kept.map(() => "x"));
  assert.deepEqual(Object.keys(SHARED).map((key) => visit.page.local.getItem(key)), Object.values(SHARED));
  assert.equal(visit.page.local.getItem("rcord.market.v1"), market, "a blocked mod stays blocked");
  assert.deepEqual([visit.keys(BRUNO), await contents(visit.disk, `@${BRUNO}`)], others);
  assert.deepEqual([visit.page.local.getItem("rcord.looks"), visit.page.local.getItem("rcord.looks.clear")], ["1", null]);
  assert.equal(visit.look.writeOwn("rcord.customCss.version", "3"), true);
});

test("a clearing cut at any moment is taken up again by the next sign-in, whoever it is", async () => {
  for (let cut = 0; cut < 12; cut += 1) {
    const visit = new Visit(formerDisk(), null);
    formerStorage(visit.page.local);
    await visit.open();
    await visit.settle(ALICE, "7");
    await new Promise((done) => setTimeout(done, 5));
    const stopped = new Promise<void>((resolve) => visit.disk.stopBefore(cut, () => resolve()));
    await Promise.race([visit.move.clearLook(ALICE), stopped]);
    visit.disk.losePower();
    visit.disk.resume();
    const back = await new Visit(visit.disk, visit.page.local).open();
    if (back.page.local.getItem("rcord.looks") !== "1") {
      await back.settle(BRUNO, "7");
    }
    await new Promise((done) => setTimeout(done, 5));
    assert.deepEqual([back.keys(ALICE), await contents(back.disk, `@${ALICE}`)], [STAYS, {}], `cut ${cut}`);
    assert.deepEqual([back.page.local.getItem("rcord.looks"), back.page.local.getItem("rcord.looks.clear")], ["1", null], `cut ${cut}`);
  }
});

test("a clearing that a busy base stops says so, and the next sign-in finishes it", async () => {
  const visit = new Visit(formerDisk(), null);
  formerStorage(visit.page.local);
  await visit.open();
  await visit.settle(ALICE, "7");
  visit.disk.refuseDelete = (name) => name.startsWith("rcord-mods@");
  assert.equal(await visit.move.clearLook(ALICE), false);
  const told = "L'effacement de votre personnalisation n'est pas terminé";
  assert.deepEqual(await visit.toasts(), [told]);
  assert.deepEqual(visit.keys(ALICE), STAYS);
  assert.equal(visit.look.lookOpen(ALICE), true);
  const still = await new Visit(visit.disk, visit.page.local).open();
  assert.equal(await still.settle(ALICE, "7"), true);
  assert.deepEqual(await still.toasts(), [told]);
  visit.disk.refuseDelete = null;
  const back = await new Visit(visit.disk, visit.page.local).open();
  await back.settle(ALICE, "7");
  assert.deepEqual([back.keys(ALICE), await contents(back.disk, `@${ALICE}`), await back.toasts()], [STAYS, {}, []]);
  assert.equal(back.page.local.getItem("rcord.looks"), "1");
});

test("clearing a look whose move was cut brings back only what the account keeps", async () => {
  const disk = formerDisk();
  const first = new Visit(disk, null);
  formerStorage(first.page.local);
  await first.open();
  disk.stopBefore(12, () => disk.losePower());
  await Promise.race([first.settle(ALICE, "7"), new Promise((done) => setTimeout(done, 100))]);
  disk.resume();
  const back = await new Visit(disk, first.page.local).open();
  assert.equal(await back.move.clearLook(ALICE), true);
  await back.settle(ALICE, "7");
  await new Promise((done) => setTimeout(done, 20));
  assert.deepEqual([leftBehind(back), back.keys(ALICE), await contents(disk, ""), await contents(disk, `@${ALICE}`)], [[], STAYS, {}, {}]);
});

test("removing the account replaces a clearing that was still owed", async () => {
  const visit = new Visit(formerDisk(), null);
  formerStorage(visit.page.local);
  await visit.open();
  await visit.settle(ALICE, "7");
  visit.disk.refuseDelete = () => true;
  assert.equal(await visit.move.clearLook(ALICE), false);
  visit.disk.refuseDelete = null;
  await visit.move.forgetLook(ALICE);
  assert.deepEqual([visit.keys(ALICE), await contents(visit.disk, `@${ALICE}`)], [{}, {}]);
  assert.deepEqual([visit.page.local.getItem("rcord.looks"), visit.page.local.getItem("rcord.looks.clear")], ["1", null]);
});

test("the look worn at the start is the one of the account of the stored session, and of nobody when there is none", async () => {
  const cases: [string, Record<string, string>, string | null][] = [
    ["signed out", { "rcord.activeAccount": "7", "rcord.baseUrl": SERVER }, null],
    ["session of an unknown account", { "rcord.token": "jeton", "rcord.baseUrl": SERVER }, null],
    ["session on no known server", { "rcord.token": "jeton", "rcord.activeAccount": "7" }, null],
    ["stored session", { "rcord.token": "jeton", "rcord.activeAccount": "7", "rcord.baseUrl": SERVER }, ALICE],
    ["same number elsewhere", { "rcord.token": "jeton", "rcord.activeAccount": "7", "rcord.baseUrl": "https://autre.test" }, "https://autre.test|7"],
  ];
  for (const [what, stored, expected] of cases) {
    const visit = new Visit(new FakeDisk(), null);
    Object.assign(visit.page.window, { __TAURI_INTERNALS__: {} });
    await visit.open();
    Object.entries(stored).forEach(([key, value]) => visit.page.local.setItem(key, value));
    visit.look.bootLook();
    assert.equal(visit.look.lookOwner(), expected, what);
    assert.equal(visit.look.lookConfirmed(), false, "the session is not confirmed yet");
  }
  const visit = new Visit(new FakeDisk(), null);
  Object.assign(visit.page.window, { __TAURI_INTERNALS__: {} });
  await visit.open();
  const api = await moduleOf<typeof import("../src/lib/api.ts")>("api", visit.id);
  api.configure({ baseUrl: "https://AUTRE.test/", token: "jeton" });
  for (const [key, value] of [["rcord.token", "jeton"], ["rcord.activeAccount", "7"], ["rcord.baseUrl", api.getBaseUrl()]]) {
    visit.page.local.setItem(key, value);
  }
  visit.look.bootLook();
  assert.equal(visit.look.lookOwner(), visit.look.ownerOf("7"), "the start, the session and the list of accounts name the server the same way");
  assert.equal(visit.look.ownerOf("7"), visit.look.ownerOf("7", api.getBaseUrl()));
});
