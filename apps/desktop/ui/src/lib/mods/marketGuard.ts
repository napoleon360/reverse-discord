import { get } from "svelte/store";
import { ApiError, getToken } from "../api";
import { onDispatch } from "../panels";
import { pushToast } from "../toasts";
import { syncMods } from "./marketplace";
import type { MarketClass, RevokedMod } from "./marketplace";
import { block, blockedFor, marketRegistry, rememberRevoked, storeSync } from "./marketRegistry";
import { MARKET_VIEW_KEY, SYNC_BACKOFF_MS, SYNC_STAMP_KEY, readStamp, revocationMatches, syncDelay, withoutOpen } from "./marketText";
import type { LocalItem } from "./marketText";

export const MOD_REVOKED = "MOD_REVOKED";
export const REVOKED_TOAST_MS = 30_000;

let armed = false;
let syncing: Promise<void> | null = null;
let deferred: ReturnType<typeof setTimeout> | null = null;
let deferredUrgent = false;
let started = false;
let lastSync = storedStamp();

function storedStamp(): number {
  try {
    return readStamp(sessionStorage.getItem(SYNC_STAMP_KEY), Date.now());
  } catch {
    return 0;
  }
}

function stamp(at: number): void {
  lastSync = at;
  try {
    sessionStorage.setItem(SYNC_STAMP_KEY, String(at));
  } catch {
    return;
  }
}

export function revocationReason(reason: string): string {
  return `Révoqué par l'administration de l'instance : ${reason}`;
}

async function localItems(kinds: ReadonlySet<MarketClass>): Promise<LocalItem[]> {
  const items: LocalItem[] = [];
  if (kinds.has("theme")) {
    const studio = await import("../themeStudio");
    await studio.loadStudio();
    for (const theme of get(studio.studio).themes) {
      if (theme.origin !== undefined) {
        items.push({
          kind: "theme",
          localId: theme.id,
          name: theme.name,
          manifestId: theme.origin.modId,
          sha256: theme.origin.sha256 ?? null,
          active: theme.enabled,
        });
      }
    }
  }
  if (kinds.has("soundpack")) {
    const packs = await import("./soundPacks");
    await packs.loadPacks();
    const state = get(packs.packState);
    for (const pack of state.packs) {
      const entry = state.stack.find((item) => item.id === pack.id);
      items.push({
        kind: "soundpack",
        localId: pack.id,
        name: pack.name,
        manifestId: pack.modId,
        sha256: pack.sha256,
        active: entry?.enabled ?? false,
      });
    }
  }
  if (kinds.has("plugin")) {
    const store = await import("../plugins/pluginStore");
    await store.loadPlugins(true);
    for (const plugin of store.storedPlugins()) {
      items.push({
        kind: "plugin",
        localId: plugin.id,
        name: plugin.name,
        manifestId: plugin.id,
        sha256: plugin.sha256,
        active: plugin.status !== "quarantined",
      });
    }
  }
  return items;
}

async function disable(item: LocalItem, reason: string): Promise<void> {
  if (item.kind === "theme") {
    const [studio, custom] = await Promise.all([import("../themeStudio"), import("../customTheme")]);
    await studio.saveThemes(custom.toggleTheme(get(studio.studio).themes, item.localId, false));
  } else if (item.kind === "soundpack") {
    const packs = await import("./soundPacks");
    await packs.togglePack(item.localId, false);
  } else {
    const [store, runtime] = await Promise.all([import("../plugins/pluginStore"), import("../plugins/runtime")]);
    await store.setStatus(item.localId, "quarantined", revocationReason(reason));
    await runtime.syncPlugins(true);
  }
}

export function closeStoredView(ids: readonly string[]): void {
  try {
    const next = withoutOpen(sessionStorage.getItem(MARKET_VIEW_KEY), ids);
    if (next !== null) {
      sessionStorage.setItem(MARKET_VIEW_KEY, next);
    }
  } catch {
    return;
  }
}

export async function enforce(revocations: readonly RevokedMod[]): Promise<number> {
  if (revocations.length === 0) {
    return 0;
  }
  closeStoredView(revocations.map((revoked) => revoked.id));
  rememberRevoked(revocations.flatMap((revoked) => revoked.sha256));
  const registry = get(marketRegistry);
  const installed = Object.values(registry.installed);
  const items = await localItems(new Set(revocations.map((revoked) => revoked.class)));
  let disabled = 0;
  for (const revoked of revocations) {
    for (const item of items.filter((candidate) => revocationMatches(candidate, revoked, installed))) {
      const known = blockedFor(get(marketRegistry), item.kind, item.localId) !== null;
      block(item.kind, item.localId, { modId: revoked.id, name: revoked.name, reason: revoked.reason, revokedAt: revoked.revoked_at });
      if (item.active || !known) {
        await disable(item, revoked.reason);
      }
      if (!known) {
        disabled += 1;
        pushToast(
          {
            title: "Mod révoqué par l'administration",
            body: `Désactivé sur cet appareil et mis en quarantaine. Motif : ${revoked.reason}`,
            tone: "info",
            action: null,
            plugin: { name: item.name, id: revoked.manifest_id },
          },
          REVOKED_TOAST_MS,
        );
      }
    }
  }
  return disabled;
}

export function syncNow(force = false): Promise<void> {
  if (getToken() === null || syncing !== null) {
    return syncing ?? Promise.resolve();
  }
  const urgent = force || !started;
  const wait = syncDelay(lastSync, Date.now(), urgent);
  if (wait > 0) {
    if (deferred !== null && (deferredUrgent || !urgent)) {
      return Promise.resolve();
    }
    if (deferred !== null) {
      clearTimeout(deferred);
    }
    deferredUrgent = urgent;
    deferred = setTimeout(() => {
      deferred = null;
      void syncNow(urgent);
    }, wait);
    return Promise.resolve();
  }
  syncing = (async () => {
    started = true;
    stamp(Date.now());
    const installed = Object.values(get(marketRegistry).installed);
    const reply = await syncMods(installed.map((entry) => ({ id: entry.modId, sha256: entry.sha256 }))).catch((failure: unknown) => {
      if (failure instanceof ApiError && failure.status === 429) {
        stamp(Date.now() + SYNC_BACKOFF_MS);
      }
      throw failure;
    });
    await enforce(reply.revoked);
    storeSync(reply.updates, reply.withdrawn, reply.elsewhere, Date.now());
  })()
    .catch(() => undefined)
    .finally(() => {
      syncing = null;
    });
  return syncing;
}

function onEvent(event: string, payload: Record<string, unknown>): void {
  if (event === MOD_REVOKED) {
    const revoked = payload as unknown as RevokedMod;
    if (typeof revoked.id === "string" && Array.isArray(revoked.sha256)) {
      void enforce([revoked]).catch(() => undefined);
    }
  } else if (event === "READY") {
    void syncNow();
  }
}

export function armMarketGuard(force = false): Promise<void> {
  if (!armed) {
    armed = true;
    onDispatch(onEvent);
  }
  return syncNow(force);
}
