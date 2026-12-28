import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { test } from "node:test";
import { get } from "svelte/store";
import type { VerifiedMod } from "../src/lib/mods/modFormat.ts";
import type { PluginMeta } from "../src/lib/plugins/pluginStore.ts";
import { storageEvent } from "./support/dom.ts";
import type { FakePage } from "./support/dom.ts";
import type { FakeDisk } from "./support/indexedDb.ts";
import { EMPTY, FREE_SHA, PACK_SHA, PLUGIN_SHA, THEME_SHA, Tab, pack, pass, plugin, revokedEvent, scene, settle, theme, until, own } from "./support/modTab.ts";
import type { CssBoot, Engine, Packs, PluginStore, Studio, Surfaces } from "./support/modTab.ts";
import { blockModule, moduleOf } from "./support/modules.ts";
import { onDevice } from "./support/pluginPage.ts";

type ThemeMods = typeof import("../src/lib/mods/themeMods.ts");
type Custom = typeof import("../src/lib/customTheme.ts");
type MarketText = typeof import("../src/lib/mods/marketText.ts");
type SafeMode = typeof import("../src/lib/safeMode.ts");
type Permissions = typeof import("../src/lib/plugins/permissions.ts");

const CLOCK = "test.horloge";
const NEW_SHA = "e".repeat(64);
const REGISTRY = "rcord.market.v1";
const COMPILED = own("rcord.customCss.compiled");
const SAFE = "rcord.customCss.safe";
const STEPS = 16;
const COMPONENTS = new URL("../src/components/", import.meta.url);
const PAGE_SWITCHES = ["market-verified-only", "pack-creator-normalize"];

function worn(page: FakePage): string {
  return page.document.adoptedStyleSheets.map((sheet) => sheet.css).join("\n");
}

async function turns(count: number): Promise<void> {
  for (let turn = 0; turn < count; turn += 1) {
    await new Promise((next) => setImmediate(next));
  }
}

async function signedIn(page: FakePage): Promise<Tab> {
  const tab = await new Tab(page).open();
  tab.listen();
  tab.watch.watchMods("settings");
  tab.signIn();
  tab.panels.relayDispatch("READY", {});
  await settle();
  return tab;
}

async function checked(tab: Tab): Promise<void> {
  await pass((await tab.load<MarketText>("mods/marketText")).FORCED_SYNC_SPACING_MS);
  void tab.watch.checkMods();
  await pass(1_000);
}

function modOf(kind: "theme" | "soundpack", id = "neuf"): VerifiedMod {
  return {
    sha256: NEW_SHA,
    bytes: 10,
    manifest: { id: `test.${id}`, name: "Neuf", version: "1.0.0", author: "Test", description: "", class: kind, styles: [], sounds: {}, permissions: [] },
    styles: [{ path: "styles/theme.css", css: `:root{--${id}:1}` }],
    sounds: [{ id: "chat.message", path: "sounds/a.wav", container: "wav", duration: 1, bytes: new Uint8Array(4) }],
  } as unknown as VerifiedMod;
}

function themesOn(disk: FakeDisk): string {
  const [record] = disk.rows(own("rcord-studio"), "items");
  return (record.themes as { id: string; enabled: boolean }[]).map((entry) => `${entry.id}:${entry.enabled ? "on" : "off"}`).join(" ");
}

function forget(page: FakePage, tab: Tab, disk: FakeDisk): void {
  page.local.removeItem(REGISTRY);
  tab.registry.marketRegistry.set({ installed: {}, blocked: {}, revokedHashes: [], cursors: {}, updates: {}, withdrawn: [], elsewhere: [], checkedAt: null });
  disk.seed(own("rcord-studio"), 1, { items: { keyPath: "id", rows: [{ id: "themes", themes: [theme("libre", "Libre", FREE_SHA), theme("piege", "Piège", THEME_SHA)] }] } });
}

for (const [how, byHash] of [
  ["its fingerprint", true],
  ["the identifier it was installed under", false],
] as const) {
  const event = (kind: string, sha256: string): Record<string, unknown> => ({ ...revokedEvent(kind, sha256), sha256: byHash ? [sha256] : [] });
  const installed = (tab: Tab, kind: "theme" | "soundpack" | "plugin", localId: string, sha256: string): void =>
    tab.registry.recordInstalled({ modId: "42", manifestId: "test.piege", kind, localId, versionId: "1", version: "1.0.0", sha256, name: "Piège", installedAt: 1 });

  test(`a theme and a sound pack revoked by ${how} stop at once on a device that can no longer save anything, and stay stopped`, async () => {
    await scene(async (page, disk) => {
      const tab = await signedIn(page);
      const studio = await tab.load<Studio>("themeStudio");
      const packs = await tab.load<Packs>("mods/soundPacks");
      const engine = await tab.load<Engine>("audio/soundEngine");
      await studio.loadStudio();
      await packs.refreshPackOverrides();
      assert.match(worn(page), /--piege/);
      assert.equal(engine.soundSource("chat.message"), "pack");
      disk.refusePut = () => true;
      installed(tab, "theme", "piege", THEME_SHA);
      tab.panels.relayDispatch("MOD_REVOKED", event("theme", THEME_SHA));
      await settle();
      assert.doesNotMatch(worn(page), /--piege/, "the revoked theme leaves the page");
      assert.match(worn(page), /--libre/, "the other one stays");
      installed(tab, "soundpack", "carillon", PACK_SHA);
      tab.panels.relayDispatch("MOD_REVOKED", event("soundpack", PACK_SHA));
      await settle();
      assert.equal(engine.soundSource("chat.message"), "native", "the revoked pack falls silent");
      assert.equal(themesOn(disk), "libre:on piege:on", "nothing could be saved");
      await studio.loadStudio();
      await packs.refreshPackOverrides();
      assert.doesNotMatch(worn(page), /--piege/);
      assert.equal(engine.soundSource("chat.message"), "native");
    });
  });

  test(`a running plugin revoked by ${how} stops at once on a device that can no longer save anything, and stays stopped`, async () => {
    await onDevice([CLOCK], async (device) => {
      const page = await device.newTab().visit({ navigation: "navigate" });
      assert.deepEqual(page.frames(), [CLOCK]);
      const sha256 = device.disk.rows(own("rcord-plugins"), "plugins")[0].sha256 as string;
      installed(page.modules, "plugin", CLOCK, sha256);
      device.disk.refusePut = () => true;
      page.modules.panels.relayDispatch("MOD_REVOKED", event("plugin", sha256));
      await settle();
      assert.deepEqual(page.frames(), []);
      assert.deepEqual(device.status()[CLOCK], ["active", null], "nothing could be saved");
      await page.runtime.syncPlugins(true);
      await settle();
      assert.deepEqual(page.frames(), []);
      device.disk.refusePut = null;
      await page.runtime.syncPlugins(true);
      await settle();
      assert.deepEqual([page.frames(), device.status()[CLOCK][0]], [[], "quarantined"], "the quarantine is saved as soon as it can be");
    });
  });
}

test("of two revoked themes, one that cannot be switched off on the device never spares the other", async () => {
  await scene(async (page, disk) => {
    const tab = await signedIn(page);
    const studio = await tab.load<Studio>("themeStudio");
    await studio.loadStudio();
    let room = 0;
    disk.refusePut = () => (room += 1) === 1;
    tab.reply = { status: 200, body: { ...EMPTY, revoked: [{ ...revokedEvent("theme", THEME_SHA), id: "42" }, { ...revokedEvent("theme", FREE_SHA), id: "43", reason: "Suit les gens" }] } };
    await checked(tab);
    const { blocked } = get(tab.registry.marketRegistry);
    assert.deepEqual([blocked["theme:piege"]?.reason, blocked["theme:libre"]?.reason], ["Vole les jetons", "Suit les gens"]);
    assert.equal(get(tab.panels.toasts).length, 2, "each one is announced");
    assert.doesNotMatch(worn(page), /--piege|--libre/);
    assert.equal(themesOn(disk), "libre:off piege:on", "the one the device refused to save did not hold the other back");
    disk.refusePut = null;
    await checked(tab);
    assert.equal(themesOn(disk), "libre:off piege:off", "both are switched off once the device can save again");
    assert.equal(get(tab.panels.toasts).length, 2, "and nothing is announced twice");
  });
});

test("a theme worn since the start leaves when it is revoked, whatever part of rcord cannot load", async () => {
  await scene(async (page, disk) => {
    const first = await signedIn(page);
    await (await first.load<Studio>("themeStudio")).loadStudio();
    const compiled = page.local.getItem(COMPILED);
    assert.match(compiled ?? "", /--piege/);
    for (const missing of [["marketGuard"], ["marketGuard", "themeStudio"]]) {
      page.document.adoptedStyleSheets = [];
      page.local.setItem(COMPILED, compiled ?? "");
      page.local.setItem(own("rcord.customCss.version"), "3");
      page.local.removeItem(REGISTRY);
      const tab = await new Tab(page).open();
      tab.listen();
      missing.forEach((name) => blockModule(name, true));
      try {
        await (await tab.load<CssBoot>("cssBoot")).bootCustomCss();
        tab.signIn();
        await settle();
        assert.match(worn(page), /--piege/, missing.join(" and "));
        tab.panels.relayDispatch("MOD_REVOKED", revokedEvent("theme", THEME_SHA));
        await settle();
        assert.doesNotMatch(worn(page), /--piege/, missing.join(" and "));
        assert.equal(/--libre/.test(worn(page)), missing.length === 1, "the others stay as long as rcord can tell them apart");
      } finally {
        missing.forEach((name) => blockModule(name, false));
      }
    }
    assert.equal(themesOn(disk), "libre:on piege:on");
  });
});

test("a sound pack and a running plugin stop at once when they are revoked, even while the module that applies revocations cannot load", async () => {
  await scene(async (page) => {
    blockModule("marketGuard", true);
    try {
      const tab = await signedIn(page);
      const engine = await tab.load<Engine>("audio/soundEngine");
      await (await tab.load<Packs>("mods/soundPacks")).refreshPackOverrides();
      assert.equal(engine.soundSource("chat.message"), "pack");
      tab.panels.relayDispatch("MOD_REVOKED", revokedEvent("soundpack", PACK_SHA));
      await settle();
      assert.equal(engine.soundSource("chat.message"), "native");
    } finally {
      blockModule("marketGuard", false);
    }
  });
  await onDevice([CLOCK], async (device) => {
    const page = await device.newTab().visit({ navigation: "navigate" });
    assert.deepEqual(page.frames(), [CLOCK]);
    blockModule("marketGuard", true);
    try {
      page.modules.panels.relayDispatch("MOD_REVOKED", revokedEvent("plugin", device.disk.rows(own("rcord-plugins"), "plugins")[0].sha256 as string));
      await settle();
      assert.deepEqual(page.frames(), []);
    } finally {
      blockModule("marketGuard", false);
    }
  });
});

test("a revocation never strips someone who wears only their own themes, even when the studio cannot load", async () => {
  await scene(async (page, disk) => {
    disk.seed(own("rcord-studio"), 1, { items: { keyPath: "id", rows: [{ id: "themes", themes: [theme("maison", "Maison", null)] }] } });
    const first = await signedIn(page);
    await (await first.load<Studio>("themeStudio")).loadStudio();
    page.document.adoptedStyleSheets = [];
    const tab = await new Tab(page).open();
    tab.listen();
    blockModule("themeStudio", true);
    try {
      await (await tab.load<CssBoot>("cssBoot")).bootCustomCss();
      tab.watch.watchMods("settings");
      tab.signIn();
      await settle();
      tab.panels.relayDispatch("MOD_REVOKED", revokedEvent("theme", THEME_SHA));
      await settle();
      assert.match(worn(page), /--maison/);
    } finally {
      blockModule("themeStudio", false);
    }
  });
});

test("a device that cannot read its themes keeps the look it saved for the next start", async () => {
  await scene(async (page, disk) => {
    const tab = await signedIn(page);
    const studio = await tab.load<Studio>("themeStudio");
    await studio.loadStudio();
    const compiled = page.local.getItem(COMPILED);
    assert.match(compiled ?? "", /--libre/);
    const other = await signedIn(page);
    const late = await other.load<Studio>("themeStudio");
    disk.refuseOpen = (database) => database === own("rcord-studio");
    await late.loadStudio();
    assert.equal(page.local.getItem(COMPILED), compiled);
    disk.refuseOpen = null;
    await late.loadStudio();
    assert.deepEqual(get(late.studio).themes.map((entry) => entry.id), ["libre", "piege"]);
  });
});

test("a pack revoked at any moment while its sounds are being read is never played", async () => {
  await scene(async (page, disk) => {
    blockModule("marketGuard", true);
    for (let step = 0; step < STEPS; step += 1) {
      page.local.removeItem(REGISTRY);
      const tab = await signedIn(page);
      const packs = await tab.load<Packs>("mods/soundPacks");
      const engine = await tab.load<Engine>("audio/soundEngine");
      const refreshed = packs.refreshPackOverrides();
      await turns(step);
      tab.panels.relayDispatch("MOD_REVOKED", revokedEvent("soundpack", PACK_SHA));
      await refreshed;
      await settle();
      assert.equal(engine.soundSource("chat.message"), "native", `revoked after ${step} turns`);
    }
    assert.equal(disk.rows(own("rcord-mods"), "packs").length, 1);
  });
});

test("safe mode entered at any moment while the sounds of a pack are being read keeps it silent", async () => {
  await scene(async (page) => {
    for (let step = 0; step < STEPS; step += 1) {
      page.local.removeItem(SAFE);
      const tab = await signedIn(page);
      const link = await tab.load<typeof import("../src/lib/mods/packLink.ts")>("mods/packLink");
      const engine = await tab.load<Engine>("audio/soundEngine");
      page.local.setItem(own(link.PACKS_FLAG_KEY), "1");
      const linked = link.linkPacks();
      await turns(step);
      (await tab.load<SafeMode>("safeMode")).enterSafeMode("shortcut");
      await linked;
      await settle();
      assert.equal(engine.soundSource("chat.message"), "native", `safe mode after ${step} turns`);
    }
  });
});

test("a theme revoked in another tab while this one starts is not worn from the look saved before", async () => {
  await scene(async (page) => {
    const first = await signedIn(page);
    const studio = await first.load<Studio>("themeStudio");
    await studio.loadStudio();
    page.document.adoptedStyleSheets = [];
    const late = await new Tab(page).open();
    late.listen();
    const booting = (await late.load<CssBoot>("cssBoot")).bootCustomCss();
    first.registry.rememberRevoked([THEME_SHA]);
    await booting;
    await settle();
    const seen = worn(page);
    assert.doesNotMatch(seen, /--piege/);
    assert.match(seen, /--libre/);
  });
});

test("a mod revoked while it is being installed is neither used nor announced as installed", async () => {
  await scene(async (page, disk) => {
    const tab = await signedIn(page);
    const studio = await tab.load<Studio>("themeStudio");
    const themes = await tab.load<ThemeMods>("mods/themeMods");
    const packs = await tab.load<Packs>("mods/soundPacks");
    const engine = await tab.load<Engine>("audio/soundEngine");
    await studio.loadStudio();
    const installing = themes.installThemeMod(modOf("theme"));
    tab.panels.relayDispatch("MOD_REVOKED", revokedEvent("theme", NEW_SHA));
    assert.deepEqual(await installing, { ok: false, error: "Ce mod a été révoqué par l'administration de l'instance : son installation est bloquée." });
    await settle();
    assert.doesNotMatch(worn(page), /--neuf/);
    forget(page, tab, disk);
    await packs.loadPacks();
    await packs.removePack("carillon");
    const adding = packs.installSoundPack(modOf("soundpack"), new Map(), "import");
    tab.panels.relayDispatch("MOD_REVOKED", revokedEvent("soundpack", NEW_SHA));
    const outcome = await adding;
    await settle();
    assert.equal(outcome.ok, false);
    assert.equal(engine.soundSource("chat.message"), "native");
  });
});

test("an older reading of the themes never brings back a theme removed meanwhile", async () => {
  await scene(async (page, disk) => {
    const tab = await signedIn(page);
    const studio = await tab.load<Studio>("themeStudio");
    const custom = await moduleOf<Custom>("customTheme", tab.id);
    for (let step = 0; step < STEPS; step += 1) {
      forget(page, tab, disk);
      await studio.loadStudio();
      const reading = studio.loadStudio();
      await turns(step);
      await Promise.all([reading, studio.changeThemes((themes) => custom.removeTheme(themes, "piege"))]);
      await settle();
      assert.deepEqual([get(studio.studio).themes.map((entry) => entry.id), /--piege/.test(worn(page)), themesOn(disk)], [["libre"], false, "libre:on"], `removed after ${step} turns`);
    }
  });
});

test("a revocation applied while a theme is being added loses neither, at any moment", async () => {
  await scene(async (page, disk) => {
    const tab = await signedIn(page);
    const studio = await tab.load<Studio>("themeStudio");
    const custom = await moduleOf<Custom>("customTheme", tab.id);
    for (let step = 0; step < STEPS; step += 1) {
      forget(page, tab, disk);
      await studio.loadStudio();
      tab.panels.relayDispatch("MOD_REVOKED", revokedEvent("theme", THEME_SHA));
      await turns(step);
      await studio.changeThemes((themes) => custom.addTheme(themes, theme("ajout", "Ajout", null) as never));
      await settle();
      assert.equal(themesOn(disk), "libre:on piege:off ajout:on", `added after ${step} turns`);
      assert.deepEqual(get(studio.studio).themes.map((entry) => entry.id), ["libre", "piege", "ajout"]);
      assert.doesNotMatch(worn(page), /--piege/);
      assert.match(worn(page), /--ajout/);
    }
  });
});

test("two tabs that change their themes in turn keep both changes", async () => {
  await scene(async (page, disk) => {
    const [left, right] = [await signedIn(page), await signedIn(page)];
    const [one, other] = [await left.load<Studio>("themeStudio"), await right.load<Studio>("themeStudio")];
    const custom = await moduleOf<Custom>("customTheme", left.id);
    await one.loadStudio();
    await other.loadStudio();
    assert.equal(await one.changeThemes((themes) => custom.addTheme(themes, theme("ajout", "Ajout", null) as never)), null);
    assert.equal(await other.changeThemes((themes) => custom.toggleTheme(themes, "libre", false)), null);
    assert.equal(themesOn(disk), "libre:off piege:on ajout:on");
    assert.deepEqual(get(other.studio).themes.map((entry) => entry.id), ["libre", "piege", "ajout"], "the second tab now shows both");
    const full = await one.changeThemes((themes) => custom.addTheme(themes, { ...theme("lourd", "Lourd", null), css: "a".repeat(300_000) } as never));
    assert.match(full ?? "", /Plafond de 256 Ko dépassé/);
    assert.equal(themesOn(disk), "libre:off piege:on ajout:on", "a refused change writes nothing");
  });
});

test("two tabs that change the guided look in turn keep both changes, and a reset keeps the wallpaper chosen in the other tab", async () => {
  await scene(async (page) => {
    const [left, right] = [await signedIn(page), await signedIn(page)];
    const [one, other] = [await left.load<Studio>("themeStudio"), await right.load<Studio>("themeStudio")];
    await one.loadStudio();
    await other.loadStudio();
    const stored = () => JSON.parse(page.local.getItem(own(one.GUIDED_KEY)) ?? "{}");
    assert.deepEqual([one.patchGuided({ density: "compact", wallpaper: true }), other.patchGuided({ radius: 2 })], [true, true]);
    assert.deepEqual([stored().density, stored().radius, stored().wallpaper], ["compact", 2, true]);
    assert.deepEqual([get(other.studio).guided.density, get(other.studio).guided.radius], ["compact", 2], "the second tab now wears both");
    assert.equal(one.resetGuided(), true);
    assert.deepEqual([stored().density, stored().radius, stored().wallpaper], ["default", null, true]);
  });
});

async function afterReload(page: FakePage): Promise<string> {
  page.document.adoptedStyleSheets = [];
  const tab = await new Tab(page).open();
  tab.listen();
  await (await tab.load<CssBoot>("cssBoot")).bootCustomCss();
  await settle();
  return worn(page);
}

const CROSSED: ReadonlyArray<readonly [what: string, first: (studio: Studio, custom: Custom) => unknown, second: (studio: Studio, tab: Tab) => unknown, kept: readonly RegExp[], gone: readonly RegExp[]]> = [
  ["a theme removed", (studio) => studio.deleteTheme("libre"), (studio) => studio.patchGuided({ radius: 2 }), [/--piege/, /2px/], [/--libre/]],
  ["a theme switched off", (studio, custom) => studio.changeThemes((themes) => custom.toggleTheme(themes, "libre", false)), (studio) => studio.patchGuided({ radius: 2 }), [/--piege/, /2px/], [/--libre/]],
  ["a theme added", (studio, custom) => studio.changeThemes((themes) => custom.addTheme(themes, theme("ajout", "Ajout", null) as never)), (studio) => studio.patchGuided({ radius: 2 }), [/--libre/, /--ajout/, /2px/], []],
  ["a guided setting, while the other tab ends a trial", (studio) => studio.patchGuided({ radius: 2 }), (studio) => studio.endTrial(), [/--libre/, /2px/], [/--neuf/]],
  ["a guided setting, while the other tab learns a revocation", (studio) => studio.patchGuided({ radius: 2 }), (_, tab) => tab.registry.rememberRevoked([THEME_SHA]), [/--libre/, /2px/], [/--piege/]],
];

test("what one tab changes in the look is still there after a reload, whatever another tab does without having read it", async () => {
  for (const [what, first, second, kept, gone] of CROSSED) {
    await scene(async (page) => {
      const [left, right] = [await signedIn(page), await signedIn(page)];
      const [one, other] = [await left.load<Studio>("themeStudio"), await right.load<Studio>("themeStudio")];
      await one.loadStudio();
      await other.loadStudio();
      assert.equal(other.startTrial(modOf("theme")), "worn");
      await first(one, await moduleOf<Custom>("customTheme", left.id));
      await settle();
      await second(other, right);
      await settle();
      const seen = await afterReload(page);
      kept.forEach((mark) => assert.match(seen, mark, what));
      gone.forEach((mark) => assert.doesNotMatch(seen, mark, what));
      assert.equal(await afterReload(page), seen, "the next start wears the same look");
    });
  }
});

test("the first theme added in one tab is worn after a reload, even when the other tab, which knows of none, clears its own look", async () => {
  await scene(async (page, disk) => {
    disk.seed(own("rcord-studio"), 1, { items: { keyPath: "id", rows: [] } });
    const [left, right] = [await signedIn(page), await signedIn(page)];
    const [one, other] = [await left.load<Studio>("themeStudio"), await right.load<Studio>("themeStudio")];
    const custom = await moduleOf<Custom>("customTheme", left.id);
    await one.loadStudio();
    await other.loadStudio();
    other.patchGuided({ radius: 2 });
    await one.changeThemes((themes) => custom.addTheme(themes, theme("ajout", "Ajout", null) as never));
    other.resetGuided();
    const seen = await afterReload(page);
    assert.match(seen, /--ajout/);
    assert.doesNotMatch(seen, /2px/);
  });
});

test("an active plugin added in one tab still starts after a reload when the other tab, which does not know it, removes, pauses or adds one", async () => {
  const paused = (id: string) => ({ ...plugin(id, PLUGIN_SHA), status: "paused" }) as unknown as PluginMeta;
  const acts: ReadonlyArray<readonly [what: string, act: (store: PluginStore) => Promise<unknown>, left: readonly string[]]> = [
    ["removes", (store) => store.deletePlugin("test.un"), ["test.deux"]],
    ["pauses", (store) => store.patchPlugin("test.un", { status: "paused" }), ["test.deux", "test.un"]],
    ["adds", (store) => store.savePlugin(paused("test.trois"), new Uint8Array(4)), ["test.deux", "test.trois", "test.un"]],
  ];
  for (const [what, act, left] of acts) {
    await scene(async (page, disk) => {
      disk.seed(own("rcord-plugins"), 1, { plugins: { keyPath: "id", rows: [paused("test.un") as unknown as Record<string, unknown>] }, archives: { keyPath: "id", rows: [] } });
      const [one, other] = [await (await signedIn(page)).load<PluginStore>("plugins/pluginStore"), await (await signedIn(page)).load<PluginStore>("plugins/pluginStore")];
      await one.loadPlugins(true);
      await other.loadPlugins(true);
      await one.savePlugin(plugin("test.deux", PLUGIN_SHA) as unknown as PluginMeta, new Uint8Array(4));
      await act(other);
      assert.equal(page.local.getItem(own(other.PLUGINS_FLAG_KEY)), "1", what);
      assert.deepEqual(other.storedPlugins().map((entry) => entry.id), left, what);
    });
  }
});

test("a guided setting that cannot be saved is said, stays worn and is kept by the next change, a theme change included", async () => {
  await scene(async (page) => {
    const tab = await signedIn(page);
    const studio = await tab.load<Studio>("themeStudio");
    const custom = await moduleOf<Custom>("customTheme", tab.id);
    await studio.loadStudio();
    const seen = () => [get(studio.studio).guided.density, get(studio.studio).guided.radius];
    page.local.refuse = true;
    assert.equal(studio.patchGuided({ density: "compact" }), false);
    assert.equal(await studio.changeThemes((themes) => custom.toggleTheme(themes, "libre", false)), null);
    assert.deepEqual(seen(), ["compact", null]);
    assert.equal(studio.patchGuided({ radius: 2 }), false);
    assert.deepEqual(seen(), ["compact", 2]);
    assert.match(worn(page), /2px/);
    assert.equal(page.local.getItem(own(studio.GUIDED_KEY)), null);
    page.local.refuse = false;
    assert.equal(studio.patchGuided({ cardOpacity: 80 }), true);
    const { density, radius, cardOpacity } = JSON.parse(page.local.getItem(own(studio.GUIDED_KEY)) ?? "{}");
    assert.deepEqual([density, radius, cardOpacity], ["compact", 2, 80]);
  });
});

function stackOn(disk: FakeDisk): string {
  const names = new Map(disk.rows(own("rcord-mods"), "packs").map((row) => [row.id, row.name]));
  const [record] = disk.rows(own("rcord-mods"), "state");
  return (record.entries as { id: string; enabled: boolean }[]).map((entry) => `${names.get(entry.id) ?? "?"}:${entry.enabled ? "on" : "off"}`).join(" ");
}

test("two tabs that change their sound packs in turn keep both changes", async () => {
  await scene(async (page, disk) => {
    const [left, right] = [await signedIn(page), await signedIn(page)];
    const [one, other] = [await left.load<Packs>("mods/soundPacks"), await right.load<Packs>("mods/soundPacks")];
    await one.loadPacks();
    await other.loadPacks();
    const added = await one.installSoundPack(modOf("soundpack"), new Map(), "import");
    assert.equal(added.ok, true);
    await other.togglePack("carillon", false);
    assert.equal(stackOn(disk), "Neuf:on carillon:off");
    assert.deepEqual(get(other.packState).packs.map((entry) => entry.name).sort(), ["Neuf", "carillon"], "the second tab now shows both");
    assert.equal((await one.installSoundPack(modOf("soundpack", "autre"), new Map(), "import")).ok, true);
    assert.match(stackOn(disk), / carillon:off$/, "a pack added from an older list does not switch the other one on again");
  });
});

test("a revocation applied while a sound pack is being added loses neither, at any moment", async () => {
  await scene(async (page, disk) => {
    const tab = await signedIn(page);
    const packs = await tab.load<Packs>("mods/soundPacks");
    for (let step = 0; step < STEPS; step += 1) {
      forget(page, tab, disk);
      disk.seed(own("rcord-mods"), 1, {
        packs: { keyPath: "id", rows: [pack("carillon", PACK_SHA)] },
        sounds: { keyPath: "key", rows: [{ key: "carillon/chat.message", bytes: new ArrayBuffer(4) }] },
        state: { keyPath: "id", rows: [{ id: "stack", entries: [{ id: "carillon", enabled: true, normalize: false }] }] },
      });
      await packs.loadPacks(true);
      tab.panels.relayDispatch("MOD_REVOKED", revokedEvent("soundpack", PACK_SHA));
      await turns(step);
      assert.equal((await packs.installSoundPack(modOf("soundpack"), new Map(), "import")).ok, true);
      await settle();
      assert.equal(stackOn(disk), "Neuf:on carillon:off", `added after ${step} turns`);
    }
  });
});

test("a permission changed while a plugin is put in quarantine loses neither, and a plugin removed elsewhere stays removed", async () => {
  await scene(async (page, disk) => {
    const [left, right] = [await signedIn(page), await signedIn(page)];
    const [one, other] = [await left.load<PluginStore>("plugins/pluginStore"), await right.load<PluginStore>("plugins/pluginStore")];
    const seed = (): void => disk.seed(own("rcord-plugins"), 1, { plugins: { keyPath: "id", rows: [{ ...plugin(CLOCK, PLUGIN_SHA), granted: ["ui.toast"] }] }, archives: { keyPath: "id", rows: [] } });
    const held = (): unknown => disk.rows(own("rcord-plugins"), "plugins").map((row) => [row.status, row.granted]);
    for (let step = 0; step < STEPS; step += 1) {
      seed();
      await one.loadPlugins(true);
      await other.loadPlugins(true);
      const stopped = one.setStatus(CLOCK, "quarantined", "Essai");
      await turns(step);
      await Promise.all([stopped, one.patchPlugin(CLOCK, { granted: [] })]);
      assert.deepEqual(held(), [["quarantined", []]], `permission changed after ${step} turns`);
      seed();
      await one.loadPlugins(true);
      await other.loadPlugins(true);
      const removed = one.deletePlugin(CLOCK);
      await turns(step);
      await Promise.all([removed, other.patchPlugin(CLOCK, { granted: [] })]);
      assert.deepEqual(held(), [], `removed ${step} turns before`);
    }
  });
});

test("a plugin update and an accepted permission start from what is stored, so neither brings back what another tab has just taken away", async () => {
  await scene(async (page, disk) => {
    const [left, right] = [await signedIn(page), await signedIn(page)];
    const [one, other] = [await left.load<PluginStore>("plugins/pluginStore"), await right.load<PluginStore>("plugins/pluginStore")];
    const { acceptPending, planUpdate, switchGrant } = await moduleOf<Permissions>("plugins/permissions", left.id);
    const [css, panel, toast] = ["theme:css", "ui:panel", "notifications:toast"];
    const before = { ...plugin(CLOCK, PLUGIN_SHA), permissions: [css, panel, toast], granted: [css, panel], pending: [toast], status: "paused" };
    const held = (): unknown[] => disk.rows(own("rcord-plugins"), "plugins").map((row) => [row.version, row.granted, row.pending, row.status]);
    const actions: [string, (known: PluginMeta) => Promise<unknown>, unknown[]][] = [
      ["update", (known) => one.savePlugin({ ...known, version: "9.0.0", ...planUpdate(known, known.permissions) }, new Uint8Array(1), (stored) => planUpdate(stored, known.permissions)), ["9.0.0", [panel], [toast], "quarantined"]],
      ["accepted permission", () => one.patchPlugin(CLOCK, (stored) => acceptPending(stored, [toast])), [before.version, [panel, toast], [], "quarantined"]],
      ["switch", () => one.patchPlugin(CLOCK, (stored) => ({ granted: switchGrant(stored, panel, false) })), [before.version, [], [toast], "quarantined"]],
    ];
    for (const [name, act, expected] of actions) {
      for (let step = 0; step < STEPS; step += 1) {
        disk.seed(own("rcord-plugins"), 1, { plugins: { keyPath: "id", rows: [before] }, archives: { keyPath: "id", rows: [] } });
        await one.loadPlugins(true);
        const [known] = one.storedPlugins();
        const elsewhere = other.patchPlugin(CLOCK, (stored) => ({ granted: switchGrant(stored, css, false), status: "quarantined", reason: "Essai" }));
        await turns(step);
        await Promise.all([elsewhere, act(known)]);
        assert.deepEqual(held(), [expected], `${name}, ${step} turns after the other tab`);
      }
    }
  });
});

test("accepting new permissions covers only the ones the page shows, and a switch never grants what the plugin no longer asks for", async () => {
  await scene(async (page) => {
    const tab = await signedIn(page);
    const { acceptPending, switchGrant } = await moduleOf<Permissions>("plugins/permissions", tab.id);
    const stored = { permissions: ["a", "b", "c"], granted: ["a"], pending: ["b", "c"], status: "paused" as const, reason: "Nouvelle permission à accepter." };
    assert.deepEqual(acceptPending(stored, ["b"]), { ...stored, granted: ["a", "b"], pending: ["c"] });
    assert.deepEqual(acceptPending(stored, ["b", "c", "d"]), { ...stored, granted: ["a", "b", "c"], pending: [], status: "active", reason: null });
    assert.deepEqual([switchGrant(stored, "b", true), switchGrant(stored, "d", true), switchGrant(stored, "a", false)], [["a", "b"], ["a"], []]);
  });
});

test("the mod pages plan every plugin update and every permission from the stored record", () => {
  const sources = readdirSync(COMPONENTS, { recursive: true, encoding: "utf8" }).filter((file) => file.endsWith(".svelte")).map((file) => readFileSync(new URL(file.replaceAll("\\", "/"), COMPONENTS), "utf8"));
  const lines = sources.flatMap((source) => source.split("\n"));
  const updates = lines.filter((line) => line.includes("savePlugin(") && line.includes("planUpdate("));
  const plans = lines.filter((line) => /(?:acceptPending|switchGrant)\(/.test(line));
  assert.deepEqual([updates.length, plans.length], [4, 4]);
  assert.deepEqual(updates.filter((line) => !line.includes("(held) => planUpdate(held, ")), []);
  assert.deepEqual(plans.filter((line) => !/\(held\) => (?:acceptPending\(held, |\(\{ granted: switchGrant\(held, )/.test(line)), []);
});

test("a plugin stopped for misbehaving does not come back when its quarantine cannot be saved, and rcord says until when", async () => {
  await onDevice([CLOCK], async (device) => {
    const page = await device.newTab().visit({ navigation: "navigate" });
    page.frame(CLOCK).say('m{"ready":1}');
    await settle();
    device.disk.refusePut = () => true;
    page.frame(CLOCK).say("s70000");
    await settle();
    assert.deepEqual([page.frames(), device.status()[CLOCK]], [[], ["active", null]]);
    assert.match(page.shown.at(-1)?.body ?? "", /Il reste désactivé, mais seulement jusqu'au prochain rechargement/);
    await page.runtime.syncPlugins(true);
    await settle();
    assert.deepEqual(page.frames(), [], "a synchronisation does not start it again");
    page.page.local.setItem(SAFE, "1");
    page.page.window.dispatchEvent(storageEvent(SAFE));
    await settle();
    page.page.local.removeItem(SAFE);
    page.page.window.dispatchEvent(storageEvent(SAFE));
    await settle();
    assert.deepEqual(page.frames(), [], "nor does leaving safe mode");
    const surfaces = await page.modules.load<Surfaces>("plugins/surfaces");
    assert.equal(get(surfaces.pluginHealth)[CLOCK]?.watch, "stopped");
  });
});

test("the trial of a theme never outlives the page that offers it, whenever that page closes", async () => {
  await scene(async (page) => {
    const tab = await signedIn(page);
    const studio = await tab.load<Studio>("themeStudio");
    const mods = await tab.load<ThemeMods>("mods/themeMods");
    await studio.loadStudio();
    const before = worn(page);
    let started = 0;
    for (let step = 0; step < STEPS; step += 1) {
      let deliver: (mod: VerifiedMod) => void = () => undefined;
      const stand = mods.trialStand();
      const starting = stand.begin(() => new Promise((done) => (deliver = done)));
      if (step > 0) {
        deliver(modOf("theme"));
        await turns(step);
      }
      started += /--neuf/.test(worn(page)) ? 1 : 0;
      stand.leave();
      deliver(modOf("theme"));
      await starting;
      await settle();
      assert.deepEqual([worn(page), get(studio.studio).trial], [before, null], `the page closes after ${step} turns`);
    }
    assert.ok(started > 0 && started < STEPS, `the trial had started in ${started} of ${STEPS} cases`);
  });
});

test("a theme whose deletion cannot be saved keeps its revocation and its installation, which leave once it is deleted", async () => {
  await scene(async (page, disk) => {
    const tab = await signedIn(page);
    const studio = await tab.load<Studio>("themeStudio");
    tab.registry.recordInstalled({ modId: "42", manifestId: "test.piege", kind: "theme", localId: "piege", versionId: "1", version: "1.0.0", sha256: THEME_SHA, name: "Piège", installedAt: 1 });
    tab.panels.relayDispatch("MOD_REVOKED", { ...revokedEvent("theme", THEME_SHA), sha256: [] });
    await settle();
    const known = (): boolean[] => {
      const registry = tab.registry.currentRegistry();
      return [tab.registry.blockedFor(registry, "theme", "piege") !== null, tab.registry.installedFor(registry, "42") !== null];
    };
    const told = (): number => tab.calls.filter((call) => call.path === "/marketplace/mods/42/install").length;
    assert.deepEqual([themesOn(disk), known(), told()], ["libre:on piege:off", [true, true], 0]);
    disk.refusePut = () => true;
    await assert.rejects(studio.deleteTheme("piege"));
    await settle();
    assert.deepEqual([themesOn(disk), known(), told()], ["libre:on piege:off", [true, true], 0]);
    disk.refusePut = null;
    await studio.deleteTheme("piege");
    await settle();
    assert.deepEqual([themesOn(disk), known(), told()], ["libre:on", [false, false], 1]);
  });
});

test("a change that the browser refuses at the last moment always ends with an error, never with a page that waits", async () => {
  await scene(async (page, disk) => {
    const tab = await signedIn(page);
    const studio = await tab.load<Studio>("themeStudio");
    const packs = await tab.load<Packs>("mods/soundPacks");
    const store = await tab.load<PluginStore>("plugins/pluginStore");
    disk.seed(own("rcord-plugins"), 1, { plugins: { keyPath: "id", rows: [plugin(CLOCK, PLUGIN_SHA)] }, archives: { keyPath: "id", rows: [] } });
    await Promise.all([studio.loadStudio(), packs.loadPacks(), store.loadPlugins(true)]);
    const [worn] = get(packs.packState).packs;
    const [clock] = store.storedPlugins();
    const image = new File([new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13, 0x49, 0x48, 0x44, 0x52])], "fond.png", { type: "image/png" });
    const changes: Record<string, () => Promise<unknown>> = {
      "background image": () => studio.storeWallpaper(image),
      "background image removed": () => studio.dropWallpaper(),
      theme: () => studio.changeThemes((themes) => [...themes].reverse()),
      "theme deleted": () => studio.deleteTheme("piege"),
      pack: () => packs.togglePack(worn.id, false),
      "pack deleted": () => packs.removePack(worn.id),
      plugin: () => store.savePlugin(clock, new Uint8Array(1)),
      permission: () => store.patchPlugin(CLOCK, { granted: [] }),
      "plugin deleted": () => store.deletePlugin(CLOCK),
    };
    disk.refuseCommit = () => true;
    for (const [name, change] of Object.entries(changes)) {
      const ended = change().then(
        () => "saved",
        () => "refused",
      );
      assert.equal(await Promise.race([ended, turns(60).then(() => "waiting")]), "refused", name);
    }
  });
});

test("a theme revoked between its download and its trial is never tried", async () => {
  await scene(async (page, disk) => {
    const tab = await signedIn(page);
    const studio = await tab.load<Studio>("themeStudio");
    const mods = await tab.load<ThemeMods>("mods/themeMods");
    for (let step = 0; step < STEPS; step += 1) {
      forget(page, tab, disk);
      await studio.loadStudio();
      const stand = mods.trialStand();
      const starting = stand.begin(async () => modOf("theme"));
      await turns(step);
      tab.panels.relayDispatch("MOD_REVOKED", revokedEvent("theme", NEW_SHA));
      const outcome = await starting;
      await settle();
      assert.doesNotMatch(worn(page), /--neuf/, `revoked after ${step} turns, ${outcome}`);
      assert.match(worn(page), /--libre/);
      assert.equal(get(studio.studio).trial, null);
      assert.equal(await stand.begin(async () => modOf("theme")), "revoked", "nor can it be tried again");
      stand.leave();
    }
    assert.equal(get(tab.registry.marketRegistry).blocked["theme:market-trial"], undefined, "a trial leaves no block behind");
  });
});

test("a theme revoked during its trial is taken off, however this page learns it", async () => {
  await scene(async (page, disk) => {
    const tab = await signedIn(page);
    const studio = await tab.load<Studio>("themeStudio");
    const mods = await tab.load<ThemeMods>("mods/themeMods");
    const ways: Record<string, () => void | Promise<void>> = {
      "told live": () => tab.panels.relayDispatch("MOD_REVOKED", revokedEvent("theme", NEW_SHA)),
      "told live while the check cannot load": () => {
        blockModule("marketGuard", true);
        tab.panels.relayDispatch("MOD_REVOKED", revokedEvent("theme", NEW_SHA));
      },
      "learnt by another tab": () => {
        page.local.setItem(REGISTRY, JSON.stringify({ installed: {}, blocked: {}, revokedHashes: ["f".repeat(64), NEW_SHA], cursors: {} }));
        page.window.dispatchEvent(storageEvent(REGISTRY));
      },
      "learnt after a cut": async () => {
        tab.reply = { status: 200, body: { ...EMPTY, revoked: [revokedEvent("theme", NEW_SHA)] } };
        await checked(tab);
        tab.reply = { status: 200, body: EMPTY };
      },
      "told live while the device cannot save": () => {
        disk.refusePut = () => true;
        tab.panels.relayDispatch("MOD_REVOKED", revokedEvent("theme", NEW_SHA));
      },
    };
    for (const [way, learn] of Object.entries(ways)) {
      forget(page, tab, disk);
      await studio.loadStudio();
      assert.equal(await mods.trialStand().begin(async () => modOf("theme")), "worn", way);
      assert.match(worn(page), /--neuf/, way);
      await learn();
      await settle();
      assert.doesNotMatch(worn(page), /--neuf/, way);
      assert.match(worn(page), /--libre[^]*--piege/, `${way}: the installed ones stay`);
      assert.equal(get(studio.studio).trial, null, `${way}: the banner goes with it`);
      blockModule("marketGuard", false);
    }
  });
});

test("a trial is never saved, lasts through a change to another theme and does not survive safe mode", async () => {
  await scene(async (page) => {
    const tab = await signedIn(page);
    const studio = await tab.load<Studio>("themeStudio");
    const mods = await tab.load<ThemeMods>("mods/themeMods");
    const safe = await tab.load<SafeMode>("safeMode");
    const custom = await moduleOf<Custom>("customTheme", tab.id);
    assert.equal(await mods.trialStand().begin(async () => modOf("theme")), "worn");
    await studio.changeThemes((themes) => custom.toggleTheme(themes, "piege", false));
    studio.patchGuided({ density: "compact" });
    assert.match(worn(page), /--libre[^]*--neuf/);
    assert.equal(get(studio.studio).trial?.manifest.name, "Neuf");
    assert.doesNotMatch(page.local.getItem(COMPILED) ?? "", /--neuf/);
    safe.enterSafeMode("button");
    studio.markSafeMode(true);
    assert.deepEqual([worn(page), get(studio.studio).trial], ["", null]);
    assert.equal(studio.startTrial(modOf("theme")), "refused");
    await studio.resumeCustomCss();
    assert.match(worn(page), /--libre/);
    assert.doesNotMatch(worn(page), /--neuf/);
  });
});

test("the plugin of an interrupted installation is quarantined before it ever runs", async () => {
  await scene(async (page, disk) => {
    disk.seed(own("rcord-plugins"), 1, { plugins: { keyPath: "id", rows: [] }, archives: { keyPath: "id", rows: [] } });
    const tab = await signedIn(page);
    const store = await tab.load<PluginStore>("plugins/pluginStore");
    const runtime = await tab.load<typeof import("../src/lib/plugins/runtime.ts")>("plugins/runtime");
    runtime.bootPlugins();
    await until(() => get(store.pluginsState).loaded);
    const saving = store.savePlugin(plugin(CLOCK, PLUGIN_SHA) as never, new Uint8Array(4));
    tab.panels.relayDispatch("MOD_REVOKED", revokedEvent("plugin", PLUGIN_SHA));
    await saving;
    await runtime.syncPlugins(true);
    await settle();
    assert.equal(disk.rows(own("rcord-plugins"), "plugins")[0].status, "quarantined");
    assert.equal(page.document.documentElement.byId("rcord-plugin-hosts")?.children.length ?? 0, 0);
  });
});

test("every switch of the mod pages shows what is stored, so a refused change never looks made", () => {
  const files = [...["mods/", "plugins/"].flatMap((folder) => readdirSync(new URL(folder, COMPONENTS)).map((name) => folder + name)), "settings/CustomCssSettings.svelte"];
  const switches = files.flatMap((file) => readFileSync(new URL(file, COMPONENTS), "utf8").match(/<RcordSwitch\b[^]*?\/>/g) ?? []);
  const own = switches.filter((markup) => !/\bbind:checked=\{\(\) =>/.test(markup)).map((markup) => /\btestid=\{?["`]([\w-]+)/.exec(markup)?.[1] ?? markup);
  assert.equal(switches.length, 7);
  assert.deepEqual(own, PAGE_SWITCHES);
});
