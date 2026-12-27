import assert from "node:assert/strict";
import { test } from "node:test";
import { get } from "svelte/store";
import { storageEvent } from "./support/dom.ts";
import type { FakePage } from "./support/dom.ts";
import { EMPTY, FREE_SHA, PACK_SHA, PLUGIN_SHA, THEME_SHA, Tab, pass, revokedEvent, scene, settle, until } from "./support/modTab.ts";
import type { Engine, Packs, Reply, Studio } from "./support/modTab.ts";
import { onDevice } from "./support/pluginPage.ts";

const REGISTRY = "rcord.market.v1";
const CLOCK = "test.horloge";

const worn = (page: FakePage): string => page.document.adoptedStyleSheets.map((sheet) => sheet.css).join("\n");

const entry = (modId: string, localId: string, sha256: string) => ({
  modId,
  manifestId: `test.${localId}`,
  kind: "theme" as const,
  localId,
  versionId: "1",
  version: "1.0.0",
  sha256,
  name: localId,
  installedAt: 1,
});

for (const refusesDatabase of [true, false]) {
  test(`une révocation que l'appareil n'a pas pu écrire survit à l'écriture d'un autre onglet, base ${refusesDatabase ? "refusée" : "ouverte"}`, async () => {
    await scene(async (page, disk) => {
      const tab = await new Tab(page).open();
      tab.listen();
      tab.watch.watchMods("settings");
      tab.signIn();
      tab.panels.relayDispatch("READY", {});
      await settle();
      const studio = await tab.load<Studio>("themeStudio");
      const packs = await tab.load<Packs>("mods/soundPacks");
      const engine = await tab.load<Engine>("audio/soundEngine");
      await studio.loadStudio();
      await packs.refreshPackOverrides();
      assert.match(worn(page), /--piege/);
      tab.registry.recordInstalled(entry("50", "libre", FREE_SHA));
      const other = await new Tab(page).open();
      disk.refusePut = refusesDatabase ? () => true : null;
      page.local.refuse = true;
      tab.panels.relayDispatch("MOD_REVOKED", revokedEvent("theme", THEME_SHA));
      tab.panels.relayDispatch("MOD_REVOKED", revokedEvent("soundpack", PACK_SHA));
      await settle();
      const look = () => ({
        hashes: get(tab.registry.marketRegistry).revokedHashes.length,
        theme: /--piege/.test(worn(page)),
        pack: engine.soundSource("chat.message"),
      });
      const cut = { hashes: 2, theme: false, pack: "native" };
      assert.deepEqual(look(), cut);
      page.local.refuse = (key) => key !== REGISTRY;
      other.registry.forgetLocal("theme", "libre");
      page.window.dispatchEvent(storageEvent(REGISTRY));
      await settle();
      studio.patchGuided({ radius: 2 });
      await packs.refreshPackOverrides();
      await settle();
      assert.deepEqual(look(), cut);
      assert.equal(tab.registry.installedFor(get(tab.registry.marketRegistry), "50"), null);
      const stored = tab.registry.parseStored(page.local.getItem(REGISTRY));
      assert.deepEqual([...stored.revokedHashes].sort(), [PACK_SHA, THEME_SHA].sort());
      assert.deepEqual(stored.installed, {});
    });
  });
}

test("un mod supprimé dans un autre onglet n'y revient pas, et sa révocation reste connue", async () => {
  await scene(async (page) => {
    const tab = await new Tab(page).open();
    tab.registry.recordInstalled(entry("50", "libre", FREE_SHA));
    tab.registry.block("theme", "libre", { modId: "50", name: "libre", reason: "essai", revokedAt: 1 });
    tab.registry.rememberRevoked([FREE_SHA]);
    const other = await new Tab(page).open();
    other.registry.forgetLocal("theme", "libre");
    page.window.dispatchEvent(storageEvent(REGISTRY));
    await settle();
    const known = get(tab.registry.marketRegistry);
    assert.deepEqual([known.installed, known.blocked, known.revokedHashes], [{}, {}, [FREE_SHA]]);
    page.local.removeItem(REGISTRY);
    page.window.dispatchEvent(storageEvent(REGISTRY));
    await settle();
    assert.equal(tab.registry.revokedHash(FREE_SHA), true);
  });
});

for (const early of [true, false]) {
  test(`deux onglets qui se reconnectent ensemble gardent la liste, événement ${early ? "traité avant" : "encore en attente"}`, async () => {
    await scene(async (page) => {
      const pages: Reply = {
        status: 200,
        body: { revoked: [revokedEvent("theme", THEME_SHA), revokedEvent("plugin", PLUGIN_SHA)], cursor: "c9", more: false },
      };
      const serve = (path: string): Reply | null => {
        if (path.startsWith("/marketplace/sync")) {
          return { status: 200, body: { ...EMPTY, revocations_head: "c9" } };
        }
        return path.startsWith("/marketplace/revocations") ? pages : null;
      };
      const left = await new Tab(page).open();
      const right = await new Tab(page).open();
      const studio = await right.load<Studio>("themeStudio");
      await studio.loadStudio();
      const connects = async (tab: Tab): Promise<void> => {
        tab.listen();
        tab.serve = serve;
        tab.watch.watchMods("settings");
        tab.signIn();
        tab.panels.relayDispatch("READY", {});
        await until(() => tab.view().verified);
        await settle();
      };
      const stored = () => {
        const kept = left.registry.parseStored(page.local.getItem(REGISTRY));
        return [[...kept.revokedHashes].sort(), Object.keys(kept.blocked).length, Object.values(kept.cursors)];
      };
      const whole = [[PLUGIN_SHA, THEME_SHA].sort(), 2, ["c9"]];
      await connects(left);
      assert.deepEqual(stored(), whole);
      if (early) {
        page.window.dispatchEvent(storageEvent(REGISTRY));
      }
      await connects(right);
      page.window.dispatchEvent(storageEvent(REGISTRY));
      await settle();
      assert.deepEqual(stored(), whole);
      for (const tab of [left, right]) {
        assert.equal(tab.registry.revokedHash(THEME_SHA), true);
        assert.notEqual(tab.registry.heldRevoked("theme", "piege", "Piège", THEME_SHA), null);
      }
    });
  });
}

for (const base of ["lisible", "refusée", "muette"] as const) {
  test(`un plugin du Marketplace remplacé depuis un fichier s'arrête à sa révocation, base ${base}`, async () => {
    const other = "test.minuteur";
    await onDevice([CLOCK, other], async (device) => {
      const page = await device.newTab().visit({ navigation: "navigate" });
      const published = "a".repeat(64);
      const running = page.frames();
      page.modules.registry.recordInstalled({ ...entry("42", CLOCK, published), kind: "plugin", manifestId: CLOCK, name: "Horloge" });
      page.modules.registry.recordInstalled({ ...entry("43", other, "b".repeat(64)), kind: "plugin", manifestId: other, name: "Horloge" });
      if (base === "refusée") {
        device.disk.refuseOpen = () => true;
      } else if (base === "muette") {
        page.life.closed = true;
      }
      page.modules.panels.relayDispatch("MOD_REVOKED", { ...revokedEvent("plugin", published), id: "42", name: "Horloge" });
      await settle();
      assert.deepEqual([...running].sort(), [CLOCK, other]);
      assert.deepEqual(page.frames(), [other], "l'autre porte le même nom et n'est pas révoqué");
      const registry = get(page.modules.registry.marketRegistry);
      assert.notEqual(page.modules.registry.blockedFor(registry, "plugin", CLOCK), null);
      assert.equal(page.modules.registry.blockedFor(registry, "plugin", other), null);
      device.disk.refuseOpen = null;
      if (base !== "muette") {
        page.modules.panels.relayDispatch("READY", {});
        await pass(1000);
        await settle();
        assert.deepEqual(page.frames(), [other]);
        assert.equal(device.status()[CLOCK]?.[0], "quarantined");
        assert.equal(device.status()[other]?.[0], "active");
      }
    });
  });
}
