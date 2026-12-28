import { get } from "svelte/store";
import { ApiError, isId } from "../api";
import { pushToast } from "../toasts";
import { fetchRevocations, syncMods } from "./marketplace";
import type { MarketClass, RevokedMod, SyncReply } from "./marketplace";
import { block, blockKey, blockedFor, marketRegistry, passRevocations, rememberRevoked, revocationCursor, storeSync, validSha } from "./marketRegistry";
import { ownName } from "../look";
import { MARKET_VIEW_KEY, revocationMatches, revocationReason, withoutOpen } from "./marketText";
import type { LocalItem } from "./marketText";

export const REVOKED_TOAST_MS = 30_000;
export const PAGES_PER_PASS = 30;

const NO_MARKETPLACE: SyncReply = { revoked: [], updates: [], withdrawn: [], elsewhere: [] };

async function localItems(kind: MarketClass): Promise<LocalItem[]> {
  if (kind === "theme") {
    const studio = await import("../themeStudio");
    return (await studio.storedThemes()).flatMap((theme) =>
      theme.origin === undefined
        ? []
        : [{ kind, localId: theme.id, name: theme.name, manifestId: theme.origin.modId, sha256: theme.origin.sha256 ?? null, active: theme.enabled }],
    );
  }
  if (kind === "soundpack") {
    const packs = await import("./soundPacks");
    await packs.loadPacks(true);
    const state = get(packs.packState);
    if (state.error !== null) {
      throw new Error(state.error);
    }
    return state.packs.map((pack) => ({
      kind,
      localId: pack.id,
      name: pack.name,
      manifestId: pack.modId,
      sha256: pack.sha256,
      active: state.stack.find((item) => item.id === pack.id)?.enabled ?? false,
    }));
  }
  const store = await import("../plugins/pluginStore");
  await store.loadPlugins(true);
  const failure = get(store.pluginsState).error;
  if (failure !== null) {
    throw new Error(failure);
  }
  return store.storedPlugins().map((plugin) => ({
    kind,
    localId: plugin.id,
    name: plugin.name,
    manifestId: plugin.id,
    sha256: plugin.sha256,
    active: plugin.status !== "quarantined",
  }));
}

async function disable(item: LocalItem, reason: string): Promise<void> {
  if (item.kind === "theme") {
    const [studio, custom] = await Promise.all([import("../themeStudio"), import("../customTheme")]);
    await studio.changeThemes((themes) => custom.toggleTheme(themes, item.localId, false));
  } else if (item.kind === "soundpack") {
    const packs = await import("./soundPacks");
    await packs.togglePack(item.localId, false);
  } else {
    const store = await import("../plugins/pluginStore");
    await store.setStatus(item.localId, "quarantined", revocationReason(reason));
    const runtime = await import("../plugins/runtime");
    await runtime.syncPlugins(true);
  }
}

export function closeStoredView(ids: readonly string[]): void {
  try {
    const next = withoutOpen(sessionStorage.getItem(ownName(MARKET_VIEW_KEY)), ids);
    if (next !== null) {
      sessionStorage.setItem(ownName(MARKET_VIEW_KEY), next);
    }
  } catch {
    return;
  }
}

const unannounced = new Set<string>();

function blockInstalled(revocations: readonly RevokedMod[]): void {
  for (const revoked of revocations) {
    for (const entry of Object.values(get(marketRegistry).installed)) {
      if (entry.modId !== revoked.id || entry.kind !== revoked.class) {
        continue;
      }
      if ((blockedFor(get(marketRegistry), entry.kind, entry.localId)?.modId ?? "") === "") {
        unannounced.add(blockKey(entry.kind, entry.localId));
        block(entry.kind, entry.localId, { modId: revoked.id, name: revoked.name, reason: revoked.reason, revokedAt: revoked.revoked_at });
      }
    }
  }
}

async function enforceKind(kind: MarketClass, revocations: readonly RevokedMod[]): Promise<number> {
  const installed = Object.values(get(marketRegistry).installed);
  const items = await localItems(kind);
  const held: { item: LocalItem; reason: string }[] = [];
  let disabled = 0;
  for (const revoked of revocations) {
    for (const item of items.filter((candidate) => revocationMatches(candidate, revoked, installed))) {
      const known = !unannounced.delete(blockKey(item.kind, item.localId)) && (blockedFor(get(marketRegistry), item.kind, item.localId)?.modId ?? "") !== "";
      block(item.kind, item.localId, { modId: revoked.id, name: revoked.name, reason: revoked.reason, revokedAt: revoked.revoked_at });
      if (item.active || !known) {
        held.push({ item, reason: revoked.reason });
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
  const failures: unknown[] = [];
  for (const { item, reason } of held) {
    await disable(item, reason).catch((failure: unknown) => failures.push(failure));
  }
  if (failures.length > 0) {
    throw failures[0];
  }
  return disabled;
}

export async function enforce(revocations: readonly RevokedMod[]): Promise<number> {
  if (revocations.length === 0) {
    return 0;
  }
  closeStoredView(revocations.map((revoked) => revoked.id));
  rememberRevoked(revocations.flatMap((revoked) => revoked.sha256));
  blockInstalled(revocations);
  let disabled = 0;
  const failures: unknown[] = [];
  for (const kind of new Set(revocations.map((revoked) => revoked.class))) {
    try {
      disabled += await enforceKind(kind, revocations.filter((revoked) => revoked.class === kind));
    } catch (failure) {
      failures.push(failure);
    }
  }
  if (failures.length > 0) {
    throw failures[0];
  }
  return disabled;
}

async function walk(who: string, head: string | undefined, still: () => boolean, apply: (page: readonly RevokedMod[]) => Promise<boolean>): Promise<boolean> {
  let cursor = revocationCursor(who);
  if (head === undefined || head === cursor) {
    return still();
  }
  for (let page = 0; page < PAGES_PER_PASS; page += 1) {
    const reply = await fetchRevocations(cursor);
    const applied = await apply(reply.revoked);
    if (!still()) {
      return false;
    }
    if (reply.cursor === null || (reply.more && reply.cursor === cursor)) {
      throw new Error("revocation walk");
    }
    cursor = reply.cursor;
    if (applied) {
      passRevocations(who, cursor);
    }
    if (!reply.more) {
      return true;
    }
  }
  return false;
}

export async function syncRevocations(who: string, still: () => boolean): Promise<boolean> {
  const installed = Object.values(get(marketRegistry).installed).filter((entry) => isId(entry.modId) && validSha(entry.sha256));
  const reply = await syncMods(installed.map((entry) => ({ id: entry.modId, sha256: entry.sha256 }))).catch((failure: unknown) => {
    if (failure instanceof ApiError && failure.status === 404) {
      return NO_MARKETPLACE;
    }
    throw failure;
  });
  const failures: unknown[] = [];
  const apply = async (page: readonly RevokedMod[]): Promise<boolean> => {
    await enforce(page).catch((failure: unknown) => failures.push(failure));
    return failures.length === 0;
  };
  await apply(reply.revoked);
  const whole = await walk(who, reply.revocations_head, still, apply);
  if (failures.length > 0) {
    throw failures[0];
  }
  if (still()) {
    storeSync(reply.updates, reply.withdrawn, reply.elsewhere, Date.now());
  }
  return whole;
}
