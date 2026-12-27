import assert from "node:assert/strict";
import { before, test } from "node:test";
import { get } from "svelte/store";
import { installPage } from "./support/dom.ts";
import type { FakePage } from "./support/dom.ts";
import { renderComponent, sharedModule } from "./support/render.ts";
import { THEMES, colorIn, rulesOf, styled } from "./support/themes.ts";
import { contrastOf } from "../src/lib/cosmeticIds.ts";

type Store = typeof import("../src/lib/store.ts");
type Call = { method: string; path: string; body: unknown };

const nothing = (): void => undefined;

let page: FakePage;
let app: Store["app"];

const paths = (html: string): string[] => [...html.matchAll(/<path\b[^>]*\bd="([^"]*)"/g)].map((match) => match[1]);
const drawn = (html: string): { name: string; outlines: string[] }[] =>
  [...html.matchAll(/<svg\b[^>]*\bdata-icon="([^"]*)"[^>]*>([\s\S]*?)<\/svg>/g)].map((match) => ({ name: match[1], outlines: paths(match[2]) }));
const plain = (html: string): string => html.replace(/<!--.*?-->/gs, "").replace(/\bs\d+(-\d+)*-cut\b/g, "cut");
const words = (html: string): string => plain(html).replace(/<[^>]*>/g, "").replace(/\s+/g, " ").trim();

before(async () => {
  page = installPage();
  const define = (name: string, value: unknown): void => void Object.defineProperty(globalThis, name, { configurable: true, writable: true, value });
  define("navigator", { onLine: true, userAgent: "", language: "fr", languages: ["fr"], platform: "" });
  define("matchMedia", () => ({ matches: false, addEventListener: nothing, removeEventListener: nothing }));
  ({ app } = await sharedModule<Store>("lib/store"));
  app.update((state) => ({ ...state, user: { id: "1", username: "alice" }, activeGuildId: "7", guilds: [{ id: "7", owner_id: "1", name: "Atelier" }] }) as never);
});

async function answering<T>(answer: unknown, run: () => Promise<T>): Promise<{ result: T; calls: Call[] }> {
  const calls: Call[] = [];
  const kept = globalThis.fetch;
  globalThis.fetch = (async (input: string | URL, init?: RequestInit) => {
    calls.push({ method: init?.method ?? "GET", path: new URL(String(input), "https://rcord.test/").pathname, body: init?.body === undefined || init.body === null ? null : JSON.parse(String(init.body)) });
    return new Response(JSON.stringify(answer), { status: 200, headers: { "content-type": "application/json" } });
  }) as typeof fetch;
  try {
    return { result: await run(), calls };
  } finally {
    globalThis.fetch = kept;
  }
}

test("every icon keeps its drawing, whether it comes with the startup chunk or with a screen opened on demand", async () => {
  const { ICONS } = await sharedModule<typeof import("../src/lib/icons.ts")>("lib/icons");
  const { SLASH, START_ICONS } = await sharedModule<typeof import("../src/lib/startIcons.ts")>("lib/startIcons");
  const names = Object.keys(ICONS) as (keyof typeof ICONS)[];
  const onDemand = names.filter((name) => !(name in START_ICONS));
  assert.ok(onDemand.length > 40, String(onDemand.length));
  for (const name of names) {
    const outlines: readonly string[] = ICONS[name];
    const html = await renderComponent("Icon", { name, size: 18 });
    const cut = outlines.at(-1) === SLASH;
    assert.deepEqual(paths(html), cut ? [SLASH, ...outlines] : outlines, name);
    if (name in START_ICONS) {
      assert.equal(plain(await renderComponent("StartIcon", { name, size: 18 })), plain(html), name);
    }
  }
});

test("the settings draw icons that left the startup chunk, the login and the sudo prompt only need those of the startup", async () => {
  const { START_ICONS } = await sharedModule<typeof import("../src/lib/startIcons.ts")>("lib/startIcons");
  const settings = drawn(await renderComponent("AccountSettings", { onclose: nothing }));
  assert.ok(settings.some((icon) => !(icon.name in START_ICONS)), settings.map((icon) => icon.name).join(" "));
  for (const [path, props] of [["LoginScreen", {}], ["SudoPrompt", { settle: nothing }], ["mods/SafeModeBanner", { onleave: nothing }]] as const) {
    const icons = drawn(await renderComponent(path, props));
    assert.ok(icons.length > 0, path);
    for (const icon of icons) {
      assert.ok(icon.name in START_ICONS, `${path}: ${icon.name}`);
      assert.ok(icon.outlines.length > 0, `${path}: ${icon.name}`);
    }
  }
});

test("the shortcut help and the shortcut settings name the keys with the module that left the startup chunk", async () => {
  const help = await renderComponent("ShortcutHelp", { embedded: true });
  const rows = [...help.matchAll(/<div class="row[^>]*>([\s\S]*?)<\/div>/g)].map((row) => words(row[1]));
  assert.ok(rows.includes("Ctrl+K Ouvrir la palette : aller à un salon, un serveur ou un message privé"), rows.slice(0, 3).join(" | "));
  const settings = await renderComponent("settings/KeybindSettings", {});
  assert.match(plain(settings), /data-testid="keybind-safe-mode">Ctrl \+ Maj \+ F12</);
  const { comboFromEvent } = await sharedModule<typeof import("../src/lib/keyCombos.ts")>("lib/keyCombos");
  const { matchesCombo } = await sharedModule<typeof import("../src/lib/comboMatch.ts")>("lib/comboMatch");
  const { DEFAULT_KEYBINDS, formatCombo } = await sharedModule<typeof import("../src/lib/keybinds.ts")>("lib/keybinds");
  const pressed = { key: "k", code: "KeyK", ctrlKey: true, altKey: false, shiftKey: false, metaKey: false };
  assert.equal(matchesCombo(pressed, DEFAULT_KEYBINDS.local.palette), true);
  assert.equal(matchesCombo({ ...pressed, shiftKey: true }, DEFAULT_KEYBINDS.local.palette), false);
  assert.equal(matchesCombo({ ...pressed, altKey: true }, DEFAULT_KEYBINDS.local.palette), false);
  assert.equal(formatCombo(comboFromEvent(pressed, "local")!), DEFAULT_KEYBINDS.local.palette);
});

test("the role editor offers its swatches and keeps the chosen colour", async () => {
  const draft = { name: "Modération", color: 0x2ecc71, hoist: false, mentionable: false, position: 1, permissions: 0 };
  const html = plain(await renderComponent("RoleManager", { embedded: true }, { selectedId: "new", draft }));
  const swatches = [...html.matchAll(/<button\b[^>]*data-testid="role-color-swatch"[^>]*>/g)].map((match) => match[0]);
  assert.equal(swatches.length, 20);
  assert.deepEqual(swatches.filter((button) => button.includes('aria-pressed="true"')).map((button) => /title="([^"]*)"/.exec(button)?.[1]), ["#2ECC71"]);
  assert.match(html, /<input type="color" value="#2ecc71"/);
});

test("the preview of a role shows its exact colour beside a name that stays readable in the six themes, whatever the colour", async () => {
  const { ROLE_SWATCHES } = await sharedModule<typeof import("../src/lib/roleColors.ts")>("lib/roleColors");
  const rules = rulesOf("RoleManager");
  const pill = styled(rules, ".preview-role");
  assert.equal(styled(rules, ".preview-pip")["background-color"], "var(--role-color, var(--role-default))");
  for (const theme of THEMES) {
    const seen = contrastOf(colorIn(theme, pill.color), colorIn(theme, pill["background-color"]));
    assert.ok(seen >= 4.5, `${theme}: ${seen.toFixed(2)}`);
  }
  for (const selector of [".preview", ".preview-role", ".preview-name"]) {
    assert.equal(styled(rules, selector).opacity, undefined, selector);
  }
  assert.equal(styled(rules, ".preview-name").color, undefined, "the name has the colour of its pill");
  for (const theme of THEMES) {
    assert.notEqual(colorIn(theme, "var(--role-default)"), colorIn(theme, pill["background-color"]), `${theme}: a role without a colour keeps a visible dot`);
  }
  for (const color of [0, ...ROLE_SWATCHES, 0x000001, 0x123456, 0x808080, 0xffffff]) {
    const draft = { name: "Modération", color, hoist: false, mentionable: false, position: 1, permissions: 0 };
    const html = plain(await renderComponent("RoleManager", { embedded: true }, { selectedId: "new", draft }));
    const shown = /<span class="preview-role[^>]*>[\s\S]*?data-testid="role-preview-name"[^>]*>([^<]*)</.exec(html);
    const hex = `#${color.toString(16).padStart(6, "0")}`;
    assert.equal(shown?.[1], "Modération", hex);
    const styles = [...(shown?.[0] ?? "").matchAll(/style="([^"]*)"/g)].map((match) => match[1].replace(/;$/, ""));
    assert.deepEqual(styles, color === 0 ? [] : [`--role-color: ${hex}`], "the colour goes to the dot and the border, never to the letters");
  }
});

test("a long name cut in the preview of a role keeps its beginning, in both writing directions", async () => {
  const draft = { name: "مشرفو المجتمع", color: 0, hoist: false, mentionable: false, position: 1, permissions: 0 };
  const html = plain(await renderComponent("RoleManager", { embedded: true }, { selectedId: "new", draft }));
  assert.match(html, /<span class="preview-name[^>]* dir="auto"[^>]*>مشرفو المجتمع</);
  assert.equal(styled(rulesOf("RoleManager"), ".preview-name")["text-overflow"], "ellipsis");
});

test("the role editor says where a name takes the colour of a role, and the list of members does what it says", async () => {
  const before = get(app);
  const role = { id: "5", name: "Couleur", color: 0x3498db, hoist: false, mentionable: false, position: 2, permissions: 0 };
  const low = { ...role, id: "4", name: "Bas", color: 0xe74c3c, position: 1 };
  const bare = { ...role, id: "6", name: "Sans couleur", color: 0, position: 3 };
  const listed = async (nameplate?: string): Promise<string> => {
    app.update((state) => ({ ...state, roles: [bare, role, low], members: [{ id: "2", username: "bob", cosmetics: { nameplate } }], memberRoles: { "2": ["4", "5", "6"] }, presences: { "2": "online" } }) as never);
    return /<span class="name [^>]*data-testid="member-name-2"[^>]*>/.exec(plain(await renderComponent("MemberList", {})))?.[0] ?? "";
  };
  try {
    const said = words(await renderComponent("RoleManager", { embedded: true }, { selectedId: "new" }));
    assert.match(said, /le nom d'un membre prend la couleur de son rôle coloré le plus haut, sauf sur une plaque de nom\./);
    assert.match(await listed(), /style="color: #3498db;?"/, "the highest role that has a colour");
    const plated = await listed("cosmos");
    assert.notEqual(plated, "");
    assert.doesNotMatch(plated, /style="color/, "a nameplate keeps its own colour of text");
  } finally {
    app.set(before);
  }
});

test("a sound setting changed from its page is applied and kept for the next start", async () => {
  const { setSoundFx } = await sharedModule<typeof import("../src/lib/sharedActions.ts")>("lib/sharedActions");
  const { SOUND_PREFS_KEY, readSoundPrefs } = await sharedModule<typeof import("../src/lib/audio/soundPrefs.ts")>("lib/audio/soundPrefs");
  setSoundFx({ master: 40, sounds: { "voice.mute": false }, categories: { games: { volume: 10 } } });
  const live = get(app).soundfx;
  assert.equal(live.master, 40);
  assert.deepEqual(live.off, ["voice.mute"]);
  assert.deepEqual(live.categories.games, { volume: 10, enabled: true });
  assert.deepEqual(readSoundPrefs(page.local.getItem(SOUND_PREFS_KEY), null, null), live);
});

test("the official bot is still followed from the startup chunk and the instance calls work from their own module", async () => {
  const { refreshOfficialBot } = await sharedModule<typeof import("../src/lib/officialBot.ts")>("lib/officialBot");
  const bot = await answering({ user: { id: "9", username: "nex" }, online: true }, refreshOfficialBot);
  assert.deepEqual(bot.calls.map(({ method, path }) => `${method} ${path}`), ["GET /api/v1/official-bot"]);
  assert.deepEqual([bot.result.loaded, bot.result.user?.id, bot.result.online, bot.result.failed], [true, "9", true, false]);
  const system = await sharedModule<typeof import("../src/lib/systemApi.ts")>("lib/systemApi");
  const sent = await answering({ id: "3" }, () => system.publishAnnouncement({ title: "Pause", body: "Ce soir", severity: "maintenance", target_user_id: "12" }));
  assert.deepEqual(sent.calls, [{ method: "POST", path: "/api/v1/admin/system-announcements", body: { title: "Pause", body: "Ce soir", severity: "maintenance", target_user_id: "12" } }]);
  const notes = await answering({ current_version: "0.1.0", entries: [] }, () => system.fetchChangelog("0.0.9"));
  assert.deepEqual(notes.calls.map(({ method, path }) => `${method} ${path}`), ["GET /api/v1/system/changelog"]);
});

test("the palette or the shortcut help that cannot be loaded closes, says so and can be asked again", async () => {
  const { closeWhenMissing } = await sharedModule<typeof import("../src/lib/lateScreen.ts")>("lib/lateScreen");
  let closed = 0;
  const close = (): void => void (closed += 1);
  app.update((state) => ({ ...state, error: null }));
  await closeWhenMissing(Promise.resolve({}), "La palette", close);
  assert.deepEqual([closed, get(app).error], [0, null]);
  await closeWhenMissing(Promise.reject(new TypeError("Failed to fetch dynamically imported module")), "L'aide des raccourcis", close);
  assert.deepEqual([closed, get(app).error], [1, "L'aide des raccourcis n'a pas pu être chargée : vérifiez la connexion au serveur, puis réessayez."]);
  app.update((state) => ({ ...state, error: null }));
});

test("a menu that cannot be loaded says so, and asking again opens it where it was asked", async () => {
  const { closeContextMenu, contextMenu, menuFailure, showMenu } = await sharedModule<typeof import("../src/lib/contextMenu.ts")>("lib/contextMenu");
  const view = { x: 12, y: 34, label: "Salon", scope: "channel" as const, build: () => [] };
  let refusals = 2;
  const load = async () => {
    if (refusals > 0) {
      refusals -= 1;
      throw new TypeError("Failed to fetch dynamically imported module");
    }
    return view;
  };
  await showMenu(load);
  assert.equal(get(contextMenu), null);
  const again = get(menuFailure);
  assert.ok(again !== null);
  again();
  assert.equal(get(menuFailure), null, "the message leaves as soon as the menu is asked again");
  await new Promise((resolve) => setTimeout(resolve, 0));
  const last = get(menuFailure);
  assert.ok(last !== null, "a second refusal is said too");
  last();
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.deepEqual([get(contextMenu), get(menuFailure)], [view, null]);
  await showMenu(() => Promise.reject(new TypeError("Failed to fetch dynamically imported module")));
  closeContextMenu();
  assert.deepEqual([get(contextMenu), get(menuFailure)], [null, null]);
});
