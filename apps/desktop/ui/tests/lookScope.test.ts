import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { get } from "svelte/store";
import { PACK_SHA, SERVER, START, THEME_SHA, Tab, fill, own, revokedEvent, scene, settle, until } from "./support/modTab.ts";
import type { CssBoot, Packs, PluginStore, Studio } from "./support/modTab.ts";
import { storageEvent } from "./support/dom.ts";
import type { FakePage } from "./support/dom.ts";

type SafeMode = typeof import("../src/lib/safeMode.ts");
type PackLink = typeof import("../src/lib/mods/packLink.ts");
type Engine = typeof import("../src/lib/audio/soundEngine.ts");
type Move = typeof import("../src/lib/lookMove.ts");
type Appearance = typeof import("../src/lib/appearance.ts");
type Motion = typeof import("../src/lib/avatarMotion.ts");
type Identity = typeof import("../src/lib/identityPrefs.ts");

const SOURCES = join(import.meta.dirname, "..", "src");

const DEVICE: ReadonlySet<string> = new Set([
  "rcord.accounts",
  "rcord.activeAccount",
  "rcord.activity",
  "rcord.addingAccount",
  "rcord.audio",
  "rcord.audioInput",
  "rcord.audioOutput",
  "rcord.baseUrl",
  "rcord.chess.review",
  "rcord.chess.review.arrows",
  "rcord.chess.review.owner",
  "rcord.chess.review.speed",
  "rcord.chess.review.view",
  "rcord.customCss.safe",
  "rcord.devices",
  "rcord.drafts.",
  "rcord.echo",
  "rcord.embeds",
  "rcord.forumLayout",
  "rcord.gameSession",
  "rcord.games.muted",
  "rcord.hideMuted",
  "rcord.inbox.seen",
  "rcord.keybinds",
  "rcord.legacyCapture",
  "rcord.lobby.presets.",
  "rcord.localSets",
  "rcord.looks",
  "rcord.looks.clear",
  "rcord.looks.erase",
  "rcord.market.checks",
  "rcord.market.lastSync",
  "rcord.market.v1",
  "rcord.memberList",
  "rcord.mutedVolumes",
  "rcord.normalize",
  "rcord.notifications",
  "rcord.openFolders",
  "rcord.osDucking",
  "rcord.outbox",
  "rcord.pendingInvite",
  "rcord.place",
  "rcord.plugins.window",
  "rcord.poker.tracker",
  "rcord.refresh",
  "rcord.replay",
  "rcord.safeBanner.collapsed",
  "rcord.sealed.v1:",
  "rcord.secretDms.v1:",
  "rcord.recentCommands.v1:",
  "rcord.signOuts",
  "rcord.sketch.gallery.",
  "rcord.soundfx",
  "rcord.stageParticipants",
  "rcord.streamQuality",
  "rcord.streamVolumes",
  "rcord.streamer",
  "rcord.superColors",
  "rcord.token",
  "rcord.tokenExpiry",
  "rcord.vault",
  "rcord.transfers.live",
  "rcord.transfers.v1:",
  "rcord.trustedHosts",
  "rcord.userVolumes",
  "rcord.userVolumes.owner",
  "rcord.voice",
  "rcord.watch.captions",
  "rcord.watch.volume",
]);
const OTHER_BASES: readonly string[] = ["lib/e2eeVault.ts", "lib/ownDatabase.ts", "lib/secretStore.ts"];

function files(dir = SOURCES): string[] {
  return readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const path = join(dir, entry.name);
    return entry.isDirectory() ? files(path) : /\.(ts|svelte)$/.test(entry.name) ? [path] : [];
  });
}

const CODE = new Map(files().map((path) => [path.slice(SOURCES.length + 1).replaceAll("\\", "/"), readFileSync(path, "utf8")]));

function wearing(page: FakePage): string {
  return (page.document.adoptedStyleSheets as unknown as { css: string }[]).map((sheet) => sheet.css).join("");
}

async function dressed(page: FakePage): Promise<Tab> {
  page.local.setItem(own("rcord.customCss.guided"), JSON.stringify({ accent: "#ff0000", wallpaper: false }));
  page.local.setItem(own("rcord.mods.soundPacks"), "1");
  page.local.setItem(own("rcord.appearance"), JSON.stringify({ theme: "abyssal_cyan", fontScale: 110, accent: 0x336699 }));
  page.local.setItem(own("rcord.avatarMotion"), "always");
  page.local.setItem(own("rcord.typingIndicator"), "wave");
  const tab = await new Tab(page).open();
  tab.listen();
  tab.signIn();
  await (await tab.load<CssBoot>("cssBoot")).bootCustomCss();
  await (await tab.load<Studio>("themeStudio")).loadStudio();
  await (await tab.load<PackLink>("mods/packLink")).linkPacks();
  await (await tab.load<PluginStore>("plugins/pluginStore")).loadPlugins(true);
  await settle();
  return tab;
}

test("changing account or signing out takes off at once everything the account wore", async () => {
  for (const next of ["8", null]) {
    await scene(async (page) => {
      const tab = await dressed(page);
      const { studio } = await tab.load<Studio>("themeStudio");
      const { packState } = await tab.load<Packs>("mods/soundPacks");
      const { pluginsState } = await tab.load<PluginStore>("plugins/pluginStore");
      const { soundSource } = await tab.load<Engine>("audio/soundEngine");
      assert.match(wearing(page), /--libre/);
      assert.deepEqual([get(studio).themes.length, get(packState).packs.length, get(pluginsState).plugins.length], [2, 1, 1]);
      await until(() => soundSource("chat.message") === "pack");
      if (next === null) {
        tab.signOut();
      } else {
        tab.signIn(next);
      }
      assert.equal(wearing(page), "", "the very same instant");
      assert.deepEqual([get(studio).themes, get(studio).guided.accent, get(packState).packs, get(pluginsState).plugins], [[], null, [], []]);
      await settle();
      assert.equal(wearing(page), "");
      assert.equal(soundSource("chat.message"), "native");
      assert.deepEqual([...page.local.values.keys()].filter((key) => key.endsWith("|8")), [], "nothing is written for the account that arrives");
      tab.signIn("7");
      await until(() => wearing(page).includes("--libre"));
      assert.match(wearing(page), /--libre/, "its own look comes back with it");
    });
  }
});

test("the colours, the text size, the motion and the icon follow the account, and default ones greet a new one", async () => {
  await scene(async (page) => {
    const tab = await dressed(page);
    const appearance = await tab.load<Appearance>("appearance");
    const motion = await tab.load<Motion>("avatarMotion");
    const identity = await tab.load<Identity>("identityPrefs");
    const dress = (): unknown[] => {
      appearance.restoreAppearance();
      motion.restoreAvatarMotion();
      identity.restoreIdentityPrefs();
      return [get(appearance.appearance), get(motion.motion).pref, get(identity.typingStyle), page.document.documentElement.dataset.theme];
    };
    const first = [{ theme: "abyssal_cyan", fontScale: 110, accent: 0x336699 }, "always", "wave", "abyssal_cyan"];
    const plain = [{ theme: "dark", fontScale: 100, accent: null }, "hover", "dots", "dark"];
    assert.deepEqual(dress(), first);
    tab.signIn("8");
    assert.deepEqual(dress(), plain);
    appearance.setAppearance({ theme: "light" });
    tab.signOut();
    assert.deepEqual(dress(), plain, "the sign-in screen is nobody's");
    appearance.setAppearance({ theme: "crimson_eclipse" });
    tab.signIn("7");
    assert.deepEqual(dress(), first);
    tab.signIn("8");
    assert.equal((dress()[0] as { theme: string }).theme, "light", "what was changed on the sign-in screen belongs to nobody");
    await settle();
  });
});

test("a look still being read when the account changes is never shown to the next one", async () => {
  for (let lead = 0; lead < 24; lead += 1) {
    await scene(async (page) => {
      const tab = await new Tab(page).open();
      tab.listen();
      tab.signIn();
      const { loadStudio, studio } = await tab.load<Studio>("themeStudio");
      const { packState } = await tab.load<Packs>("mods/soundPacks");
      const { linkPacks } = await tab.load<PackLink>("mods/packLink");
      const { loadPlugins, pluginsState } = await tab.load<PluginStore>("plugins/pluginStore");
      page.local.setItem(own("rcord.mods.soundPacks"), "1");
      void loadStudio();
      void linkPacks();
      void loadPlugins(true);
      for (let turn = 0; turn < lead; turn += 1) {
        await new Promise((done) => setImmediate(done));
      }
      tab.signIn("8");
      await settle();
      assert.deepEqual([wearing(page), get(studio).themes, get(packState).packs, get(pluginsState).plugins], ["", [], [], []], `after ${lead} turns`);
    });
  }
});

test("a change still being saved when the account changes is kept for its author, and only for them", async () => {
  await scene(async (page, stored) => {
    const tab = await dressed(page);
    const { changeThemes, storeWallpaper } = await tab.load<Studio>("themeStudio");
    const { togglePack } = await tab.load<Packs>("mods/soundPacks");
    const { setStatus } = await tab.load<PluginStore>("plugins/pluginStore");
    assert.equal(typeof storeWallpaper, "function");
    const saved = Promise.all([
      changeThemes((themes) => ({ ok: true, themes: themes.filter((entry) => entry.id === "piege") })),
      togglePack("carillon", false),
      setStatus("test.horloge", "paused", "Mis en pause par vous."),
    ]);
    tab.signIn("8");
    await saved;
    await settle();
    assert.deepEqual(stored.rows(own("rcord-studio"), "items").find((row) => row.id === "themes")?.themes, [expectTheme(stored.rows(own("rcord-studio"), "items"))]);
    assert.deepEqual((stored.rows(own("rcord-mods"), "state")[0].entries as { enabled: boolean }[]).map((entry) => entry.enabled), [false]);
    assert.equal(page.local.getItem(own("rcord.mods.soundPacks")), null);
    assert.equal(wearing(page), "");
    assert.deepEqual([...stored.databases.keys()].filter((name) => name.endsWith("|8")), [], "no base is made for the account that arrives");
    assert.deepEqual([...page.local.values.keys()].filter((key) => key.endsWith("|8")), []);
    tab.signIn("7");
    await until(() => wearing(page).includes("--piege"));
    assert.doesNotMatch(wearing(page), /--libre/, "the theme removed just before the switch does not come back");
  });
});

function expectTheme(rows: Record<string, unknown>[]): unknown {
  const themes = rows.find((row) => row.id === "themes")?.themes as { id: string }[];
  return themes.find((entry) => entry.id === "piege");
}

test("a mod revoked while one account is signed in is held back for every account of the device, and an installation stays with its account", async () => {
  await scene(async (page, stored) => {
    fill(stored, (name) => own(name, "8"));
    for (const id of ["7", "8"]) {
      page.local.setItem(own("rcord.customCss.compiled", id), ":root{--piege:1}");
      page.local.setItem(own("rcord.customCss.version", id), "3");
    }
    const tab = await new Tab(page).open();
    tab.listen();
    tab.signIn("7");
    tab.registry.recordInstalled({ modId: "42", manifestId: "test.piege", kind: "theme", localId: "piege", versionId: "1", version: "1.0.0", sha256: THEME_SHA, name: "Piège", installedAt: START });
    tab.watch.watchMods("theme");
    await settle();
    tab.panels.relayDispatch("MOD_REVOKED", revokedEvent("theme", THEME_SHA));
    await settle();
    assert.equal(page.local.getItem(own("rcord.customCss.version", "8")), null, "the look saved by the other account is no longer trusted");
    tab.signIn("8");
    assert.deepEqual(tab.registry.currentRegistry().installed, {}, "what one account installed is not told to the other");
    assert.equal(tab.registry.revokedHash(THEME_SHA), true);
    await (await tab.load<SafeMode>("safeMode")).wearStoredCss();
    await until(() => wearing(page).includes("--libre"));
    assert.match(wearing(page), /--libre/);
    assert.doesNotMatch(wearing(page), /--piege/);
    tab.signIn("7");
    assert.deepEqual(Object.keys(tab.registry.currentRegistry().installed), ["42"]);
    assert.equal(tab.registry.revokedHash(PACK_SHA), false);
  });
});

test("safe mode asked on the sign-in screen holds whoever signs in", async () => {
  await scene(async (page) => {
    page.local.removeItem("rcord.token");
    const tab = await new Tab(page).open();
    tab.listen();
    const boot = await tab.load<CssBoot>("cssBoot");
    const safe = await tab.load<SafeMode>("safeMode");
    assert.equal(boot.bootCustomCss(), null);
    safe.enterSafeMode("link");
    page.local.setItem(own("rcord.customCss.compiled"), ":root{--libre:1}");
    page.local.setItem(own("rcord.customCss.version"), "3");
    tab.signIn("7");
    await settle();
    assert.equal(wearing(page), "");
    assert.equal(safe.safeModeOn(), true);
  });
});

test("the session tells the look before anything of it is on the screen, on the way in and on the way out", async () => {
  await scene(async (page) => {
    page.local.setItem(own("rcord.customCss.compiled"), ":root{--libre:1}");
    page.local.setItem(own("rcord.customCss.version"), "3");
    const tab = await new Tab(page).open();
    tab.listen();
    const seen: [string | undefined, string | null][] = [];
    tab.store.app.subscribe((state) => seen.push([state.user?.id, tab.look.lookOwner()]));
    class Socket extends EventTarget {
      close(): void {
        this.dispatchEvent(new Event("close"));
      }
    }
    Object.defineProperty(globalThis, "WebSocket", { configurable: true, value: Socket });
    void tab.store.startSession("jeton", { id: "8", username: "bruno" } as never).catch(() => undefined);
    await settle();
    tab.store.dropSession(null);
    await settle();
    for (const [user, owner] of seen.slice(1)) {
      assert.equal(owner, user === undefined ? null : `${SERVER}|${user}`);
    }
    assert.ok(seen.some(([user]) => user === "8"));
    assert.equal(wearing(page), "");
  });
});

test("a tab left on another account that signs out does not take the session of the account in use", async () => {
  await scene(async (page) => {
    const tab = await new Tab(page).open();
    tab.signIn("7");
    page.local.setItem("rcord.activeAccount", "8");
    page.local.setItem("rcord.token", "celui de 8");
    tab.store.dropSession(null);
    assert.equal(page.local.getItem("rcord.token"), "celui de 8");
    assert.equal(tab.api.getToken(), null);
    page.local.setItem("rcord.activeAccount", "7");
    tab.signIn("7");
    tab.store.dropSession(null);
    assert.equal(page.local.getItem("rcord.token"), null);
  });
});

test("every setting kept on the device says whether it follows the account, and the ones that do are named in one place", async () => {
  await scene(async (page) => {
    const tab = await new Tab(page).open();
    const { KEPT_KEYS, TAB_KEYS } = await tab.load<Move>("lookMove");
    const personal = new Set<string>([...KEPT_KEYS, ...TAB_KEYS, "rcord.market.installed"]);
    const listed = /export type LookKey =([\s\S]*?);/.exec(CODE.get("lib/look.ts") ?? "")?.[1] ?? "";
    assert.deepEqual([...listed.matchAll(/"([^"]+)"/g)].map((match) => match[1]).sort(), [...personal].sort(), "the move knows every setting that follows the account");
    for (const [path, code] of CODE) {
      for (const [, name] of code.matchAll(/["'`](rcord\.[A-Za-z][\w.]*(?::(?=\$\{|["'`]))?)(?=["'`]|\$\{)/g)) {
        if (!/^rcord\.(?:ready|on|commands|version|storage|theme|sounds|ui|toast|log)$/.test(name)) {
          assert.ok(personal.has(name) || DEVICE.has(name), `${path} : « ${name} » ne dit pas s'il suit le compte (lib/look.ts) ou l'appareil (cette liste)`);
        }
      }
      const names = new Set([...code.matchAll(/(?:const|let) (\w+)(?:: [^=\n]+)? = ["'`]([^"'`$]+)["'`]/g)].filter(([, , value]) => personal.has(value)).map(([, name]) => name));
      const imported = /\b(?:COMPILED_CSS_KEY|COMPILED_VERSION_KEY|WALLPAPER_FLAG_KEY|PLUGINS_FLAG_KEY|PACKS_FLAG_KEY|MODS_REVISION_KEY|PLUGINS_REVISION_KEY|MARKET_VIEW_KEY|DISPLAY_KEY|BACKDROP_KEY|POKER_PREFS_KEY|GUIDED_KEY|REVISION_KEY|THEME_MODS_KEY|INSTALLED_KEY|RUN_KEY)\b/;
      for (const [whole, argument] of code.matchAll(/(?:(?:localStorage|sessionStorage)\.(?:get|set|remove)Item|\brecall|\bremember)\(\s*([^,)]+)/g)) {
        const literal = /^["'`]([^"'`]+)["'`]$/.exec(argument)?.[1] ?? "";
        const direct = personal.has(literal) || names.has(argument.trim()) || imported.exec(argument)?.[0] === argument.trim() || argument.includes("mod_kv:") || argument.startsWith("`${KV_PREFIX}");
        assert.equal(direct, false, `${path} : ${whole} passe à côté de lib/look.ts`);
      }
      if (path !== "lib/look.ts") {
        assert.doesNotMatch(code, /\}@\$\{/, `${path} fabrique lui-même une clé de compte`);
      }
      if (code.includes("indexedDB.open(")) {
        assert.ok(OTHER_BASES.includes(path), `${path} ouvre une base locale sans passer par lib/ownDatabase.ts`);
      }
      if (/["'`]rcord-(?:studio|mods|plugins|camera)["'`]/.test(code) && path !== "lib/ownDatabase.ts") {
        assert.equal([...code.matchAll(/["'`]rcord-(?:studio|mods|plugins|camera)["'`]/g)].length, [...code.matchAll(/openOwn\("rcord-(?:studio|mods|plugins|camera)"/g)].length, path);
      }
    }
  });
});

test("clearing the look of the device takes it off at once, sends nothing to the server and leaves what a reload would show", async () => {
  await scene(async (page, stored) => {
    const tab = await dressed(page);
    const { clearLook } = await tab.load<Move>("lookMove");
    const { studio, loadStudio } = await tab.load<Studio>("themeStudio");
    const { packState, loadPacks } = await tab.load<Packs>("mods/soundPacks");
    const { pluginsState, loadPlugins } = await tab.load<PluginStore>("plugins/pluginStore");
    const { soundSource } = await tab.load<Engine>("audio/soundEngine");
    const appearance = await tab.load<Appearance>("appearance");
    await until(() => soundSource("chat.message") === "pack");
    page.local.setItem(own("mod_kv:test.horloge"), "{}");
    const sent = tab.calls.length;
    const work = clearLook(own("").slice(1));
    assert.equal(wearing(page), "", "the very same instant");
    assert.deepEqual([get(studio).themes, get(packState).packs, get(pluginsState).plugins], [[], [], []]);
    assert.equal(tab.look.writeOwn("rcord.customCss.compiled", ":root{--tard:1}"), false, "nothing is kept meanwhile");
    assert.equal(await work, true);
    await Promise.all([loadStudio(), loadPacks(true), loadPlugins(true)]);
    await settle();
    const shown = (): unknown[] => [wearing(page), get(studio).themes, get(studio).guided.accent, get(packState).packs, get(pluginsState).plugins, soundSource("chat.message")];
    assert.deepEqual(shown(), ["", [], null, [], [], "native"]);
    assert.deepEqual(tab.calls.slice(sent), [], "no other device changes its look");
    appearance.restoreAppearance();
    assert.deepEqual(get(appearance.appearance), { theme: "abyssal_cyan", fontScale: 110, accent: 0x336699 });
    assert.deepEqual([...page.local.values.keys()].filter((key) => key.includes("@")).sort(), [own("rcord.appearance"), own("rcord.avatarMotion"), own("rcord.typingIndicator")]);
    assert.equal(page.local.getItem("rcord.looks.clear"), null);
    assert.equal(tab.look.writeOwn("rcord.customCss.guided", null), true, "a new look can be made");
    assert.deepEqual([...stored.databases.keys()].filter((name) => name.includes("|8")), []);
  });
});

test("another tab of the account takes the look off with the one that clears it, and finishes its work", async () => {
  for (const id of ["7", "8"]) {
    await scene(async (page, stored) => {
      const tab = await dressed(page);
      const { lookClears } = await tab.load<typeof import("../src/lib/lookCleared.ts")>("lookCleared");
      const debt = JSON.stringify([own("", id).slice(1)]);
      page.local.setItem("rcord.looks.clear", debt);
      page.window.dispatchEvent(Object.assign(storageEvent("rcord.looks.clear"), { newValue: debt }));
      if (id === "8") {
        await settle();
        assert.match(wearing(page), /--libre/, "the other accounts keep theirs");
        return;
      }
      assert.equal(tab.look.lookOpen(own("").slice(1)), false);
      await until(() => get(lookClears) === 1);
      assert.equal(wearing(page), "");
      assert.equal(tab.look.lookOpen(own("").slice(1)), true);
      assert.deepEqual([...stored.databases.keys()].filter((name) => name.startsWith("rcord-") && name.endsWith("|7")), []);
      assert.equal(page.local.getItem("rcord.looks.clear"), null);
    });
  }
});
