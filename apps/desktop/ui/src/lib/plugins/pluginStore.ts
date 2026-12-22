import { get, writable, type Readable } from "svelte/store";
import { PLUGINS_FLAG_KEY } from "../cssBoot";
import { KV_PREFIX } from "./bridge";
import type { GrantState, PluginStatus } from "./permissions";

export { PLUGINS_FLAG_KEY };
export const PLUGINS_REVISION_KEY = "rcord.plugins.revision";
export const PLUGINS_MAX = 16;
export const PLUGINS_BYTES_MAX = 64 * 1024 * 1024;
export const PLUGIN_GONE = "Ce plugin n'est plus installé.";

export type PluginSource = "rcordmod" | "js";

export type PluginMeta = GrantState & {
  id: string;
  name: string;
  version: string;
  author: string;
  description: string;
  sha256: string;
  size: number;
  source: PluginSource;
  installedAt: number;
  updatedAt: number;
};

export type PluginsState = { loaded: boolean; error: string | null; plugins: PluginMeta[] };

export type GrantChange = Partial<Pick<PluginMeta, "granted" | "pending" | "status" | "reason">>;

const DB_NAME = "rcord-plugins";
const DB_VERSION = 1;
const PLUGINS = "plugins";
const ARCHIVES = "archives";
const OFFLINE_STORE = "La base locale des plugins est inaccessible (navigation privée ou stockage plein).";

const state = writable<PluginsState>({ loaded: false, error: null, plugins: [] });

export const pluginsState: Readable<PluginsState> = { subscribe: state.subscribe };

let loadedRevision: string | null = null;
let loading: Promise<void> | null = null;

export function readKey(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

export function writeKey(key: string, value: string | null): boolean {
  try {
    if (value === null) {
      localStorage.removeItem(key);
    } else {
      localStorage.setItem(key, value);
    }
    return true;
  } catch {
    return false;
  }
}

function openDb(): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    const request = indexedDB.open(DB_NAME, DB_VERSION);
    request.onupgradeneeded = () => {
      const db = request.result;
      for (const name of [PLUGINS, ARCHIVES]) {
        if (!db.objectStoreNames.contains(name)) {
          db.createObjectStore(name, { keyPath: "id" });
        }
      }
    };
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error ?? new Error(OFFLINE_STORE));
    request.onblocked = () => reject(new Error(OFFLINE_STORE));
  });
}

function requestOf<T>(request: IDBRequest): Promise<T> {
  return new Promise((resolve, reject) => {
    request.onsuccess = () => resolve(request.result as T);
    request.onerror = () => reject(request.error ?? new Error(OFFLINE_STORE));
  });
}

async function withStores<T>(mode: IDBTransactionMode, run: (plugins: IDBObjectStore, archives: IDBObjectStore) => Promise<T> | T): Promise<T> {
  const db = await openDb();
  try {
    const transaction = db.transaction([PLUGINS, ARCHIVES], mode);
    const done = new Promise<void>((resolve, reject) => {
      transaction.oncomplete = () => resolve();
      transaction.onerror = () => reject(transaction.error ?? new Error(OFFLINE_STORE));
      transaction.onabort = () => reject(transaction.error ?? new Error(OFFLINE_STORE));
    });
    done.catch(() => undefined);
    const result = await run(transaction.objectStore(PLUGINS), transaction.objectStore(ARCHIVES));
    await done;
    return result;
  } finally {
    db.close();
  }
}

function ordered(plugins: PluginMeta[]): PluginMeta[] {
  return [...plugins].sort((left, right) => left.installedAt - right.installedAt || (left.id < right.id ? -1 : 1));
}

export function loadPlugins(force = false): Promise<void> {
  const revision = readKey(PLUGINS_REVISION_KEY);
  if (!force && get(state).loaded && revision === loadedRevision) {
    return Promise.resolve();
  }
  loading ??= withStores("readonly", (plugins) => requestOf<PluginMeta[]>(plugins.getAll()))
    .then((plugins) => {
      loadedRevision = revision;
      state.set({ loaded: true, error: null, plugins: ordered(plugins) });
    })
    .catch(() => {
      state.update((value) => ({ ...value, loaded: true, error: OFFLINE_STORE }));
    })
    .finally(() => {
      loading = null;
    });
  return loading;
}

async function shelfIn(store: IDBObjectStore, id: string): Promise<{ held: PluginMeta | undefined; others: PluginMeta[] }> {
  const plugins = await requestOf<PluginMeta[]>(store.getAll());
  return { held: plugins.find((plugin) => plugin.id === id), others: plugins.filter((plugin) => plugin.id !== id) };
}

function publish(plugins: PluginMeta[]): void {
  const sorted = ordered(plugins);
  writeKey(PLUGINS_FLAG_KEY, sorted.some((plugin) => plugin.status === "active") ? "1" : null);
  const revision = `${Date.now()}-${crypto.getRandomValues(new Uint32Array(1))[0].toString(36)}`;
  writeKey(PLUGINS_REVISION_KEY, revision);
  loadedRevision = revision;
  state.set({ loaded: true, error: null, plugins: sorted });
}

export async function readArchive(id: string): Promise<Uint8Array | null> {
  const record = await withStores("readonly", (_, archives) => requestOf<{ bytes?: ArrayBuffer } | undefined>(archives.get(id)));
  return record?.bytes === undefined ? null : new Uint8Array(record.bytes);
}

export function capacityIssue(plugins: readonly PluginMeta[], incoming: { id: string; size: number }): string | null {
  const others = plugins.filter((plugin) => plugin.id !== incoming.id);
  if (others.length >= PLUGINS_MAX) {
    return `${PLUGINS_MAX} plugins au plus : supprimez-en un avant d'en importer un autre.`;
  }
  if (others.reduce((sum, plugin) => sum + plugin.size, 0) + incoming.size > PLUGINS_BYTES_MAX) {
    return "Les plugins installés dépasseraient 64 Mo : supprimez-en un avant d'en importer un autre.";
  }
  return null;
}

export async function savePlugin(meta: PluginMeta, archive: Uint8Array | null, replan?: (held: PluginMeta) => GrantState): Promise<void> {
  const kept = await withStores("readwrite", async (plugins, archives) => {
    const { held, others } = await shelfIn(plugins, meta.id);
    const next: PluginMeta = replan === undefined || held === undefined ? meta : { ...meta, ...replan(held), installedAt: held.installedAt };
    plugins.put(next);
    if (archive !== null) {
      archives.put({ id: meta.id, bytes: archive.slice().buffer });
    }
    return [...others, next];
  });
  publish(kept);
}

export async function patchPlugin(id: string, change: GrantChange | ((held: PluginMeta) => GrantChange)): Promise<PluginMeta | null> {
  await loadPlugins();
  const { next, others } = await withStores("readwrite", async (plugins) => {
    const { held, others } = await shelfIn(plugins, id);
    if (held === undefined) {
      return { next: null, others };
    }
    const next: PluginMeta = { ...held, ...(typeof change === "function" ? change(held) : change), updatedAt: Date.now() };
    plugins.put(next);
    return { next, others };
  });
  publish(next === null ? others : [...others, next]);
  return next;
}

export async function setStatus(id: string, status: PluginStatus, reason: string | null): Promise<PluginMeta | null> {
  return patchPlugin(id, { status, reason });
}

export async function deletePlugin(id: string): Promise<void> {
  const kept = await withStores("readwrite", async (plugins, archives) => {
    const { others } = await shelfIn(plugins, id);
    plugins.delete(id);
    archives.delete(id);
    return others;
  });
  writeKey(`${KV_PREFIX}${id}`, null);
  publish(kept);
}

export function storedPlugins(): PluginMeta[] {
  return get(state).plugins;
}
