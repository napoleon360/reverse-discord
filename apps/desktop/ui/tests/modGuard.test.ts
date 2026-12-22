import assert from "node:assert/strict";
import { mock, test } from "node:test";
import { get } from "svelte/store";
import { FakeDisk, mountIndexedDb } from "./support/indexedDb.ts";
import { installPage, storageEvent } from "./support/dom.ts";
import type { FakePage } from "./support/dom.ts";
import { blockModule, importsOf, moduleOf } from "./support/modules.ts";
import { ATTEMPT_LIMIT_MS, GuardLoop, NOTICE_AFTER, RETRY_MS, retryDelay } from "../src/lib/mods/guardLoop.ts";
import type { GuardVerdict, GuardView } from "../src/lib/mods/guardLoop.ts";

type Watch = typeof import("../src/lib/mods/guardWatch.ts");
type Registry = typeof import("../src/lib/mods/marketRegistry.ts");
type Studio = typeof import("../src/lib/themeStudio.ts");
type Packs = typeof import("../src/lib/mods/soundPacks.ts");
type Engine = typeof import("../src/lib/audio/soundEngine.ts");
type Runtime = typeof import("../src/lib/plugins/runtime.ts");
type Surfaces = typeof import("../src/lib/plugins/surfaces.ts");
type PluginStore = typeof import("../src/lib/plugins/pluginStore.ts");
type Panels = typeof import("../src/lib/panels.ts");
type Store = typeof import("../src/lib/store.ts");
type Api = typeof import("../src/lib/api.ts");
type CssBoot = typeof import("../src/lib/cssBoot.ts");

type Reply = { status: number; body: unknown } | "unreachable";

const THEME_SHA = "a".repeat(64);
const PACK_SHA = "b".repeat(64);
const PLUGIN_SHA = "c".repeat(64);
const FREE_SHA = "d".repeat(64);
const EMPTY = { revoked: [], updates: [], withdrawn: [], elsewhere: [] };
const START = 1_800_000_000_000;

let tabs = 0;

function theme(id: string, name: string, sha256: string | null): Record<string, unknown> {
  const css = `:root{--${id}:1}`;
  return sha256 === null
    ? { id, name, enabled: true, css, updatedAt: 1 }
    : { id, name, enabled: true, css, updatedAt: 1, origin: { modId: `test.${id}`, version: "1.0.0", author: "Test", description: "", sha256 } };
}

function plugin(id: string, sha256: string): Record<string, unknown> {
  return {
    id,
    name: id,
    version: "1.0.0",
    author: "Test",
    description: "",
    sha256,
    size: 10,
    source: "rcordmod",
    installedAt: 1,
    updatedAt: 1,
    permissions: [],
    granted: [],
    pending: [],
    status: "active",
    reason: null,
  };
}

function pack(id: string, sha256: string): Record<string, unknown> {
  return {
    id,
    modId: `test.${id}`,
    name: id,
    version: "1.0.0",
    author: "Test",
    description: "",
    sha256,
    source: "import",
    installedAt: 1,
    bytes: 4,
    sounds: [{ id: "chat.message", path: "sounds/a.wav", container: "wav", duration: 1, size: 4, loudnessDb: null, gainDb: 0 }],
  };
}

function disk(): FakeDisk {
  const made = new FakeDisk();
  made.seed("rcord-studio", 1, { items: { keyPath: "id", rows: [{ id: "themes", themes: [theme("libre", "Libre", FREE_SHA), theme("piege", "Piège", THEME_SHA)] }] } });
  made.seed("rcord-mods", 1, {
    packs: { keyPath: "id", rows: [pack("carillon", PACK_SHA)] },
    sounds: { keyPath: "key", rows: [{ key: "carillon/chat.message", bytes: new ArrayBuffer(4) }] },
    state: { keyPath: "id", rows: [{ id: "stack", entries: [{ id: "carillon", enabled: true, normalize: false }] }] },
  });
  made.seed("rcord-plugins", 1, { plugins: { keyPath: "id", rows: [plugin("test.horloge", PLUGIN_SHA)] }, archives: { keyPath: "id", rows: [] } });
  mountIndexedDb(made);
  return made;
}

class Tab {
  readonly id: string;
  readonly page: FakePage;
  readonly calls: { path: string; at: number }[] = [];
  reply: Reply = { status: 200, body: EMPTY };
  served = "/assets/index-A.js";
  watch!: Watch;
  registry!: Registry;
  api!: Api;
  store!: Store;
  panels!: Panels;

  constructor(page: FakePage) {
    tabs += 1;
    this.id = String(tabs);
    this.page = page;
  }

  load<T>(path: string): Promise<T> {
    return moduleOf<T>(path, this.id);
  }

  async open(): Promise<this> {
    this.api = await this.load<Api>("api");
    this.store = await this.load<Store>("store");
    this.panels = await this.load<Panels>("panels");
    this.registry = await this.load<Registry>("mods/marketRegistry");
    this.watch = await this.load<Watch>("mods/guardWatch");
    this.api.configure({ baseUrl: "https://rcord.test", token: "jeton" });
    return this;
  }

  listen(): void {
    Object.defineProperty(globalThis, "fetch", {
      configurable: true,
      value: async (input: string) => {
        const path = input.replace("https://rcord.test/api/v1", "");
        this.calls.push({ path, at: Date.now() });
        if (path === "/") {
          return new Response(`<script type="module" crossorigin src="${this.served}"></script>`, { status: 200 });
        }
        if (this.reply === "unreachable") {
          throw new TypeError("Failed to fetch");
        }
        return new Response(JSON.stringify(this.reply.body), { status: this.reply.status, headers: { "content-type": "application/json" } });
      },
    });
  }

  signIn(id = "7"): void {
    this.store.app.update((state) => ({ ...state, user: { ...(state.user ?? {}), id, username: `compte${id}` } }) as typeof state);
  }

  signOut(): void {
    this.store.app.update((state) => ({ ...state, user: null }));
  }

  syncs(): number[] {
    return this.calls.filter((call) => call.path === "/marketplace/sync").map((call) => call.at - START);
  }

  view(): GuardView {
    return get(this.watch.guardView);
  }

  notice(part = "mod-guard-notice"): ReturnType<FakePage["document"]["documentElement"]["find"]> {
    return this.page.document.documentElement.find(part);
  }
}

async function settle(): Promise<void> {
  for (let turn = 0; turn < 60; turn += 1) {
    await new Promise((done) => setImmediate(done));
  }
}

async function until(done: () => boolean): Promise<void> {
  for (let turn = 0; turn < 5_000 && !done(); turn += 1) {
    await new Promise((next) => setImmediate(next));
  }
}

async function pass(ms: number): Promise<void> {
  let left = ms;
  while (left > 0) {
    const step = Math.min(left, 1_000);
    mock.timers.tick(step);
    left -= step;
    await settle();
  }
}

async function scene(run: (page: FakePage, stored: FakeDisk) => Promise<void>): Promise<void> {
  mock.timers.enable({ apis: ["setTimeout", "setInterval", "Date"], now: START });
  const page = installPage();
  const stored = disk();
  try {
    await run(page, stored);
  } finally {
    blockModule("marketGuard", false);
    mock.timers.reset();
  }
}

function revokedEvent(kind: string, sha256: string): Record<string, unknown> {
  return { id: "42", manifest_id: "test.piege", class: kind, name: "Piège", reason: "Vole les jetons", revoked_at: 5, sha256: [sha256] };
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
    assert.match(page.local.getItem("rcord.customCss.compiled") ?? "", /--piege/, "a theme nobody revoked stays applied");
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
    assert.equal(page.local.getItem("rcord.customCss.version"), null, "the compiled themes are no longer trusted at the next start");

    const next = await new Tab(page).open();
    next.listen();
    next.reply = "unreachable";
    const boot = await next.load<CssBoot>("cssBoot");
    page.local.setItem("rcord.plugins.on", "1");
    await boot.bootCustomCss();
    await settle();
    const compiled = page.local.getItem("rcord.customCss.compiled") ?? "";
    assert.match(compiled, /--libre/);
    assert.doesNotMatch(compiled, /--piege/, "the revoked theme is left out without the check module");
    const packs = await next.load<Packs>("mods/soundPacks");
    const engine = await next.load<Engine>("audio/soundEngine");
    await packs.refreshPackOverrides();
    assert.equal(engine.soundSource("chat.message"), "native", "the revoked pack plays nothing");
    next.signIn();
    await settle();
    const saved = stored.rows("rcord-plugins", "plugins")[0];
    assert.deepEqual([saved.status, saved.reason], ["quarantined", "Révoqué par l'administration de l'instance : motif non conservé sur cet appareil"]);
    assert.equal(next.registry.blockedFor(next.registry.currentRegistry(), "theme", "piege")?.name, "Piège");
  });
});

test("the check itself disables what the server lists and says it once, even when the copy was already held back", async () => {
  await scene(async (page, stored) => {
    const tab = await new Tab(page).open();
    tab.listen();
    tab.registry.rememberRevoked([THEME_SHA]);
    const studio = await tab.load<Studio>("themeStudio");
    await studio.loadStudio();
    assert.doesNotMatch(page.local.getItem("rcord.customCss.compiled") ?? "", /--piege/);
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
    const themes = stored.rows("rcord-studio", "items")[0].themes as { id: string; enabled: boolean }[];
    assert.deepEqual(themes.map((entry) => [entry.id, entry.enabled]), [["libre", true], ["piege", false]]);
    assert.deepEqual((stored.rows("rcord-mods", "state")[0].entries as { enabled: boolean }[]).map((entry) => entry.enabled), [false]);
    assert.equal(stored.rows("rcord-plugins", "plugins")[0].reason, "Révoqué par l'administration de l'instance : Vole les jetons");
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
    for (const name of ["rcord-studio", "rcord-mods", "rcord-plugins"]) {
      stored.refuseOpen = (database) => database === name;
      tab.signIn(name);
      tab.watch.watchMods("theme");
      await tab.watch.checkMods();
      await settle();
      assert.deepEqual([tab.view().verified, tab.view().trouble], [false, "server"], name);
      if (name === "rcord-studio") {
        assert.equal(stored.rows("rcord-plugins", "plugins")[0].status, "quarantined", "a broken theme base never shields a revoked plugin");
      }
    }
    assert.equal((stored.rows("rcord-studio", "items")[0].themes as unknown[]).length, 2);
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
    page.local.setItem("rcord.customCss.compiled", ":root{--libre:1}\n:root{--piege:1}");
    page.local.setItem("rcord.customCss.version", "2");
    page.local.setItem("rcord.market.v1", JSON.stringify({ installed: {}, blocked: {}, revokedHashes: [THEME_SHA] }));
    const tab = await new Tab(page).open();
    tab.listen();
    const boot = await tab.load<CssBoot>("cssBoot");
    await boot.bootCustomCss();
    await settle();
    const compiled = page.local.getItem("rcord.customCss.compiled") ?? "";
    assert.match(compiled, /--libre/);
    assert.doesNotMatch(compiled, /--piege/);
    assert.equal(page.local.getItem("rcord.customCss.version"), boot.COMPILED_VERSION);
    assert.equal((stored.rows("rcord-studio", "items")[0].themes as unknown[]).length, 2, "the theme itself is kept on the device");
    tab.signIn();
    await pass(5_000);
    assert.equal(tab.syncs().length, 1, "an old device with an imported theme is checked");
  });
});

test("guided colours alone never wake the check, and an unknown state always does", async () => {
  await scene(async (page, stored) => {
    stored.seed("rcord-studio", 1, { items: { keyPath: "id", rows: [{ id: "themes", themes: [theme("main", "Fait main", null)] }] } });
    const tab = await new Tab(page).open();
    tab.listen();
    tab.signIn();
    await (await tab.load<Studio>("themeStudio")).loadStudio();
    await pass(10_000);
    assert.equal(page.local.getItem("rcord.customCss.mods"), "0");
    assert.equal(tab.syncs().length, 0);
    page.local.removeItem("rcord.customCss.mods");
    const safe = await tab.load<typeof import("../src/lib/safeMode.ts")>("safeMode");
    safe.applyCompiledCss(":root{--main:1}");
    await settle();
    assert.equal(tab.syncs().length, 1);
    assert.ok(importsOf("marketGuard") > 0);
  });
});
