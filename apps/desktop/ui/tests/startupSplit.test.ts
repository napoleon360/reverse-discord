import assert from "node:assert/strict";
import { before, test } from "node:test";
import { installPage } from "./support/dom.ts";
import { renderComponent, sharedModule } from "./support/render.ts";

type Store = typeof import("../src/lib/store.ts");

const nothing = (): void => undefined;

const paths = (html: string): string[] => [...html.matchAll(/<path\b[^>]*\bd="([^"]*)"/g)].map((match) => match[1]);
const drawn = (html: string): { name: string; outlines: string[] }[] =>
  [...html.matchAll(/<svg\b[^>]*\bdata-icon="([^"]*)"[^>]*>([\s\S]*?)<\/svg>/g)].map((match) => ({ name: match[1], outlines: paths(match[2]) }));
const plain = (html: string): string => html.replace(/<!--.*?-->/gs, "").replace(/\bs\d+(-\d+)*-cut\b/g, "cut");

before(async () => {
  installPage();
  const define = (name: string, value: unknown): void => void Object.defineProperty(globalThis, name, { configurable: true, writable: true, value });
  define("navigator", { onLine: true, userAgent: "", language: "fr", languages: ["fr"], platform: "" });
  define("matchMedia", () => ({ matches: false, addEventListener: nothing, removeEventListener: nothing }));
  const { app } = await sharedModule<Store>("lib/store");
  app.update((state) => ({ ...state, user: { id: "1", username: "alice" }, activeGuildId: "7", guilds: [{ id: "7", owner_id: "1", name: "Atelier" }] }) as never);
});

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
