import assert from "node:assert/strict";
import { test } from "node:test";
import { get } from "svelte/store";
import { storageEvent } from "./support/dom.ts";
import { EMPTY, FREE_SHA, PACK_SHA, PLUGIN_SHA, START, THEME_SHA, Tab, fill, pass, plugin, revokedEvent, scene, settle, theme, until, own } from "./support/modTab.ts";
import type { CssBoot, Engine, Packs, PluginStore, Runtime, Studio, Surfaces } from "./support/modTab.ts";
import { blockModule, importsOf } from "./support/modules.ts";
import { PluginPage, onDevice } from "./support/pluginPage.ts";
import type { Device } from "./support/pluginPage.ts";
import { ATTEMPT_LIMIT_MS, GuardLoop, NOTICE_AFTER, RETRY_MS, retryDelay } from "../src/lib/mods/guardLoop.ts";
import type { GuardVerdict, GuardView } from "../src/lib/mods/guardLoop.ts";

const CLOCK = "test.horloge";

async function withoutEngine(device: Device): Promise<PluginPage> {
  const page = new PluginPage(device.newTab(), { navigation: "navigate" });
  page.modules = await new Tab(page.page).open();
  page.modules.listen();
  page.modules.watch.watchMods("settings");
  page.modules.signIn();
  page.modules.panels.relayDispatch("READY", {});
  await settle();
  return page;
}

test("a failed check is tried again at growing intervals, and one success clears the failure count", async () => {
  const verdicts: GuardVerdict[] = [];
  const planned: number[] = [];
  let next: (() => void) | null = null;
  let last: GuardView | null = null;
  const loop = new GuardLoop({
    attempt: async () => verdicts.shift() ?? { kind: "failed", trouble: "network" },
    identity: () => "a",
    now: () => 0,
    later: (run, ms) => {
      if (ms !== ATTEMPT_LIMIT_MS) {
        planned.push(ms);
        next = run;
      }
      return () => undefined;
    },
    publish: (view) => {
      last = view;
    },
  });
  await loop.wake();
  for (let round = 0; round < 8; round += 1) {
    next!();
    await settle();
  }
  assert.deepEqual(planned, [...RETRY_MS, RETRY_MS.at(-1), RETRY_MS.at(-1), RETRY_MS.at(-1)]);
  assert.deepEqual(last, { phase: "failed", verified: false, trouble: "network", failures: 9, nextAt: 300_000 });
  assert.equal(loop.verified(), false);
  verdicts.push({ kind: "done" });
  next!();
  await settle();
  assert.deepEqual(last, { phase: "checked", verified: true, trouble: null, failures: 0, nextAt: null });
  assert.equal(loop.verified(), true);
  assert.equal(retryDelay(0), RETRY_MS[0]);
});

test("a verdict earned by one account never counts for the next one, and a silent attempt ends as a failure", async () => {
  let who: string | null = "a";
  let answer: ((verdict: GuardVerdict) => void) | null = null;
  const limits: (() => void)[] = [];
  const views: GuardView[] = [];
  const loop = new GuardLoop({
    attempt: () =>
      new Promise((resolve) => {
        answer = resolve;
      }),
    identity: () => who,
    now: () => 0,
    later: (run, ms) => {
      if (ms === ATTEMPT_LIMIT_MS) {
        limits.push(run);
      }
      return () => undefined;
    },
    publish: (view) => void views.push(view),
  });
  void loop.wake();
  const first = answer!;
  who = "b";
  void loop.wake();
  first({ kind: "done" });
  await settle();
  assert.equal(views.some((view) => view.verified), false, "the first account's answer is dropped");
  assert.equal(limits.length, 2, "the second account gets its own attempt");
  limits[1]();
  await settle();
  assert.deepEqual([views.at(-1)?.phase, views.at(-1)?.trouble], ["failed", "network"]);
  who = null;
  assert.equal(loop.verified(), false);
});

test("a device checked for one account is not checked for the next one, even before its own check starts", async () => {
  let who: string | null = "a";
  const loop = new GuardLoop({
    attempt: async () => ({ kind: "done" }),
    identity: () => who,
    now: () => 0,
    later: () => () => undefined,
    publish: () => undefined,
  });
  await loop.wake();
  assert.equal(loop.verified(), true);
  for (const next of [null, "b"]) {
    who = next;
    assert.equal(loop.verified(), false, String(next));
  }
  await loop.wake();
  assert.equal(loop.verified(), true, "its own check counts");
});

test("when the check cannot be loaded the user is told, plugins wait, themes stay, and the retry repairs everything alone", async () => {
  await scene(async (page) => {
    blockModule("marketGuard", true);
    const tab = await new Tab(page).open();
    tab.listen();
    const studio = await tab.load<Studio>("themeStudio");
    await studio.loadStudio();
    const runtime = await tab.load<Runtime>("plugins/runtime");
    const surfaces = await tab.load<Surfaces>("plugins/surfaces");
    runtime.bootPlugins();
    tab.signIn();
    tab.panels.relayDispatch("READY", {});
    await settle();
    assert.equal(tab.view().failures, 1);
    assert.equal(tab.notice(), null, "one short failure stays silent");
    assert.equal(get(surfaces.pluginHealth)["test.horloge"]?.watch, "unchecked", "a plugin does not start unchecked");
    assert.match(page.local.getItem(own("rcord.customCss.compiled")) ?? "", /--piege/, "a theme nobody revoked stays applied");
    await pass(RETRY_MS[0]);
    assert.equal(tab.view().failures, NOTICE_AFTER);
    assert.equal(tab.notice("mod-guard-title")?.textContent, "Contrôle des mods impossible");
    const text = tab.notice("mod-guard-text")?.textContent ?? "";
    assert.match(text, /rcord n'a pas pu charger le contrôle qui coupe les mods révoqués/);
    assert.match(text, /Les plugins JavaScript qui ne tournent pas encore attendent ce contrôle pour démarrer\./);
    assert.match(text, /Vos thèmes et packs de sons restent actifs, sauf ceux déjà connus comme révoqués\./);
    assert.match(tab.notice("mod-guard-next")?.textContent ?? "", /^Prochain essai automatique à \d{2}:\d{2}:\d{2}\.$/);
    assert.equal(tab.notice("mod-guard-retry")?.textContent, "Réessayer");
    assert.deepEqual(tab.syncs(), []);
    blockModule("marketGuard", false);
    await pass(RETRY_MS[1]);
    assert.equal(tab.syncs().length, 1, "the retry reaches the server once the module loads");
    assert.equal(tab.view().phase, "checked");
    assert.notEqual(get(surfaces.pluginHealth)["test.horloge"]?.watch, "unchecked", "the plugin is let go");
    assert.match(tab.notice("mod-guard-text")?.textContent ?? "", /^Contrôle des mods fait/);
    await pass(6_000);
    assert.equal(tab.notice(), null, "the confirmation leaves by itself");
  });
});

test("a lasting failure is retried less and less often, and the button, the network and the closed notice all behave", async () => {
  await scene(async (page) => {
    const tab = await new Tab(page).open();
    tab.listen();
    tab.reply = "unreachable";
    tab.signIn();
    tab.watch.watchMods("theme");
    await settle();
    await pass(20 * 60_000);
    const gaps = tab.syncs().slice(1).map((at, index) => at - tab.syncs()[index]);
    assert.deepEqual(gaps.slice(0, 7).map((gap) => Math.round(gap / 1_000)), [3, 10, 30, 60, 120, 300, 300]);
    assert.equal(tab.view().trouble, "network");
    assert.match(tab.notice("mod-guard-text")?.textContent ?? "", /^Le serveur ne répond pas/);
    const before = tab.syncs().length;
    tab.notice("mod-guard-retry")?.click();
    await settle();
    assert.equal(tab.syncs().length, before + 1, "the button tries at once");
    tab.watch.holdNotice(true);
    assert.equal(tab.notice(), null, "the settings page that repeats the warning takes its place");
    tab.watch.holdNotice(false);
    assert.notEqual(tab.notice(), null);
    tab.notice("mod-guard-close")?.click();
    assert.equal(tab.notice(), null);
    await pass(RETRY_MS.at(-1)!);
    assert.equal(tab.notice(), null, "a closed notice stays closed while the same failure lasts");
    assert.equal(tab.view().phase, "failed", "the settings still know");
    tab.reply = { status: 200, body: EMPTY };
    page.window.dispatchEvent(new Event("online"));
    await settle();
    assert.equal(tab.view().verified, true, "the return of the network triggers the check without waiting");
    const settled = tab.syncs().length;
    page.window.dispatchEvent(new Event("online"));
    await pass(5 * 60_000);
    assert.equal(tab.syncs().length, settled, "a successful check does not poll");
  });
});

test("a page older than the deployed interface asks for a reload instead of promising a retry that cannot work", async () => {
  await scene(async (page) => {
    blockModule("marketGuard", true);
    const tab = await new Tab(page).open();
    tab.listen();
    tab.served = "/assets/index-B.js";
    Object.assign(page.document, { querySelector: () => ({ src: "https://rcord.test/assets/index-A.js" }) });
    tab.signIn();
    tab.watch.watchMods("plugin");
    await settle();
    await pass(RETRY_MS[0]);
    assert.equal(tab.view().trouble, "version");
    assert.match(tab.notice("mod-guard-text")?.textContent ?? "", /a été mis à jour sur le serveur/);
    assert.equal(tab.notice("mod-guard-retry")?.textContent, "Recharger la page");
    tab.notice("mod-guard-retry")?.click();
    assert.equal(page.window.reloads, 1);
  });
});

test("server refusals are told apart: an error is retried, a rate limit is waited out, a server without Marketplace is fine", async () => {
  await scene(async (page) => {
    const tab = await new Tab(page).open();
    tab.listen();
    tab.reply = { status: 500, body: { code: 50000, message: "boom" } };
    tab.signIn();
    tab.watch.watchMods("soundpack");
    await settle();
    await pass(RETRY_MS[0]);
    assert.deepEqual([tab.view().trouble, tab.syncs().length], ["server", 2]);
    tab.reply = { status: 429, body: { code: 40029, message: "slow", retry_after: 300 } };
    await pass(RETRY_MS[1]);
    assert.deepEqual([tab.view().trouble, tab.syncs().length], ["busy", 3]);
    tab.notice("mod-guard-retry")?.click();
    await pass(60_000);
    assert.equal(tab.syncs().length, 3, "neither the button nor the timer goes past the server's delay");
    tab.reply = { status: 404, body: { code: 40400, message: "nothing here" } };
    await pass(240_000);
    assert.deepEqual([tab.view().verified, tab.syncs().length], [true, 4]);
  });
});

test("reloading the page trusts a check made moments ago, never an old one, and still checks again", async () => {
  await scene(async (page) => {
    const first = await new Tab(page).open();
    first.listen();
    first.signIn();
    first.watch.watchMods("theme");
    await settle();
    assert.equal(first.syncs().length, 1);
    await pass(5_000);
    const second = await new Tab(page).open();
    second.listen();
    second.signIn();
    second.watch.watchMods("plugin");
    await settle();
    assert.deepEqual([second.view().verified, second.syncs().length], [true, 0], "a reload within the spacing needs no request to start plugins");
    await pass(20_000);
    assert.equal(second.syncs().length, 1, "the real check follows");
    page.session.setItem("rcord.market.lastSync", String(Date.now()));
    page.local.setItem("rcord.market.checks", JSON.stringify({ "https://rcord.test|7": Date.now() - 200_000 }));
    const third = await new Tab(page).open();
    third.listen();
    third.reply = "unreachable";
    third.signIn();
    third.watch.watchMods("plugin");
    await settle();
    assert.equal(third.view().verified, false, "an old check is worth nothing");
    page.local.setItem("rcord.market.checks", JSON.stringify({ "https://rcord.test|7": Date.now() }));
    third.signIn("8");
    await pass(5_000);
    assert.equal(third.view().verified, false, "nor is the check of another account");
  });
});

test("a server that asks to slow down never holds back the plugins of a device checked moments ago, only those of an older check", async () => {
  await scene(async (page) => {
    const first = await new Tab(page).open();
    first.listen();
    first.signIn();
    first.watch.watchMods("plugin");
    await settle();
    assert.deepEqual([first.view().verified, first.syncs().length], [true, 1]);
    await pass(30_000);
    const second = await new Tab(page).open();
    second.listen();
    second.reply = { status: 429, body: { code: 40029, message: "slow", retry_after: 1 } };
    second.signIn();
    second.watch.watchMods("plugin");
    await settle();
    assert.deepEqual([second.view().verified, second.view().phase, second.syncs().length], [true, "checked", 1], "the check made 30 seconds ago still counts");
    await pass(119_000);
    assert.equal(second.syncs().length, 1, "the server is left alone for the whole pause");
    await pass(60_000);
    assert.deepEqual([second.syncs().length, second.view().verified], [2, true], "the check is tried again after the pause, less than three minutes after the last good one");
    await pass(180_000);
    assert.deepEqual([second.view().verified, second.view().trouble], [false, "busy"], "a refusal that lasts ends as a failure");
    page.session.removeItem("rcord.market.lastSync");
    const third = await new Tab(page).open();
    third.listen();
    third.reply = { status: 429, body: { code: 40029, message: "slow", retry_after: 1 } };
    third.signIn();
    third.watch.watchMods("plugin");
    await settle();
    assert.deepEqual([third.view().verified, third.view().trouble], [false, "busy"], "an old check is worth nothing");
  });
});

test("a revocation received while the check cannot load is applied from what the device already knows", async () => {
  await scene(async (page, stored) => {
    const tab = await new Tab(page).open();
    tab.listen();
    const studio = await tab.load<Studio>("themeStudio");
    await studio.loadStudio();
    tab.signIn();
    tab.panels.relayDispatch("READY", {});
    await settle();
    assert.equal(tab.view().verified, true);
    await (await tab.load<Packs>("mods/soundPacks")).refreshPackOverrides();
    assert.equal((await tab.load<Engine>("audio/soundEngine")).soundSource("chat.message"), "pack");
    const other = await new Tab(page).open();
    other.listen();
    other.reply = "unreachable";
    blockModule("marketGuard", true);
    other.signIn();
    other.watch.watchMods("theme");
    await settle();
    other.panels.relayDispatch("MOD_REVOKED", revokedEvent("theme", THEME_SHA));
    other.panels.relayDispatch("MOD_REVOKED", revokedEvent("plugin", PLUGIN_SHA));
    other.panels.relayDispatch("MOD_REVOKED", revokedEvent("soundpack", PACK_SHA));
    other.panels.relayDispatch("MOD_REVOKED", { id: 3, class: "theme", sha256: "x" });
    await settle();
    assert.equal(other.view().phase, "failed");
    assert.notEqual(other.notice(), null, "a revocation that cannot be enforced now is told at once");
    assert.equal(page.local.getItem(own("rcord.customCss.version")), null, "the compiled themes are no longer trusted at the next start");

    const next = await new Tab(page).open();
    next.listen();
    next.reply = "unreachable";
    const boot = await next.load<CssBoot>("cssBoot");
    page.local.setItem(own("rcord.plugins.on"), "1");
    await boot.bootCustomCss();
    await settle();
    const compiled = page.local.getItem(own("rcord.customCss.compiled")) ?? "";
    assert.match(compiled, /--libre/);
    assert.doesNotMatch(compiled, /--piege/, "the revoked theme is left out without the check module");
    const packs = await next.load<Packs>("mods/soundPacks");
    const engine = await next.load<Engine>("audio/soundEngine");
    await packs.refreshPackOverrides();
    assert.equal(engine.soundSource("chat.message"), "native", "the revoked pack plays nothing");
    next.signIn();
    await settle();
    const saved = stored.rows(own("rcord-plugins"), "plugins")[0];
    assert.deepEqual([saved.status, saved.reason], ["quarantined", "Révoqué par l'administration de l'instance : motif non conservé sur cet appareil"]);
    assert.equal(next.registry.blockedFor(next.registry.currentRegistry(), "theme", "piege")?.name, "Piège");
  });
});

test("a revoked plugin is put in quarantine even when the plugin engine cannot be loaded, and only the others start once it is back", async () => {
  await scene(async (page, stored) => {
    stored.seed(own("rcord-plugins"), 1, {
      plugins: { keyPath: "id", rows: [plugin("test.horloge", PLUGIN_SHA), plugin("test.libre", FREE_SHA)] },
      archives: { keyPath: "id", rows: [] },
    });
    const state = (): unknown[] => stored.rows(own("rcord-plugins"), "plugins").map((row) => [row.id, row.status]);
    page.local.setItem(own("rcord.plugins.on"), "1");
    blockModule("runtime", true);
    const tab = await new Tab(page).open();
    tab.listen();
    tab.reply = { status: 200, body: { ...EMPTY, revoked: [revokedEvent("plugin", PLUGIN_SHA), revokedEvent("theme", THEME_SHA)] } };
    await (await tab.load<CssBoot>("cssBoot")).bootCustomCss();
    await (await tab.load<Studio>("themeStudio")).loadStudio();
    tab.signIn();
    tab.panels.relayDispatch("READY", {});
    await settle();
    await until(() => tab.view().phase === "failed");
    assert.deepEqual([tab.view().phase, tab.view().trouble, tab.view().verified], ["failed", "module", false], "the engine that is missing is told");
    assert.deepEqual(state(), [["test.horloge", "quarantined"], ["test.libre", "active"]], "the quarantine does not wait for the engine");
    assert.notEqual(tab.registry.blockedFor(tab.registry.currentRegistry(), "plugin", "test.horloge"), null);
    assert.equal(page.document.documentElement.byId("rcord-plugin-hosts"), null, "no plugin runs without the engine");
    assert.doesNotMatch(page.local.getItem(own("rcord.customCss.compiled")) ?? "", /--piege/, "the revoked theme leaves all the same");

    blockModule("runtime", false);
    const next = await new Tab(page).open();
    next.listen();
    const runtime = await next.load<Runtime>("plugins/runtime");
    const surfaces = await next.load<Surfaces>("plugins/surfaces");
    runtime.bootPlugins();
    next.signIn();
    next.panels.relayDispatch("READY", {});
    await until(() => next.view().verified && get(surfaces.pluginHealth)["test.libre"] !== undefined);
    await settle();
    assert.equal(get(surfaces.pluginHealth)["test.horloge"]?.watch, "stopped");
    assert.deepEqual(state()[0], ["test.horloge", "quarantined"]);
  });
});

test("a plugin that runs in one tab stops when another tab, where the plugin engine cannot be loaded, learns that it is revoked", async () => {
  for (const heard of ["rcord.market.v1", own("rcord.plugins.revision")]) {
    await onDevice([CLOCK], async (device) => {
      const running = await device.newTab().visit({ navigation: "navigate" });
      const other = await withoutEngine(device);
      blockModule("runtime", true);
      try {
        other.modules.panels.relayDispatch("MOD_REVOKED", revokedEvent("plugin", device.disk.rows(own("rcord-plugins"), "plugins")[0].sha256 as string));
        await settle();
        assert.equal(other.modules.view().trouble, "module");
        assert.deepEqual([running.frames(), device.status()[CLOCK][0]], [[CLOCK], "quarantined"]);
        running.front();
        running.page.window.dispatchEvent(storageEvent(heard));
        await settle();
        assert.deepEqual(running.frames(), [], heard);
      } finally {
        blockModule("runtime", false);
      }
    });
  }
});

test("a plugin engine that fails and then loads in the same tab never starts a revoked plugin, whether its quarantine could be saved or not", async () => {
  for (const full of [false, true]) {
    await onDevice([CLOCK], async (device) => {
      const page = await withoutEngine(device);
      const revoked = revokedEvent("plugin", device.disk.rows(own("rcord-plugins"), "plugins")[0].sha256 as string);
      blockModule("runtime", true);
      try {
        device.disk.refusePut = () => full;
        page.modules.reply = { status: 200, body: { ...EMPTY, revoked: [revoked] } };
        page.modules.panels.relayDispatch("MOD_REVOKED", revoked);
        await settle();
        await pass(30_000);
        assert.deepEqual([page.modules.view().verified, device.status()[CLOCK][0]], full ? [false, "active"] : [true, "quarantined"], "the check is not passed as long as the quarantine is not saved");
      } finally {
        blockModule("runtime", false);
      }
      const runtime = await page.modules.load<Runtime>("plugins/runtime");
      const surfaces = await page.modules.load<Surfaces>("plugins/surfaces");
      runtime.bootPlugins();
      await runtime.syncPlugins(true);
      await settle();
      assert.deepEqual([page.frames(), get(surfaces.pluginHealth)[CLOCK]?.watch], [[], "stopped"]);
      device.disk.refusePut = null;
      await pass(120_000);
      assert.deepEqual([page.frames(), page.modules.view().verified, device.status()[CLOCK][0]], [[], true, "quarantined"], "the quarantine is saved as soon as it can be");
    });
  }
});

test("the check itself disables what the server lists and says it once, even when the copy was already held back", async () => {
  await scene(async (page, stored) => {
    const tab = await new Tab(page).open();
    tab.listen();
    tab.registry.rememberRevoked([THEME_SHA]);
    const studio = await tab.load<Studio>("themeStudio");
    await studio.loadStudio();
    assert.doesNotMatch(page.local.getItem(own("rcord.customCss.compiled")) ?? "", /--piege/);
    tab.reply = { status: 200, body: { ...EMPTY, revoked: [revokedEvent("theme", THEME_SHA), revokedEvent("soundpack", PACK_SHA), revokedEvent("plugin", PLUGIN_SHA)] } };
    const announced = new Set<number>();
    tab.panels.toasts.subscribe((list) => {
      for (const toast of list.filter((entry) => entry.title === "Mod révoqué par l'administration")) {
        announced.add(toast.id);
      }
    });
    tab.signIn();
    tab.panels.relayDispatch("READY", {});
    await until(() => tab.view().verified);
    assert.equal(tab.view().verified, true);
    const themes = stored.rows(own("rcord-studio"), "items")[0].themes as { id: string; enabled: boolean }[];
    assert.deepEqual(themes.map((entry) => [entry.id, entry.enabled]), [["libre", true], ["piege", false]]);
    assert.deepEqual((stored.rows(own("rcord-mods"), "state")[0].entries as { enabled: boolean }[]).map((entry) => entry.enabled), [false]);
    assert.equal(stored.rows(own("rcord-plugins"), "plugins")[0].reason, "Révoqué par l'administration de l'instance : Vole les jetons");
    assert.equal(tab.registry.blockedFor(tab.registry.currentRegistry(), "theme", "piege")?.reason, "Vole les jetons");
    assert.equal(announced.size, 3);
    await tab.watch.checkMods();
    await pass(30_000);
    assert.equal(tab.syncs().length, 2);
    assert.equal(announced.size, 3, "the same revocation is not announced twice");
  });
});

test("a local base that cannot be read is a failed check, not a clean one, and no theme is lost", async () => {
  await scene(async (page, stored) => {
    const tab = await new Tab(page).open();
    tab.listen();
    tab.reply = { status: 200, body: { ...EMPTY, revoked: [revokedEvent("theme", THEME_SHA), revokedEvent("soundpack", PACK_SHA), revokedEvent("plugin", PLUGIN_SHA)] } };
    for (const [index, name] of ["rcord-studio", "rcord-mods", "rcord-plugins"].entries()) {
      const id = String(index + 1);
      fill(stored, (base) => own(base, id));
      stored.refuseOpen = (database) => database === own(name, id);
      tab.signIn(id);
      tab.watch.watchMods("theme");
      await tab.watch.checkMods();
      await settle();
      assert.deepEqual([tab.view().verified, tab.view().trouble], [false, "server"], name);
      if (name === "rcord-studio") {
        assert.equal(stored.rows(own("rcord-plugins", id), "plugins")[0].status, "quarantined", "a broken theme base never shields a revoked plugin");
      }
    }
    assert.equal((stored.rows(own("rcord-studio", "1"), "items")[0].themes as unknown[]).length, 2);
    stored.refuseOpen = null;
    await tab.watch.checkMods();
    assert.equal(tab.view().verified, true);
  });
});

test("signing in with another account checks again at once instead of waiting for the spacing of the first", async () => {
  await scene(async (page) => {
    const tab = await new Tab(page).open();
    tab.listen();
    tab.signIn();
    tab.watch.watchMods("plugin");
    await settle();
    assert.equal(tab.syncs().length, 1);
    tab.signOut();
    await settle();
    assert.equal(tab.view().phase, "idle");
    tab.signIn("8");
    tab.panels.relayDispatch("READY", {});
    await settle();
    assert.deepEqual([tab.syncs().length, tab.view().verified], [2, true]);
    tab.panels.relayDispatch("READY", {});
    await settle();
    assert.equal(tab.syncs().length, 2, "a reconnection of the same account keeps the spacing");
    await pass(60_000);
    assert.equal(tab.syncs().length, 3);
  });
});

test("two tabs share what they learn: neither erases a block or a revoked digest written by the other", async () => {
  await scene(async (page) => {
    const left = await new Tab(page).open();
    const right = await new Tab(page).open();
    left.registry.rememberRevoked([THEME_SHA]);
    left.registry.block("theme", "piege", { modId: "42", name: "Piège", reason: "Vole les jetons", revokedAt: 5 });
    right.registry.rememberRevoked([PACK_SHA]);
    const kept = left.registry.parseStored(page.local.getItem(left.registry.MARKET_REGISTRY_KEY));
    assert.deepEqual(kept.revokedHashes, [THEME_SHA, PACK_SHA]);
    assert.equal(kept.blocked["theme:piege"]?.reason, "Vole les jetons");
    assert.equal(left.registry.revokedHash(PACK_SHA), false);
    page.window.dispatchEvent(storageEvent(left.registry.MARKET_REGISTRY_KEY));
    assert.equal(left.registry.revokedHash(PACK_SHA), true, "the other tab hears about it without a reload");
    page.local.refuse = true;
    right.registry.rememberRevoked([PLUGIN_SHA]);
    right.registry.rememberRevoked([FREE_SHA]);
    assert.deepEqual([right.registry.revokedHash(PLUGIN_SHA), right.registry.revokedHash(FREE_SHA)], [true, true], "a full storage keeps the memory of the page");
  });
});

test("a device that comes from the previous release keeps its themes and its known revocations", async () => {
  await scene(async (page, stored) => {
    page.local.setItem(own("rcord.customCss.compiled"), ":root{--libre:1}\n:root{--piege:1}");
    page.local.setItem(own("rcord.customCss.version"), "2");
    page.local.setItem("rcord.market.v1", JSON.stringify({ installed: {}, blocked: {}, revokedHashes: [THEME_SHA] }));
    const tab = await new Tab(page).open();
    tab.listen();
    const boot = await tab.load<CssBoot>("cssBoot");
    await boot.bootCustomCss();
    await settle();
    const compiled = page.local.getItem(own("rcord.customCss.compiled")) ?? "";
    assert.match(compiled, /--libre/);
    assert.doesNotMatch(compiled, /--piege/);
    assert.equal(page.local.getItem(own("rcord.customCss.version")), boot.COMPILED_VERSION);
    assert.equal((stored.rows(own("rcord-studio"), "items")[0].themes as unknown[]).length, 2, "the theme itself is kept on the device");
    tab.signIn();
    await pass(5_000);
    assert.equal(tab.syncs().length, 1, "an old device with an imported theme is checked");
  });
});

test("guided colours alone never wake the check, and an unknown state always does", async () => {
  await scene(async (page, stored) => {
    stored.seed(own("rcord-studio"), 1, { items: { keyPath: "id", rows: [{ id: "themes", themes: [theme("main", "Fait main", null)] }] } });
    const tab = await new Tab(page).open();
    tab.listen();
    tab.signIn();
    await (await tab.load<Studio>("themeStudio")).loadStudio();
    await pass(10_000);
    assert.equal(page.local.getItem(own("rcord.customCss.mods")), "0");
    assert.equal(tab.syncs().length, 0);
    page.local.removeItem(own("rcord.customCss.mods"));
    const safe = await tab.load<typeof import("../src/lib/safeMode.ts")>("safeMode");
    safe.applyCompiledCss(":root{--main:1}");
    await settle();
    assert.equal(tab.syncs().length, 1);
    assert.ok(importsOf("marketGuard") > 0);
  });
});
