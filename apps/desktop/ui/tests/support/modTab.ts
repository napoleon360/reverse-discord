import { mock } from "node:test";
import { get } from "svelte/store";
import type { GuardView } from "../../src/lib/mods/guardLoop.ts";
import { installPage } from "./dom.ts";
import type { FakePage } from "./dom.ts";
import { FakeDisk, mountIndexedDb } from "./indexedDb.ts";
import { blockModule, moduleOf } from "./modules.ts";

export type Watch = typeof import("../../src/lib/mods/guardWatch.ts");
export type Registry = typeof import("../../src/lib/mods/marketRegistry.ts");
export type Studio = typeof import("../../src/lib/themeStudio.ts");
export type Packs = typeof import("../../src/lib/mods/soundPacks.ts");
export type Engine = typeof import("../../src/lib/audio/soundEngine.ts");
export type Runtime = typeof import("../../src/lib/plugins/runtime.ts");
export type Surfaces = typeof import("../../src/lib/plugins/surfaces.ts");
export type PluginStore = typeof import("../../src/lib/plugins/pluginStore.ts");
export type Panels = typeof import("../../src/lib/panels.ts");
export type Store = typeof import("../../src/lib/store.ts");
export type Api = typeof import("../../src/lib/api.ts");
export type CssBoot = typeof import("../../src/lib/cssBoot.ts");
export type Look = typeof import("../../src/lib/look.ts");

export type Reply = { status: number; body: unknown } | "unreachable";

export const THEME_SHA = "a".repeat(64);
export const PACK_SHA = "b".repeat(64);
export const PLUGIN_SHA = "c".repeat(64);
export const FREE_SHA = "d".repeat(64);
export const EMPTY = { revoked: [], updates: [], withdrawn: [], elsewhere: [] };
export const START = 1_800_000_000_000;
export const SERVER = "https://rcord.test";

let tabs = 0;

export function own(name: string, id = "7"): string {
  return `${name}@${SERVER}|${id}`;
}

export function settledStorage(storage: FakePage["local"], id = "7"): void {
  storage.setItem("rcord.looks", "1");
  storage.setItem("rcord.baseUrl", SERVER);
  storage.setItem("rcord.activeAccount", id);
  storage.setItem("rcord.token", "jeton");
}

export function theme(id: string, name: string, sha256: string | null): Record<string, unknown> {
  const css = `:root{--${id}:1}`;
  return sha256 === null
    ? { id, name, enabled: true, css, updatedAt: 1 }
    : { id, name, enabled: true, css, updatedAt: 1, origin: { modId: `test.${id}`, version: "1.0.0", author: "Test", description: "", sha256 } };
}

export function plugin(id: string, sha256: string): Record<string, unknown> {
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

export function pack(id: string, sha256: string): Record<string, unknown> {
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

export function fill(made: FakeDisk, name: (base: string) => string = own): void {
  made.seed(name("rcord-studio"), 1, { items: { keyPath: "id", rows: [{ id: "themes", themes: [theme("libre", "Libre", FREE_SHA), theme("piege", "Piège", THEME_SHA)] }] } });
  made.seed(name("rcord-mods"), 1, {
    packs: { keyPath: "id", rows: [pack("carillon", PACK_SHA)] },
    sounds: { keyPath: "key", rows: [{ key: "carillon/chat.message", bytes: new ArrayBuffer(4) }] },
    state: { keyPath: "id", rows: [{ id: "stack", entries: [{ id: "carillon", enabled: true, normalize: false }] }] },
  });
  made.seed(name("rcord-plugins"), 1, { plugins: { keyPath: "id", rows: [plugin("test.horloge", PLUGIN_SHA)] }, archives: { keyPath: "id", rows: [] } });
}

export function disk(name?: (base: string) => string): FakeDisk {
  const made = new FakeDisk();
  fill(made, name);
  mountIndexedDb(made);
  return made;
}

export class Tab {
  readonly id: string;
  readonly page: FakePage;
  readonly calls: { path: string; at: number; body: string }[] = [];
  reply: Reply = { status: 200, body: EMPTY };
  serve: ((path: string, init: RequestInit) => Reply | null) | null = null;
  served = "/assets/index-A.js";
  watch!: Watch;
  registry!: Registry;
  api!: Api;
  store!: Store;
  panels!: Panels;
  look!: Look;

  constructor(page: FakePage) {
    tabs += 1;
    this.id = String(tabs);
    this.page = page;
  }

  load<T>(path: string): Promise<T> {
    return moduleOf<T>(path, this.id);
  }

  async open(): Promise<this> {
    this.look = await this.load<Look>("look");
    this.look.bootLook();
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
      value: async (input: string, init: RequestInit = {}) => {
        const path = input.replace("https://rcord.test/api/v1", "");
        this.calls.push({ path, at: Date.now(), body: typeof init.body === "string" ? init.body : "" });
        if (path === "/") {
          return new Response(`<script type="module" crossorigin src="${this.served}"></script>`, { status: 200 });
        }
        const reply = this.serve?.(path, init) ?? this.reply;
        if (reply === "unreachable") {
          throw new TypeError("Failed to fetch");
        }
        return new Response(JSON.stringify(reply.body), { status: reply.status, headers: { "content-type": "application/json" } });
      },
    });
  }

  signIn(id = "7"): void {
    this.look.wearLook(own("", id).slice(1));
    this.store.app.update((state) => ({ ...state, user: { ...(state.user ?? {}), id, username: `compte${id}` } }) as typeof state);
  }

  signOut(): void {
    this.look.wearLook(null);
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

export async function settle(): Promise<void> {
  for (let turn = 0; turn < 60; turn += 1) {
    await new Promise((done) => setImmediate(done));
  }
}

export async function until(done: () => boolean): Promise<void> {
  const limit = performance.now() + 2_000;
  while (!done() && performance.now() < limit) {
    await new Promise((next) => setImmediate(next));
  }
}

export async function pass(ms: number): Promise<void> {
  let left = ms;
  while (left > 0) {
    const step = Math.min(left, 1_000);
    mock.timers.tick(step);
    left -= step;
    await settle();
  }
}

export async function scene(run: (page: FakePage, stored: FakeDisk) => Promise<void>): Promise<void> {
  mock.timers.enable({ apis: ["setTimeout", "setInterval", "Date"], now: START });
  const page = installPage();
  settledStorage(page.local);
  const stored = disk();
  try {
    await run(page, stored);
  } finally {
    blockModule("marketGuard", false);
    blockModule("runtime", false);
    mock.timers.reset();
  }
}

export function revokedEvent(kind: string, sha256: string): Record<string, unknown> {
  return { id: "42", manifest_id: "test.piege", class: kind, name: "Piège", reason: "Vole les jetons", revoked_at: 5, sha256: [sha256] };
}
