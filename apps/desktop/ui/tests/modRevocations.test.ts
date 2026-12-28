import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { get } from "svelte/store";
import { EMPTY, FREE_SHA, PACK_SHA, PLUGIN_SHA, THEME_SHA, Tab, pass, scene, settle, until, own } from "./support/modTab.ts";
import type { Packs, PluginStore, Reply, Runtime, Studio, Surfaces } from "./support/modTab.ts";
import { moduleOf } from "./support/modules.ts";

type ThemeMods = typeof import("../src/lib/mods/themeMods.ts");
type Entry = { id: string; manifest_id: string; class: string; name: string; reason: string; revoked_at: number; sha256: string[] };

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..", "..", "..", "..");
const LISTED = 500;
const PAGE = 100;
const WHO = "https://rcord.test|7";

function digest(index: number): string {
  return createHash("sha256").update(`copie ${index}`).digest("hex");
}

function entry(index: number, kind = "theme", sha256 = digest(index)): Entry {
  return { id: String(1_000 + index), manifest_id: `test.n${index}`, class: kind, name: `Mod ${index}`, reason: `Motif ${index}`, revoked_at: 1_700_000_000 + index, sha256: [sha256] };
}

function position(item: Entry): string {
  return `${item.revoked_at}-${item.id}`;
}

class Instance {
  readonly list: Entry[] = [];
  paged = true;
  asked: (string | null)[] = [];
  cut: number | null = null;
  own: Entry | null = null;

  fill(count: number): void {
    for (let index = 0; index < count; index += 1) {
      this.list.push(entry(this.list.length));
    }
  }

  readonly serve = (path: string): Reply | null => {
    if (path === "/marketplace/sync") {
      const body = { ...EMPTY, revoked: this.list.slice(-LISTED).reverse() };
      const head = this.list.at(-1);
      return { status: 200, body: this.paged && head !== undefined ? { ...body, revocations_head: position(head) } : body };
    }
    if (!path.startsWith("/marketplace/revocations")) {
      return null;
    }
    if (!this.paged) {
      return { status: 404, body: { code: 404, message: "not found" } };
    }
    if (this.cut !== null && this.asked.length >= this.cut) {
      return "unreachable";
    }
    const after = new URL(path, "https://rcord.test").searchParams.get("after");
    this.asked.push(after);
    const start = after === null ? 0 : this.list.findIndex((item) => position(item) === after) + 1;
    const revoked = this.list.slice(start, start + PAGE);
    const last = revoked.at(-1);
    return { status: 200, body: { revoked, cursor: last === undefined ? after : position(last), more: start + PAGE < this.list.length } };
  };
}

function withOldCopies(count: number): Instance {
  const instance = new Instance();
  instance.list.push(entry(0, "theme", THEME_SHA), entry(1, "soundpack", PACK_SHA), entry(2, "plugin", PLUGIN_SHA));
  instance.fill(count - 3);
  return instance;
}

async function openTab(page: ConstructorParameters<typeof Tab>[0], instance: Instance, who = "7"): Promise<Tab> {
  const tab = await new Tab(page).open();
  tab.serve = instance.serve;
  tab.listen();
  tab.signIn(who);
  return tab;
}

function cursorOf(tab: Tab, who = WHO): string | null {
  return (JSON.parse(tab.page.local.getItem("rcord.market.v1") ?? "{}") as { cursors?: Record<string, string> }).cursors?.[who] ?? null;
}

function archiveOf(name: string): Uint8Array {
  const parsed = JSON.parse(readFileSync(join(ROOT, "docs", "protocol", "rcordmod-vectors.json"), "utf8")) as { cases: { name: string; archive: string }[] };
  const found = parsed.cases.find((item) => item.name === name);
  assert.ok(found !== undefined, name);
  return new Uint8Array(Buffer.from(found.archive, "base64"));
}

test("copies imported by file are stopped by revocations the short list no longer carries, and the server is never told about them", async () => {
  await scene(async (page, stored) => {
    const known = Array.from({ length: 2_000 }, (_, index) => digest(10_000 + index));
    page.local.setItem("rcord.market.v1", JSON.stringify({ installed: {}, blocked: {}, revokedHashes: known }));
    const instance = withOldCopies(650);
    const tab = await openTab(page, instance);
    const surfaces = await tab.load<Surfaces>("plugins/surfaces");
    await (await tab.load<Studio>("themeStudio")).loadStudio();
    const runtime = await tab.load<Runtime>("plugins/runtime");
    runtime.bootPlugins();
    await until(() => tab.view().phase === "checked");
    await settle();
    assert.equal(tab.view().verified, true);
    assert.deepEqual(instance.asked, [null, ...[99, 199, 299, 399, 499, 599].map((index) => position(instance.list[index]))]);
    const [themes] = stored.rows(own("rcord-studio"), "items") as unknown as { themes: { id: string; enabled: boolean }[] }[];
    assert.deepEqual(themes.themes.map((item) => [item.id, item.enabled]), [["libre", true], ["piege", false]]);
    const [stack] = stored.rows(own("rcord-mods"), "state") as unknown as { entries: { enabled: boolean }[] }[];
    assert.equal(stack.entries[0].enabled, false);
    const [horloge] = stored.rows(own("rcord-plugins"), "plugins");
    assert.deepEqual([horloge.status, horloge.reason], ["quarantined", "Révoqué par l'administration de l'instance : Motif 2"]);
    assert.notEqual(get(surfaces.pluginHealth)["test.horloge"]?.watch, "running");
    const registry = tab.registry.currentRegistry();
    assert.deepEqual(Object.keys(registry.blocked).sort(), ["plugin:test.horloge", "soundpack:carillon", "theme:piege"]);
    assert.equal(registry.revokedHashes.length, 2_650, "every digest is kept, older ones included");
    assert.equal(cursorOf(tab), position(instance.list[649]));
    const sent = tab.calls.map((call) => `${call.path} ${call.body}`).join("\n");
    for (const held of [THEME_SHA, PACK_SHA, PLUGIN_SHA, FREE_SHA, "piege", "carillon", "horloge"]) {
      assert.equal(sent.includes(held), false, `${held} never leaves the device`);
    }
  });
});

test("a device that has walked the list asks for nothing until a new revocation, then for one page", async () => {
  await scene(async (page) => {
    const instance = withOldCopies(250);
    const first = await openTab(page, instance);
    first.watch.watchMods("theme");
    await until(() => first.view().phase === "checked");
    assert.equal(instance.asked.length, 3);
    page.session.removeItem("rcord.market.lastSync");
    const second = await openTab(page, instance);
    second.watch.watchMods("theme");
    await until(() => second.view().phase === "checked");
    assert.equal(second.syncs().length, 1);
    assert.equal(instance.asked.length, 3, "nothing new, nothing asked");
    instance.fill(1);
    page.session.removeItem("rcord.market.lastSync");
    const third = await openTab(page, instance);
    third.watch.watchMods("theme");
    await until(() => third.view().phase === "checked");
    assert.deepEqual(instance.asked.slice(3), [position(instance.list[249])]);
    assert.equal(cursorOf(third), position(instance.list[250]));
  });
});

test("a walk cut in the middle keeps what it has, stays unverified and goes on from there", async () => {
  await scene(async (page, stored) => {
    const instance = new Instance();
    instance.fill(830);
    instance.list[250] = entry(250, "plugin", PLUGIN_SHA);
    instance.cut = 2;
    const tab = await openTab(page, instance);
    tab.watch.watchMods("plugin");
    await until(() => tab.view().phase === "failed");
    assert.deepEqual([tab.view().trouble, tab.view().verified], ["network", false]);
    assert.equal(cursorOf(tab), position(instance.list[199]));
    assert.equal(stored.rows(own("rcord-plugins"), "plugins")[0].status, "active");
    instance.cut = null;
    await pass(3_000);
    await until(() => tab.view().phase === "checked");
    assert.deepEqual(instance.asked, [null, ...[99, 199, 299, 399, 499, 599, 699, 799].map((index) => position(instance.list[index]))], "no page is asked twice");
    assert.equal(stored.rows(own("rcord-plugins"), "plugins")[0].status, "quarantined");
  });
});

test("a page that could not be applied is asked again, and the pages after it still take effect", async () => {
  await scene(async (page, stored) => {
    const instance = new Instance();
    instance.fill(650);
    instance.list[10] = entry(10, "plugin", PLUGIN_SHA);
    instance.list[120] = entry(120, "theme", THEME_SHA);
    stored.refuseOpen = (database) => database === own("rcord-plugins");
    const tab = await openTab(page, instance);
    tab.watch.watchMods("theme");
    await until(() => tab.view().phase === "failed");
    assert.equal(tab.view().trouble, "server");
    assert.equal(cursorOf(tab), null, "the position stays before the page that failed");
    const [themes] = stored.rows(own("rcord-studio"), "items") as unknown as { themes: { enabled: boolean }[] }[];
    assert.equal(themes.themes[1].enabled, false);
    stored.refuseOpen = null;
    await pass(3_000);
    await until(() => tab.view().phase === "checked");
    assert.equal(stored.rows(own("rcord-plugins"), "plugins")[0].status, "quarantined");
    assert.equal(cursorOf(tab), position(instance.list[649]));
  });
});

test("a list longer than one pass is walked in several, and no plugin starts before the end", async () => {
  await scene(async (page, stored) => {
    const instance = new Instance();
    instance.fill(3_200);
    instance.list[2] = entry(2, "theme", digest(2));
    instance.list[3_150] = entry(3_150, "soundpack", digest(3_150));
    const tab = await openTab(page, instance);
    const surfaces = await tab.load<Surfaces>("plugins/surfaces");
    const runtime = await tab.load<Runtime>("plugins/runtime");
    runtime.bootPlugins();
    await until(() => instance.asked.length === 30 && tab.view().nextAt !== null);
    assert.equal(tab.view().verified, false);
    assert.equal(get(surfaces.pluginHealth)["test.horloge"]?.watch, "unchecked");
    assert.equal(tab.notice(), null, "a long list is not a failure");
    await pass(20_000);
    await until(() => tab.view().phase === "checked");
    assert.equal(instance.asked.length, 32);
    assert.equal(tab.syncs().length, 2);
    await until(() => get(surfaces.pluginHealth)["test.horloge"]?.watch !== "unchecked");
    assert.notEqual(get(surfaces.pluginHealth)["test.horloge"]?.watch, "unchecked");
    assert.notEqual(stored.rows(own("rcord-plugins"), "plugins")[0].status, "quarantined");
  });
});

test("a server that never moves its position ends the walk as a failure", async () => {
  await scene(async (page) => {
    const instance = withOldCopies(5);
    const tab = await openTab(page, instance);
    let pages = 0;
    tab.serve = (path) => {
      if (!path.startsWith("/marketplace/revocations")) {
        return instance.serve(path);
      }
      pages += 1;
      return { status: 200, body: { revoked: [], cursor: "1-1", more: true } };
    };
    tab.watch.watchMods("theme");
    await until(() => tab.view().phase === "failed");
    assert.equal(pages, 2);
    assert.equal(tab.view().verified, false);
  });
});

test("an older server is still served by its short list, and an older client that rewrites the record loses nothing", async () => {
  await scene(async (page) => {
    const instance = withOldCopies(5);
    instance.paged = false;
    const tab = await openTab(page, instance);
    tab.watch.watchMods("theme");
    await until(() => tab.view().phase === "checked");
    assert.equal(tab.view().verified, true);
    assert.deepEqual(tab.calls.map((call) => call.path), ["/marketplace/sync"]);
    assert.equal(tab.registry.revokedHash(THEME_SHA), true);
    instance.paged = true;
    instance.fill(700);
    page.session.removeItem("rcord.market.lastSync");
    const updated = await openTab(page, instance);
    updated.watch.watchMods("theme");
    await until(() => updated.view().phase === "checked");
    assert.equal(instance.asked.length, 8);
    const { installed, blocked, revokedHashes } = JSON.parse(page.local.getItem("rcord.market.v1") ?? "{}") as Record<string, string[]>;
    page.local.setItem("rcord.market.v1", JSON.stringify({ installed, blocked, revokedHashes: revokedHashes.slice(-300) }));
    page.session.removeItem("rcord.market.lastSync");
    const back = await openTab(page, instance);
    assert.equal(back.registry.revokedHash(THEME_SHA), false);
    back.watch.watchMods("theme");
    await until(() => back.view().phase === "checked");
    assert.equal(instance.asked.length, 16, "the whole list is walked again");
    assert.equal(back.registry.revokedHash(THEME_SHA), true);
    assert.equal(back.registry.currentRegistry().revokedHashes.length, 705);
  });
});

test("each account keeps its own position, and one that leaves during the walk never moves the other's", async () => {
  await scene(async (page) => {
    const instance = withOldCopies(250);
    const tab = await openTab(page, instance);
    tab.watch.watchMods("theme");
    await until(() => tab.view().phase === "checked");
    const reached = cursorOf(tab);
    assert.equal(reached, position(instance.list[249]));
    instance.fill(200);
    tab.serve = (path) => {
      const reply = instance.serve(path);
      if (path.startsWith("/marketplace/revocations")) {
        tab.serve = instance.serve;
        tab.signIn("8");
      }
      return reply;
    };
    await pass(60_000);
    void tab.watch.checkMods();
    await until(() => tab.serve === instance.serve);
    await settle();
    tab.panels.relayDispatch("READY", {});
    await until(() => cursorOf(tab, "https://rcord.test|8") !== null && tab.view().phase === "checked");
    assert.equal(cursorOf(tab), reached, "the first account resumes from its own position");
    assert.equal(cursorOf(tab, "https://rcord.test|8"), position(instance.list[449]));
  });
});

test("an import first catches up with the instance, and refuses an old revoked file the device never saw", async () => {
  await scene(async (page) => {
    const archive = archiveOf("theme-with-preview");
    const sha256 = createHash("sha256").update(archive).digest("hex");
    const instance = new Instance();
    instance.list.push(entry(0, "theme", sha256));
    instance.fill(620);
    const tab = await openTab(page, instance);
    const packs = await tab.load<Packs>("mods/soundPacks");
    assert.equal((await packs.checkModBytes(archive)).ok, true, "the device alone cannot know");
    let answered: boolean | null = null;
    void tab.watch.checkBeforeImport().then((fresh) => {
      answered = fresh;
    });
    await until(() => answered !== null);
    assert.equal(answered, true);
    const refused = await packs.checkModBytes(archive);
    assert.ok(!refused.ok && /révoqué par l'administration/.test(refused.message));
  });
});

test("a file imported while the instance is unreachable is stopped once it answers", async () => {
  await scene(async (page, stored) => {
    const archive = archiveOf("theme-with-preview");
    const sha256 = createHash("sha256").update(archive).digest("hex");
    const instance = new Instance();
    instance.list.push(entry(0, "theme", sha256));
    instance.fill(620);
    const tab = await openTab(page, instance);
    tab.serve = null;
    tab.reply = "unreachable";
    let answered: boolean | null = null;
    void tab.watch.checkBeforeImport().then((fresh) => {
      answered = fresh;
    });
    await until(() => answered !== null);
    assert.equal(answered, false, "the user is told that nothing could be checked");
    const packs = await tab.load<Packs>("mods/soundPacks");
    const mods = await tab.load<ThemeMods>("mods/themeMods");
    await (await tab.load<Studio>("themeStudio")).loadStudio();
    const check = await packs.checkModBytes(archive);
    assert.ok(check.ok);
    assert.equal((await mods.installThemeMod(check.mod)).ok, true);
    const themes = (): { origin?: { sha256?: string }; enabled: boolean }[] =>
      (stored.rows(own("rcord-studio"), "items") as unknown as { themes: { origin?: { sha256?: string }; enabled: boolean }[] }[])[0].themes;
    assert.equal(themes().find((item) => item.origin?.sha256 === sha256)?.enabled, true);
    tab.serve = instance.serve;
    await pass(3_000);
    await until(() => tab.view().phase === "checked");
    assert.equal(themes().find((item) => item.origin?.sha256 === sha256)?.enabled, false);
    assert.equal((await mods.installThemeMod(check.mod)).ok, false, "and cannot come back");
  });
});

test("a slow instance does not hold an import back, and a revocation that lands during the consent still blocks it", async () => {
  await scene(async (page) => {
    const archive = archiveOf("theme-with-preview");
    const sha256 = createHash("sha256").update(archive).digest("hex");
    const tab = await openTab(page, new Instance());
    Object.defineProperty(globalThis, "fetch", { configurable: true, value: () => new Promise(() => undefined) });
    let answered: boolean | null = null;
    void tab.watch.checkBeforeImport().then((fresh) => {
      answered = fresh;
    });
    await pass(tab.watch.IMPORT_WAIT_MS - 1_000);
    assert.equal(answered, null);
    await pass(1_000);
    assert.equal(answered, false);
    const packs = await tab.load<Packs>("mods/soundPacks");
    const mods = await tab.load<ThemeMods>("mods/themeMods");
    const check = await packs.checkModBytes(archive);
    assert.ok(check.ok);
    tab.panels.relayDispatch("MOD_REVOKED", entry(1, "theme", sha256) as unknown as Record<string, unknown>);
    const outcome = await mods.installThemeMod(check.mod);
    assert.ok(!outcome.ok && /révoqué par l'administration/.test(outcome.error));
  });
});

test("activating a copy whose revocation is old is refused, and storage that refuses to write costs a new walk, never a miss", async () => {
  await scene(async (page, stored) => {
    const instance = withOldCopies(650);
    const [row] = stored.rows(own("rcord-plugins"), "plugins");
    stored.seed(own("rcord-plugins"), 1, { plugins: { keyPath: "id", rows: [{ ...row, status: "paused", reason: "Mis en pause par vous." }] }, archives: { keyPath: "id", rows: [] } });
    page.local.refuse = true;
    const tab = await openTab(page, instance);
    const store = await tab.load<PluginStore>("plugins/pluginStore");
    const runtime = await tab.load<Runtime>("plugins/runtime");
    const studio = await tab.load<Studio>("themeStudio");
    runtime.bootPlugins();
    tab.watch.watchMods("settings");
    await until(() => tab.view().phase === "checked");
    assert.equal(instance.asked.length, 7);
    await store.setStatus("test.horloge", "active", null);
    await runtime.syncPlugins(true);
    await settle();
    assert.equal(stored.rows(own("rcord-plugins"), "plugins")[0].status, "quarantined", "the plugin does not restart");
    await studio.loadStudio();
    const custom = await moduleOf<typeof import("../src/lib/customTheme.ts")>("customTheme", tab.id);
    await studio.changeThemes((themes) => custom.toggleTheme(themes, "piege", true));
    assert.equal(get(studio.studio).themes.find((entry) => entry.id === "piege")?.enabled, true, "the switch itself is saved");
    const worn = page.document.adoptedStyleSheets.map((sheet) => sheet.css).join("\n");
    assert.match(worn, /--libre/);
    assert.doesNotMatch(worn, /--piege/, "the revoked theme is not worn");
    page.session.removeItem("rcord.market.lastSync");
    const again = await openTab(page, instance);
    again.watch.watchMods("settings");
    await until(() => again.view().phase === "checked");
    assert.equal(instance.asked.length, 14);
  });
});
