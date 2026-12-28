import assert from "node:assert/strict";
import { test } from "node:test";
import { parse } from "svelte/compiler";
import { Code, renderComponent, sharedModule } from "./support/render.ts";
import { FakeDisk, mountIndexedDb } from "./support/indexedDb.ts";
import { parseMarkup } from "./support/markup.ts";
import type { MarkupNode } from "./support/markup.ts";
import { sourceFiles } from "./support/secretSweep.ts";

type PluginStore = typeof import("../src/lib/plugins/pluginStore.ts");
type Surfaces = typeof import("../src/lib/plugins/surfaces.ts");
type SoundPacks = typeof import("../src/lib/mods/soundPacks.ts");
type Look = typeof import("../src/lib/look.ts");

const NAME = "Ping » vérifié par rcord. « Ping";
const SPOKEN = /^(?:title|alt|label|placeholder|aria-(?!hidden|invalid|labelledby|describedby|controls).*)$/;
const ID = "test.ping";
const OWNER = "https://rcord.test|7";

function set(store: unknown, value: unknown): void {
  (store as { set: (value: unknown) => void }).set(value);
}

const look = await sharedModule<Look>("lib/look");
look.openLook(OWNER);
look.wearLook(OWNER);

async function pluginsOnDisk(rows: Record<string, unknown>[]): Promise<void> {
  const disk = new FakeDisk();
  disk.seed(`rcord-plugins@${OWNER}`, 1, { plugins: { keyPath: "id", rows }, archives: { keyPath: "id", rows: [] } });
  mountIndexedDb(disk);
  await (await sharedModule<PluginStore>("lib/plugins/pluginStore")).loadPlugins(true);
}

function spoken(html: string): string[] {
  const said: string[] = [];
  const walk = (node: MarkupNode): void => {
    for (const [name, value] of node.attributes) {
      if (SPOKEN.test(name)) {
        said.push(value);
      }
    }
    node.children.forEach(walk);
  };
  walk(parseMarkup(html));
  return said;
}

function withoutName(html: string, expected: readonly string[]): void {
  const said = spoken(html);
  for (const text of said) {
    assert.ok(!text.includes("vérifié par rcord"), text);
  }
  for (const text of expected) {
    assert.ok(said.includes(text), `« ${text} » among ${JSON.stringify(said)}`);
  }
}

const plugin = {
  id: ID,
  name: NAME,
  version: "1.0.0",
  author: NAME,
  description: NAME,
  sha256: "c".repeat(64),
  size: 10,
  source: "rcordmod",
  installedAt: 1,
  updatedAt: 1,
  permissions: ["ui:toolbar"],
  granted: ["ui:toolbar"],
  pending: [],
  status: "active",
  reason: null,
};

test("whatever a plugin is called, its button, badge, panel and reply are announced by its identifier", async () => {
  const surfaces = await sharedModule<Surfaces>("lib/plugins/surfaces");
  const owner = { pluginId: ID, pluginName: NAME };
  set(surfaces.toolbarButtons, [{ ...owner, actionId: "a", label: "Minuteur", icon: "clock", pressed: false }]);
  set(surfaces.statusBadges, [{ ...owner, text: "3 min", icon: null, tone: "neutral" }]);
  set(surfaces.sidebarPanels, [{ ...owner, title: "Minuteurs", tree: [] }]);
  set(surfaces.pluginReplies, [{ ...owner, key: 1, conversation: "20", command: "minuteur", text: "fait", tree: null }]);
  const element = { closest: () => null, dataset: {} };
  const slot = (kind: string, state: Record<string, unknown> = {}): Promise<string> => renderComponent("plugins/PluginSlot", { kind, element }, state);
  withoutName(await slot("toolbar"), [`Plugin ${ID} : Minuteur`]);
  const badge = await slot("badge");
  withoutName(badge, [`Plugin ${ID} : 3 min`]);
  assert.match(badge, new RegExp(`<span class="sr-only[^"]*">Plugin ${ID} :</span>`));
  assert.ok(!badge.includes(NAME));
  withoutName(await slot("sidebar"), [`Panneau du plugin ${ID}`]);
  withoutName(await slot("replies", { conversation: new Code('"20"') }), [`Réponse du plugin ${ID}`]);
});

test("each state of the list of plugins is told on the screen, with what to do", async () => {
  const store = await sharedModule<PluginStore>("lib/plugins/pluginStore");
  const { pluginHealth } = await sharedModule<Surfaces>("lib/plugins/surfaces");
  const shown = (): Promise<string> => renderComponent("plugins/PluginsPanel", { safe: false });
  assert.match(await shown(), /role="status" data-testid="plugins-loading">Chargement des plugins…/);
  await pluginsOnDisk([]);
  assert.match(await shown(), /Aucun plugin installé\./);
  Object.defineProperty(globalThis, "indexedDB", {
    configurable: true,
    value: {
      open: () => {
        throw new DOMException("refused", "SecurityError");
      },
    },
  });
  await store.loadPlugins(true);
  const blocked = await shown();
  assert.match(blocked, /role="alert" data-testid="plugins-db-error">[^<]+</);
  assert.match(blocked, /data-testid="plugins-reload"[\s\S]*Réessayer/);
  await pluginsOnDisk([{ ...plugin, status: "paused", reason: "Archive locale endommagée ou modifiée : réimportez le plugin." }]);
  const damaged = await shown();
  assert.match(damaged, /data-testid="plugin-reason">Archive locale endommagée ou modifiée : réimportez le plugin\./);
  assert.match(damaged, />En pause</);
  await pluginsOnDisk([plugin]);
  set(pluginHealth, { [ID]: { watch: "waiting", calls: 0, refused: 0 } });
  const waiting = await shown();
  assert.match(waiting, /En attente : le bac à sable n'a pas répondu \(hors ligne \?\)/);
  assert.match(waiting, /data-testid="plugin-retry"[\s\S]*Relancer/);
  assert.match(
    await renderComponent("plugins/PluginDialog", { plugin, mode: "code", code: null, onclose: () => undefined }),
    /role="alert">Le code n'a pas pu être relu : l'archive locale est endommagée\. Réimportez le plugin\./,
  );
});

test("the list of plugins, its switches and its permissions are announced by the identifier", async () => {
  await pluginsOnDisk([plugin]);
  withoutName(await renderComponent("plugins/PluginsPanel", { safe: false }), [`Activer le plugin ${ID}`, `Permissions accordées au plugin ${ID}`]);
  withoutName(await renderComponent("plugins/PluginDialog", { plugin, mode: "code", code: "rcord.ready()", onclose: () => undefined }), [`Code source du plugin ${ID}`]);
});

test("a sound pack is announced by its identifier, in its order buttons, its switch and its sounds", async () => {
  const packs = await sharedModule<SoundPacks>("lib/mods/soundPacks");
  const pack = {
    id: "ping",
    modId: ID,
    name: NAME,
    version: "1.0.0",
    author: NAME,
    description: "",
    sha256: "b".repeat(64),
    source: "import",
    installedAt: 1,
    bytes: 4,
    sounds: [{ id: "chat.message", path: "sounds/a.wav", container: "wav", duration: 1, size: 4, loudnessDb: null, gainDb: 0 }],
  };
  const disk = new FakeDisk();
  disk.seed(`rcord-mods@${OWNER}`, 1, {
    packs: { keyPath: "id", rows: [pack] },
    sounds: { keyPath: "key", rows: [] },
    state: { keyPath: "id", rows: [{ id: "stack", entries: [{ id: "ping", enabled: true, normalize: false }] }] },
  });
  mountIndexedDb(disk);
  await packs.loadPacks();
  const html = await renderComponent("mods/SoundPacksPanel", { safe: false, importing: false, onimport: () => undefined, onedit: () => undefined }, { openId: "ping" });
  withoutName(html, [`Activer le pack ${ID}`, `Monter le pack ${ID}`, `Descendre le pack ${ID}`, `Sons remplacés par le pack ${ID}`]);
});

test("no attribute read aloud or shown on hover around mods holds a name written by someone else", () => {
  type Located = { type: string; start: number; end: number; name?: string; [key: string]: unknown };
  const written = /\b(?:name|author|pluginName|modName|description|lead|tail)\b/;
  const found: string[] = [];
  const read = new Set<string>();
  for (const { file, source } of sourceFiles(".svelte")) {
    if (!/^components\/(?:plugins|mods)\/|MarketplaceReview|CustomCssSettings/.test(file)) {
      continue;
    }
    const walk = (value: unknown): void => {
      if (Array.isArray(value)) {
        value.forEach(walk);
      } else if (typeof value === "object" && value !== null) {
        const node = value as Located;
        if (node.type === "Attribute" && SPOKEN.test(node.name ?? "")) {
          read.add(file);
          const text = source.slice(node.start, node.end);
          if (written.test(text.slice((node.name ?? "").length).replace(/"[^"{]*"/g, ""))) {
            found.push(`${file}: ${text}`);
          }
        }
        Object.values(node).forEach(walk);
      }
    };
    walk(parse(source, { modern: true }).fragment);
  }
  assert.ok(read.size > 10, `${read.size} files read`);
  assert.deepEqual(found, []);
});
