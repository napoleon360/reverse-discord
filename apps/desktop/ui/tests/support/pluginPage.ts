import { mock } from "node:test";
import { get } from "svelte/store";
import { buildArchive, sha256Hex } from "../../src/lib/mods/modFormat.ts";
import type { Toast } from "../../src/lib/panels.ts";
import { FakeStorage, installPage } from "./dom.ts";
import type { FakeElement, FakePage } from "./dom.ts";
import { FakeDisk, closeTab, mountIndexedDb } from "./indexedDb.ts";
import type { TabLife } from "./indexedDb.ts";
import { START, Tab, settle, until, own, settledStorage } from "./modTab.ts";
import type { PluginStore, Runtime } from "./modTab.ts";
import { FakeLocks } from "./secretTab.ts";

export type Browser = "chrome" | "android" | "other";
export type Arrival = { navigation: "navigate" | "reload" | "back_forward"; discarded?: boolean; hidden?: boolean };
export type Mark = { window: string; id: string; seen: boolean; plugins: Record<string, string> };

export const RUN_KEY = own("rcord.plugins.run");
export const HOSTS_ID = "rcord-plugin-hosts";
const REAL_NAVIGATION = performance.getEntriesByType.bind(performance);

function define(name: string, value: unknown): void {
  Object.defineProperty(globalThis, name, { configurable: true, writable: true, value });
}

function restartClock(): void {
  const now = Date.now();
  mock.timers.reset();
  mock.timers.enable({ apis: ["setTimeout", "setInterval", "Date"], now });
}

export class Device {
  readonly disk = new FakeDisk();
  readonly local = new FakeStorage();
  browser: Browser = "chrome";
  granted: readonly string[] = [];
  locks: FakeLocks | null = new FakeLocks();

  constructor() {
    settledStorage(this.local);
  }

  async install(...ids: string[]): Promise<this> {
    const plugins: Record<string, unknown>[] = [];
    const archives: Record<string, unknown>[] = [];
    for (const [index, id] of ids.entries()) {
      const name = `${id.slice(id.indexOf(".") + 1, id.indexOf(".") + 2).toUpperCase()}${id.slice(id.indexOf(".") + 2)}`;
      const { bytes, sha256 } = await archiveOf(id, name, "1.0.0", this.granted);
      plugins.push({ id, name, version: "1.0.0", author: "Test", description: "", sha256, size: bytes.byteLength, source: "rcordmod", installedAt: index + 1, updatedAt: 1, permissions: this.granted, granted: this.granted, pending: [], status: "active", reason: null });
      archives.push({ id, bytes });
    }
    this.disk.seed(own("rcord-plugins"), 1, { plugins: { keyPath: "id", rows: plugins }, archives: { keyPath: "id", rows: archives } });
    return this;
  }

  status(): Record<string, [string, string | null]> {
    return Object.fromEntries(this.disk.rows(own("rcord-plugins"), "plugins").map((row) => [row.id as string, [row.status as string, row.reason as string | null]]));
  }

  newTab(): BrowserTab {
    return new BrowserTab(this);
  }
}

export async function archiveOf(id: string, name: string, version: string, permissions: readonly string[] = []): Promise<{ bytes: ArrayBuffer; sha256: string }> {
  const code = new TextEncoder().encode("rcord.version;");
  const archive = await buildArchive({ id, name, version, author: "Test", description: "Essai", class: "plugin", permissions: [...permissions], main: "main.js" }, [{ path: "main.js", bytes: code }]);
  return { bytes: archive.slice().buffer as ArrayBuffer, sha256: await sha256Hex(archive) };
}

export class BrowserTab {
  readonly device: Device;
  session = new FakeStorage();
  name = "";

  constructor(device: Device) {
    this.device = device;
  }

  copy(name = ""): BrowserTab {
    const made = new BrowserTab(this.device);
    for (const [key, value] of this.session.values) {
      made.session.values.set(key, value);
    }
    made.name = name;
    return made;
  }

  async visit(arrival: Arrival, recorded = true): Promise<PluginPage> {
    await settle();
    const page = new PluginPage(this, arrival);
    await page.open(recorded);
    return page;
  }
}

export class PluginPage {
  readonly tab: BrowserTab;
  readonly device: Device;
  readonly arrival: Arrival;
  readonly life: TabLife = { closed: false };
  readonly page: FakePage;
  readonly shown: Toast[] = [];
  modules!: Tab;
  runtime!: Runtime;
  store!: PluginStore;

  constructor(tab: BrowserTab, arrival: Arrival) {
    this.tab = tab;
    this.device = tab.device;
    this.arrival = arrival;
    this.page = installPage();
    this.page.local = this.device.local;
    this.page.session = tab.session;
    this.page.window.name = tab.name;
    this.page.document.visibilityState = arrival.hidden === true ? "hidden" : "visible";
    if (this.device.browser !== "other") {
      this.page.document.wasDiscarded = arrival.discarded === true;
    }
    this.front();
  }

  front(): void {
    define("window", this.page.window);
    define("document", this.page.document);
    define("localStorage", this.page.local);
    define("sessionStorage", this.page.session);
    define("navigator", {
      ...(this.device.locks === null ? {} : { locks: this.device.locks.forTab(this.life) }),
      ...(this.device.browser === "other" ? {} : { userAgentData: { platform: this.device.browser === "android" ? "Android" : "Windows" } }),
    });
    define("performance", new Proxy(performance, { get: (target, key) => (key === "getEntriesByType" ? (type: string) => (type === "navigation" ? [{ type: this.arrival.navigation }] : REAL_NAVIGATION(type)) : Reflect.get(target, key, target)) }));
    mountIndexedDb(this.device.disk, this.life);
    this.modules?.listen();
  }

  async open(recorded: boolean): Promise<void> {
    this.modules = await new Tab(this.page).open();
    this.modules.listen();
    this.modules.panels.toasts.subscribe((list) => {
      this.shown.push(...list.filter((toast) => !this.shown.some((seen) => seen.id === toast.id)));
    });
    this.runtime = await this.modules.load<Runtime>("plugins/runtime");
    this.store = await this.modules.load<PluginStore>("plugins/pluginStore");
    this.runtime.bootPlugins();
    this.modules.signIn();
    this.modules.panels.relayDispatch("READY", {});
    await until(() => this.modules.view().verified && get(this.store.pluginsState).loaded);
    await (recorded ? this.steady() : this.runtime.syncPlugins(true).then(settle));
  }

  async steady(): Promise<void> {
    await this.runtime.syncPlugins(true);
    await until(() => Object.entries(this.device.status()).every(([id, [status]]) => (status === "active") === this.frames().includes(id)));
    await settle();
  }

  hosts(): FakeElement[] {
    return this.page.document.documentElement.byId(HOSTS_ID)?.children ?? [];
  }

  frames(): string[] {
    return this.hosts().map((frame) => frame.dataset.pluginId);
  }

  mark(): Mark | null {
    return JSON.parse(this.page.session.getItem(RUN_KEY) ?? "null") as Mark | null;
  }

  frame(id: string): { say: (kind: string) => void } {
    const frame = this.hosts().find((node) => node.dataset.pluginId === id) as FakeElement;
    frame.dispatchEvent(new Event("load"));
    const first = frame.contentWindow?.posted[0] ?? "";
    const token = first.slice(0, first.indexOf("i"));
    return { say: (kind) => void this.page.window.dispatchEvent(Object.assign(new Event("message"), { data: `${token}${kind}`, origin: "null", source: frame.contentWindow })) };
  }

  answers(id: string): unknown[] {
    const frame = this.hosts().find((node) => node.dataset.pluginId === id) as FakeElement;
    return (frame.contentWindow?.posted ?? []).flatMap((sent) => (sent.includes('"type":"response"') ? [JSON.parse(sent.slice(sent.indexOf("{")))] : []));
  }

  hide(hidden: boolean): void {
    this.page.document.visibilityState = hidden ? "hidden" : "visible";
    this.page.document.dispatchEvent(new Event("visibilitychange"));
  }

  event(name: string, persisted = false): void {
    this.page.window.dispatchEvent(Object.assign(new Event(name), { persisted }));
  }

  crash(name = this.page.window.name): void {
    this.tab.name = name;
    this.device.locks?.close(this.life);
    closeTab(this.device.disk, this.life);
    restartClock();
  }

  depart(persisted = false): string {
    this.event("beforeunload");
    const seenByTheNextPage = this.page.window.name;
    this.event("pagehide", persisted);
    return seenByTheNextPage;
  }

  leave(): void {
    this.crash(this.depart());
  }

  async held(): Promise<string[]> {
    const { held } = await (this.device.locks as FakeLocks).forTab(this.life).query();
    return held.map((lock) => lock.name);
  }
}

export async function onDevice(ids: string[], run: (device: Device) => Promise<void>, browser: Browser = "chrome", granted: readonly string[] = []): Promise<void> {
  const performanceBefore = performance;
  mock.timers.enable({ apis: ["setTimeout", "setInterval", "Date"], now: START });
  try {
    const device = new Device();
    device.granted = granted;
    device.browser = browser;
    await device.install(...ids);
    await run(device);
  } finally {
    define("performance", performanceBefore);
    mock.timers.reset();
  }
}
