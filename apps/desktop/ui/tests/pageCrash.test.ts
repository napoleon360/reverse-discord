import assert from "node:assert/strict";
import { mock, test } from "node:test";
import { get } from "svelte/store";
import type { Ending } from "../src/lib/plugins/pageCrash.ts";
import { storageEvent } from "./support/dom.ts";
import type { FakeElement } from "./support/dom.ts";
import { settle, until, own } from "./support/modTab.ts";
import { moduleOf } from "./support/modules.ts";
import { HOSTS_ID, RUN_KEY, archiveOf, onDevice } from "./support/pluginPage.ts";
import type { Browser, BrowserTab, PluginPage } from "./support/pluginPage.ts";

type PageCrash = typeof import("../src/lib/plugins/pageCrash.ts");
type Intent = typeof import("../src/lib/contextMenu.ts");
type ModsTab = typeof import("../src/lib/mods/modsTab.ts");
type SafeMode = typeof import("../src/lib/safeMode.ts");

const CLOCK = "test.horloge";
const COUNTER = "test.compteur";
const TIMER = "test.minuteur";
const ONE = "rcord l'a arrêté : la page a planté pendant qu'il tournait.";
const TWO = "rcord l'a arrêté : la page a planté pendant que 2 plugins tournaient, et rien ne dit lequel est en cause.";

async function relaunch(page: PluginPage, id: string): Promise<void> {
  page.runtime.forgetCrashes(id);
  await page.store.setStatus(id, "active", null);
  await page.steady();
}

function untouched(page: PluginPage, label: string): void {
  assert.deepEqual(page.frames(), [CLOCK], `${label}: the plugin runs`);
  assert.deepEqual(page.device.status()[CLOCK], ["active", null], `${label}: nothing is quarantined`);
  assert.deepEqual(page.shown, [], `${label}: no alert`);
}

test("a page counts as crashed only when the same window comes back by a reload or an address, with its old page dead and no other explanation", async () => {
  const { pageCrashed } = await moduleOf<PageCrash>("plugins/pageCrash", "pure");
  const crash: Ending = { sameWindow: true, alive: false, navigation: "reload", discarded: false, seen: true, reportsDiscards: true };
  const verdicts: [string, Partial<Ending>, boolean][] = [
    ["reload after a crash", {}, true],
    ["address typed after a crash", { navigation: "navigate" }, true],
    ["hidden page of a browser that reports the pages it puts to sleep", { seen: false }, true],
    ["visible page of any other browser", { reportsDiscards: false }, true],
    ["hidden page of any other browser", { seen: false, reportsDiscards: false }, false],
    ["another window", { sameWindow: false }, false],
    ["old page still alive", { alive: true }, false],
    ["restored session", { navigation: "back_forward" }, false],
    ["unknown navigation", { navigation: "" }, false],
    ["page put to sleep", { discarded: true }, false],
  ];
  for (const [label, change, expected] of verdicts) {
    assert.equal(pageCrashed({ ...crash, ...change }), expected, label);
  }
});

test("a plugin that ran when its page crashed stays off after the reload, says why, and only you can start it again", async () => {
  await onDevice([CLOCK], async (device) => {
    const tab = device.newTab();
    const first = await tab.visit({ navigation: "navigate" });
    untouched(first, "first visit");
    first.crash();

    const second = await tab.visit({ navigation: "reload" });
    assert.deepEqual(second.frames(), []);
    assert.deepEqual(device.status()[CLOCK], ["quarantined", ONE]);
    assert.equal(second.shown.length, 1);
    const [alert] = second.shown;
    assert.deepEqual([alert.title, alert.plugin, alert.action?.label], ["Plugin mis en quarantaine", { name: "Horloge", id: CLOCK }, "Gérer les plugins"]);
    assert.equal(alert.body, `${ONE} Il reste désactivé, même après un redémarrage, jusqu'à ce que vous le relanciez.`);
    alert.action?.run();
    assert.equal(get((await second.modules.load<ModsTab>("mods/modsTab")).modsTab), "plugins");
    assert.deepEqual(get((await second.modules.load<Intent>("contextMenu")).uiIntent), { kind: "account", section: "custom-css" });
    assert.equal(second.mark(), null);
    second.leave();
    assert.equal(tab.name, "", "the name that outlived the crash is not left to the next site of this tab");

    const third = await tab.visit({ navigation: "reload" });
    assert.deepEqual([third.frames(), third.shown], [[], []], "the alert is given once, the plugin stays off");
    await relaunch(third, CLOCK);
    assert.deepEqual(third.frames(), [CLOCK]);
    third.leave();

    const fourth = await tab.visit({ navigation: "reload" });
    untouched(fourth, "reload after the relaunch");
    fourth.crash();
    const fifth = await tab.visit({ navigation: "navigate" });
    assert.deepEqual([fifth.frames(), device.status()[CLOCK], fifth.shown.length], [[], ["quarantined", ONE], 1], "a new crash is seen again");
  });
});

test("no ordinary end ever quarantines a plugin, whatever the tab or the browser went through", async () => {
  const ends: [string, (tab: BrowserTab, page: PluginPage) => Promise<PluginPage>][] = [
    ["reload", (tab, page) => (page.leave(), tab.visit({ navigation: "reload" }))],
    ["another address of rcord", (tab, page) => (page.leave(), tab.visit({ navigation: "navigate" }))],
    ["closed tab, then a new one", (_, page) => (page.leave(), page.device.newTab().visit({ navigation: "navigate" }))],
    ["closed tab opened again", (tab, page) => (page.leave(), tab.copy().visit({ navigation: "back_forward" }))],
    ["killed browser, then a new tab", (_, page) => (page.crash(), page.device.newTab().visit({ navigation: "navigate" }))],
    ["killed browser, then its session restored", (tab, page) => (page.crash(), tab.copy().visit({ navigation: "back_forward" }))],
    ["killed browser, session restored offline, then an attempt that works", (tab, page) => (page.crash(), tab.copy().visit({ navigation: "navigate" }))],
    ["killed browser, session restored offline, then a reload that works", (tab, page) => (page.crash(), tab.copy().visit({ navigation: "reload" }))],
    ["page put to sleep by the browser", (tab, page) => (page.crash(), tab.copy().visit({ navigation: "back_forward", discarded: true }))],
    ["page put to sleep by a browser that keeps the window", (tab, page) => (page.crash(), tab.visit({ navigation: "reload", discarded: true }))],
    ["duplicate beside the original", (tab) => tab.copy().visit({ navigation: "back_forward" })],
    ["window opened by a page that closes at once", (tab, page) => {
      const copy = tab.copy();
      page.leave();
      return copy.visit({ navigation: "navigate" });
    }],
    ["reload on a phone that tells the page only once it is hidden", (tab, page) => {
      const name = page.page.window.name;
      page.event("pagehide");
      page.crash(name);
      return tab.visit({ navigation: "reload" });
    }],
    ["reload that overtakes the end of the old page", (tab, page) => {
      tab.name = page.page.window.name;
      return tab.visit({ navigation: "reload" });
    }],
  ];
  for (const [label, end] of ends) {
    await onDevice([CLOCK], async (device) => {
      const tab = device.newTab();
      const next = await end(tab, await tab.visit({ navigation: "navigate" }));
      untouched(next, label);
      next.leave();
      const after = await next.tab.visit({ navigation: "reload" });
      untouched(after, `${label}, then a reload`);
      after.crash();
      const crashed = await after.tab.visit({ navigation: "reload" });
      assert.deepEqual([crashed.frames(), device.status()[CLOCK]], [[], ["quarantined", ONE]], `${label}: a real crash is still seen afterwards`);
    });
  }
});

test("several plugins running at the crash are all stopped, the alert names them, and a relaunch one by one finds the culprit", async () => {
  await onDevice([CLOCK, COUNTER, TIMER], async (device) => {
    const tab = device.newTab();
    const first = await tab.visit({ navigation: "navigate" });
    await first.store.setStatus(TIMER, "paused", "Mis en pause par vous.");
    await first.steady();
    assert.deepEqual(Object.keys(first.mark()?.plugins ?? {}).sort(), [COUNTER, CLOCK]);
    first.crash();

    const second = await tab.visit({ navigation: "reload" });
    assert.deepEqual(second.frames(), []);
    assert.deepEqual(device.status(), { [CLOCK]: ["quarantined", TWO], [COUNTER]: ["quarantined", TWO], [TIMER]: ["paused", "Mis en pause par vous."] }, "a paused plugin is not blamed");
    assert.equal(second.shown.length, 1, "one alert for both");
    assert.deepEqual([second.shown[0].title, second.shown[0].plugin], ["Plugins mis en quarantaine", { name: "Horloge, Compteur", id: `${CLOCK}, ${COUNTER}` }]);
    assert.equal(
      second.shown[0].body,
      "La page a planté pendant que ces 2 plugins tournaient. Rien ne dit lequel est en cause, rcord les a donc tous arrêtés. Ils restent désactivés, même après un redémarrage, jusqu'à ce que vous les relanciez. Relancez-les un par un pour trouver celui qui fait planter la page.",
    );

    await relaunch(second, COUNTER);
    second.crash();
    const third = await tab.visit({ navigation: "reload" });
    assert.deepEqual([device.status()[COUNTER], device.status()[CLOCK]], [["quarantined", ONE], ["quarantined", TWO]], "only the relaunched one is blamed");
    assert.deepEqual(third.shown.map((alert) => alert.plugin), [{ name: "Compteur", id: COUNTER }]);
  });
});

test("the alert stays short with many plugins, and a plugin replaced by another version since the crash is not blamed", async () => {
  const ids = ["a", "b", "c", "d", "e"].map((letter) => `test.${letter}lpha`);
  await onDevice(ids, async (device) => {
    const tab = device.newTab();
    (await tab.visit({ navigation: "navigate" })).crash();
    const next = await archiveOf(ids[4], "Elpha", "2.0.0");
    const stores = device.disk.databases.get(own("rcord-plugins"))?.stores;
    const row = device.disk.rows(own("rcord-plugins"), "plugins").find((entry) => entry.id === ids[4]);
    stores?.get("plugins")?.rows.set(JSON.stringify(ids[4]), { ...row, version: "2.0.0", sha256: next.sha256 });
    stores?.get("archives")?.rows.set(JSON.stringify(ids[4]), { id: ids[4], bytes: next.bytes });
    const second = await tab.visit({ navigation: "reload" });
    assert.deepEqual(second.frames(), [ids[4]]);
    assert.deepEqual(second.shown.map((alert) => alert.plugin), [{ name: "Alpha, Blpha, Clpha et 1 de plus", id: "test.alpha, test.blpha, test.clpha et 1 de plus" }]);
  });
});

test("a hidden page that dies is blamed on its plugins only where the browser says which pages it put to sleep itself", async () => {
  const cases: [Browser, boolean, boolean][] = [
    ["chrome", false, true],
    ["chrome", true, true],
    ["android", false, true],
    ["android", true, false],
    ["other", false, true],
    ["other", true, false],
  ];
  for (const [browser, hidden, blamed] of cases) {
    await onDevice(
      [CLOCK],
      async (device) => {
        const tab = device.newTab();
        const first = await tab.visit({ navigation: "navigate" });
        first.hide(true);
        first.hide(hidden);
        assert.equal(first.mark()?.seen, !hidden);
        first.crash();
        const second = await tab.visit({ navigation: "reload" });
        assert.equal(device.status()[CLOCK][0], blamed ? "quarantined" : "active", `${browser}, ${hidden ? "hidden" : "visible"}`);
        assert.equal(second.shown.length, blamed ? 1 : 0);
      },
      browser,
    );
  }
});

test("the mark is written before the plugin is inserted and leaves with it: pause, safe mode, sign-out and page end", async () => {
  await onDevice([CLOCK, COUNTER], async (device) => {
    const tab = device.newTab();
    const page = await tab.visit({ navigation: "navigate" });
    const box = page.page.document.documentElement.byId(HOSTS_ID) as FakeElement;
    const insert = box.append.bind(box);
    const order: [string, boolean][] = [];
    box.append = (...nodes) => {
      order.push(...nodes.map((node): [string, boolean] => [node.dataset.pluginId, node.dataset.pluginId in (page.mark()?.plugins ?? {})]));
      insert(...nodes);
    };
    const running = (): string[] => Object.keys(page.mark()?.plugins ?? {}).sort();
    await page.store.setStatus(CLOCK, "paused", null);
    await page.steady();
    assert.deepEqual(running(), [COUNTER]);
    await relaunch(page, CLOCK);
    assert.deepEqual([running(), order], [[COUNTER, CLOCK], [[CLOCK, true]]]);

    const safe = await page.modules.load<SafeMode>("safeMode");
    safe.enterSafeMode("settings");
    await settle();
    assert.deepEqual([page.frames(), page.mark()], [[], null], "safe mode clears the marks with the plugins");
    safe.leaveSafeMode();
    await page.steady();
    assert.deepEqual(running(), [COUNTER, CLOCK]);

    page.modules.signOut();
    await settle();
    assert.deepEqual([page.frames(), page.mark()], [[], null], "signing out clears them too");
    page.modules.signIn();
    page.modules.panels.relayDispatch("READY", {});
    await until(() => page.frames().length === 2);
    assert.deepEqual(running(), [COUNTER, CLOCK]);

    await page.store.setStatus(COUNTER, "paused", null);
    await page.steady();
    page.crash();
    const next = await tab.visit({ navigation: "reload" });
    assert.deepEqual([device.status()[CLOCK], device.status()[COUNTER]], [["quarantined", ONE], ["paused", null]]);
    assert.equal(next.shown.length, 1);
  });
});

test("a page that leaves takes its window name, its mark and its lock away at once, and gets them back only if it stays or returns", async () => {
  await onDevice([CLOCK], async (device) => {
    const tab = device.newTab();
    const page = await tab.visit({ navigation: "navigate" });
    const name = page.page.window.name;
    const covered = async (label: string): Promise<void> => {
      await settle();
      assert.deepEqual([Object.keys(page.mark()?.plugins ?? {}), page.page.window.name, await page.held()], [[CLOCK], name, [`rcord-run-${page.mark()?.id}`]], label);
    };
    page.frame(CLOCK).say('m{"ready":1}');
    page.hide(true);
    await covered("while the page is open");
    assert.match(name, /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/, "whoever reads the name learns nothing about rcord");
    assert.equal(page.depart(true), "", "the next site of this tab reads no name");
    await settle();
    assert.deepEqual([page.mark(), await page.held()], [null, []], "nothing is held while the browser keeps the page in its cache");
    page.event("pageshow", true);
    await covered("back from the cache of the browser");

    page.event("beforeunload");
    page.event("beforeunload");
    await settle();
    assert.deepEqual([page.mark(), page.page.window.name, await page.held()], [null, "", []]);
    mock.timers.tick(29_000);
    assert.equal(page.mark(), null);
    mock.timers.tick(1_000);
    await covered("the page never left: a download, a refused prompt");
    page.crash();
    await tab.visit({ navigation: "reload" });
    assert.deepEqual(device.status()[CLOCK], ["quarantined", ONE]);
  });
});

test("a page that dies between the watchdog and its record still keeps the plugin off, and a recorded quarantine leaves no mark", async () => {
  await onDevice([CLOCK], async (device) => {
    const tab = device.newTab();
    const first = await tab.visit({ navigation: "navigate" });
    first.frame(CLOCK).say("s");
    assert.deepEqual(first.frames(), [], "the watchdog has stopped it");
    first.crash();
    assert.deepEqual(device.status()[CLOCK], ["active", null], "the quarantine never reached the device");
    const second = await tab.visit({ navigation: "reload" });
    assert.deepEqual([second.frames(), device.status()[CLOCK]], [[], ["quarantined", ONE]]);

    await relaunch(second, CLOCK);
    second.frame(CLOCK).say("s");
    await until(() => device.status()[CLOCK][0] === "quarantined");
    await settle();
    assert.deepEqual([second.mark(), device.status()[CLOCK][1]], [null, "rcord l'a arrêté : il a envoyé un message de plus de 64 Ko."]);
  });
});

test("two tabs: a living tab judges nobody, and the verdict of the crashed one stops the plugin in both", async () => {
  await onDevice([CLOCK], async (device) => {
    const left = device.newTab();
    const crashed = await left.visit({ navigation: "navigate" });
    const right = device.newTab();
    const living = await right.visit({ navigation: "navigate" });
    untouched(living, "second tab");
    left.name = crashed.page.window.name;
    device.locks?.close(crashed.life);
    crashed.life.closed = true;
    const back = await left.visit({ navigation: "reload" });
    assert.deepEqual([back.frames(), device.status()[CLOCK]], [[], ["quarantined", ONE]]);
    living.front();
    assert.deepEqual(living.frames(), [CLOCK]);
    living.page.window.dispatchEvent(storageEvent(own("rcord.plugins.revision")));
    await until(() => living.frames().length === 0);
    await settle();
    assert.deepEqual([living.frames(), living.shown, living.mark()], [[], [], null], "the other tab stops it without a second alert");
  });
  await onDevice([CLOCK], async (device) => {
    const tabs = [device.newTab(), device.newTab()];
    const pages = [await tabs[0].visit({ navigation: "navigate" }), await tabs[1].visit({ navigation: "navigate" })];
    pages.forEach((page) => page.crash());
    const first = await tabs[0].visit({ navigation: "reload" });
    const second = await tabs[1].visit({ navigation: "reload" });
    assert.deepEqual([first.shown.length, second.shown.length, device.status()[CLOCK]], [1, 0, ["quarantined", ONE]], "two tabs that crash together give one alert");
  });
});

test("a local base that cannot be read yet never makes rcord forget the crash", async () => {
  await onDevice([CLOCK], async (device) => {
    const tab = device.newTab();
    (await tab.visit({ navigation: "navigate" })).crash();
    device.disk.refuseOpen = (database) => database === own("rcord-plugins");
    const page = await tab.visit({ navigation: "reload" }, false);
    assert.deepEqual([page.frames(), page.shown, get(page.store.pluginsState).error !== null], [[], [], true]);
    device.disk.refuseOpen = null;
    await page.steady();
    assert.deepEqual([page.frames(), page.shown.length, device.status()[CLOCK]], [[], 1, ["quarantined", ONE]]);
  });
});

test("a crash that could not be recorded yet is still known after a reload, another crash or a hidden page, and is told once", async () => {
  const endings: [string, string, (page: PluginPage) => void][] = [
    ["reloaded", "", (page) => page.leave()],
    ["crashed again", "", (page) => page.crash()],
    ["hidden, shown, then reloaded", "", (page) => (page.hide(true), page.hide(false), page.leave())],
    ["in a window named by another page", "portail", (page) => (page.hide(true), page.leave())],
  ];
  for (const [ending, name, end] of endings) {
    await onDevice([CLOCK], async (device) => {
      const tab = device.newTab();
      tab.name = name;
      (await tab.visit({ navigation: "navigate" })).crash();
      device.disk.refuseOpen = (database) => database === own("rcord-plugins");
      for (let turn = 0; turn < 2; turn += 1) {
        const page = await tab.visit({ navigation: "reload" }, false);
        assert.deepEqual([page.frames(), page.shown, device.status()[CLOCK]], [[], [], ["active", null]], ending);
        end(page);
      }
      device.disk.refuseOpen = null;
      const back = await tab.visit({ navigation: "reload" });
      assert.deepEqual([back.frames(), back.shown.length, back.mark(), device.status()[CLOCK]], [[], 1, null, ["quarantined", ONE]], ending);
      back.leave();
      const after = await tab.visit({ navigation: "reload" });
      assert.deepEqual([after.frames(), after.shown, after.mark()], [[], [], null], ending);
      await relaunch(after, CLOCK);
      after.leave();
      untouched(await tab.visit({ navigation: "reload" }), `${ending}, then started again`);
    });
  }
});

test("a quarantine that cannot be recorded still holds for this page, says so, and never locks the plugin out", async () => {
  await onDevice([CLOCK], async (device) => {
    const tab = device.newTab();
    (await tab.visit({ navigation: "navigate" })).crash();
    device.disk.refusePut = (store, row) => store === "plugins" && row.status === "quarantined";
    const page = await tab.visit({ navigation: "reload" }, false);
    assert.deepEqual([page.frames(), device.status()[CLOCK]], [[], ["active", null]], "the plugin does not start although it is still marked active");
    assert.deepEqual(page.shown.map((alert) => alert.body), [`${ONE} Il reste désactivé, mais seulement jusqu'au prochain rechargement, car cet appareil n'a pas pu enregistrer la quarantaine.`]);
    device.disk.refusePut = null;
    await page.store.setStatus(CLOCK, "paused", null);
    await page.steady();
    await page.store.setStatus(CLOCK, "active", null);
    await page.steady();
    assert.deepEqual(page.frames(), [CLOCK], "pausing it then starting it again works");
  });
});

test("without tab locks, without session storage, with a damaged mark or in a window that already has a name, plugins start as before", async () => {
  await onDevice([CLOCK], async (device) => {
    device.locks = null;
    const tab = device.newTab();
    const first = await tab.visit({ navigation: "navigate" });
    untouched(first, "no locks");
    assert.deepEqual([first.mark(), first.page.window.name], [null, ""], "nothing is recorded that could not be judged");
    first.crash();
    untouched(await tab.visit({ navigation: "reload" }), "no locks, after a crash");
  });
  await onDevice([CLOCK], async (device) => {
    const tab = device.newTab();
    tab.session.refuse = true;
    const first = await tab.visit({ navigation: "navigate" });
    untouched(first, "session storage refused");
    first.crash();
    untouched(await tab.visit({ navigation: "reload" }), "session storage refused, after a crash");
  });
  await onDevice([CLOCK], async (device) => {
    const tab = device.newTab();
    const sha256 = device.disk.rows(own("rcord-plugins"), "plugins")[0].sha256 as string;
    tab.session.values.set(RUN_KEY, JSON.stringify({ window: "", id: "", seen: true, plugins: { [CLOCK]: sha256 } }));
    tab.session.refuse = (key) => key === "rcord.plugins.window";
    const first = await tab.visit({ navigation: "reload" });
    untouched(first, "a window that cannot be told apart is never judged");
    assert.deepEqual([first.mark(), first.page.window.name], [null, ""]);
  });
  for (const damaged of ["{", "null", "[]", "7", '{"window":7,"plugins":{}}', '{"window":"x"}', '{"window":"","id":"","seen":true,"plugins":null}', `{"window":"","id":"","seen":true,"plugins":{"${CLOCK}":7}}`]) {
    await onDevice([CLOCK], async (device) => {
      const tab = device.newTab();
      tab.session.values.set(RUN_KEY, damaged);
      untouched(await tab.visit({ navigation: "reload" }), damaged);
    });
  }
  await onDevice([CLOCK], async (device) => {
    const tab = device.newTab();
    const names = new Set<string>();
    for (let turn = 0; turn < 3; turn += 1) {
      const page = await tab.visit({ navigation: "navigate" });
      untouched(page, "after an address typed in the tab, which hands the name to the next site");
      const name = page.page.window.name;
      names.add(name);
      page.depart();
      page.crash(name);
    }
    assert.equal(names.size, 3, "a name of rcord left on the tab is replaced at each load, never kept as an identity");
  });
  await onDevice([CLOCK], async (device) => {
    const tab = device.newTab();
    tab.name = "portail";
    const first = await tab.visit({ navigation: "navigate" });
    assert.equal(first.page.window.name, "portail", "a name given by another page is kept");
    assert.equal(first.depart(true), "portail");
    first.event("pageshow", true);
    await settle();
    first.crash();
    await tab.visit({ navigation: "reload" });
    assert.deepEqual(device.status()[CLOCK], ["quarantined", ONE], "and still tells the window apart");
  });
});
