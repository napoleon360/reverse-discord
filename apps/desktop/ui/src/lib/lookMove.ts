import { ACTIVE_KEY } from "./accountVault";
import { LOOKS_KEY, lookOpen, lookOwner, openLook, ownName, recall, remember, shutLook, wearLook } from "./look";
import type { LookKey } from "./look";
import { dropClears, keepErasures, lookMoved, movedMark, oweClear, oweErasure, owedClears, owedErasures } from "./lookDebt";
import { CLEAR_KEEPS, lookClears } from "./lookCleared";
import { OWN_DATABASES, STORE_WAIT_MS, SlowStore, namesIn, openNamed, openShaped } from "./ownDatabase";
import type { OwnDatabase, StoreShape } from "./ownDatabase";
import { dismissToast, pushToast } from "./toasts";

const JOURNAL = "rcord-looks";
const PAGES = "journal";
const HEIR = "heir";
const NOBODY = "";
const LOCK = "rcord-looks";
const MARKET_KEY = "rcord.market.v1";
const INSTALLED_KEY = "rcord.market.installed";
const CHECKS_KEY = "rcord.market.checks";
const VOLUMES_KEY = "rcord.userVolumes";
const VOLUMES_OWNER_KEY = "rcord.userVolumes.owner";
const OUTBOX_KEY = "rcord.outbox";
const ACCOUNT_KEYS = ["rcord.place", `${VOLUMES_KEY}.synced`, "rcord.inbox.seen", "rcord.transfers.v1:", "rcord.sealed.v1:", "rcord.secretDms.v1:", "rcord.recentCommands.v1:"] as const;
const KV_PREFIX = "mod_kv:";
const SETTLE_WAIT_MS = 4_000;
const TOLD_MS = 30_000;

export const SYNCED_KEYS: readonly LookKey[] = ["rcord.appearance", "rcord.avatarMotion", "rcord.appIcon", "rcord.typingIndicator"];

export const KEPT_KEYS: readonly LookKey[] = [
  ...SYNCED_KEYS,
  "rcord.display",
  "rcord.profileLook",
  "rcord.customCss.compiled",
  "rcord.customCss.version",
  "rcord.customCss.wallpaper",
  "rcord.customCss.guided",
  "rcord.customCss.mods",
  "rcord.customCss.revision",
  "rcord.mods.soundPacks",
  "rcord.mods.revision",
  "rcord.plugins.on",
  "rcord.plugins.revision",
  "rcord.cameraBackdrop",
  "rcord.chess.prefs",
  "rcord.poker.prefs",
];

export const TAB_KEYS: readonly LookKey[] = ["rcord.plugins.run", "rcord.market.view"];

type Heir = { id: typeof HEIR; owner: string; keys: Record<string, string>; done: boolean };

function storedNames(): string[] {
  try {
    return namesIn(localStorage);
  } catch {
    return [];
  }
}

function within<T>(work: Promise<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => reject(new SlowStore(JOURNAL)), STORE_WAIT_MS);
    work.then(resolve, reject).finally(() => clearTimeout(timer));
  });
}

function answer<T>(request: IDBRequest<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error ?? new Error(JOURNAL));
  });
}

function transact<T>(db: IDBDatabase, store: string, mode: IDBTransactionMode, act: (store: IDBObjectStore) => Promise<T>): Promise<T> {
  const transaction = db.transaction(store, mode, { durability: "strict" });
  const ended = new Promise<void>((resolve, reject) => {
    transaction.oncomplete = () => resolve();
    transaction.onabort = () => reject(transaction.error ?? new Error(JOURNAL));
  });
  return within(Promise.all([act(transaction.objectStore(store)), ended]).then(([value]) => value));
}

async function sameValue(left: unknown, right: unknown): Promise<boolean> {
  if (left instanceof Blob && right instanceof Blob) {
    return left.size === right.size && left.type === right.type && sameValue(await left.arrayBuffer(), await right.arrayBuffer());
  }
  if (left instanceof ArrayBuffer && right instanceof ArrayBuffer) {
    return sameValue(new Uint8Array(left), new Uint8Array(right));
  }
  if (ArrayBuffer.isView(left) && ArrayBuffer.isView(right)) {
    const a = new Uint8Array(left.buffer, left.byteOffset, left.byteLength);
    const b = new Uint8Array(right.buffer, right.byteOffset, right.byteLength);
    return a.length === b.length && a.every((byte, index) => byte === b[index]);
  }
  if (left === null || right === null || typeof left !== "object" || typeof right !== "object") {
    return Object.is(left, right);
  }
  const mine = Object.entries(left);
  const theirs = right as Record<string, unknown>;
  if (left.constructor !== right.constructor || mine.length !== Object.keys(right).length) {
    return false;
  }
  for (const [key, value] of mine) {
    if (!(key in right) || !(await sameValue(value, theirs[key]))) {
      return false;
    }
  }
  return true;
}

function sketch(value: unknown): string {
  return JSON.stringify(value, (_, part: unknown) => {
    if (part instanceof Blob) {
      return [part.size, part.type];
    }
    return part instanceof ArrayBuffer || ArrayBuffer.isView(part) ? part.byteLength : part;
  });
}

function removeDatabase(name: string): Promise<boolean> {
  return new Promise((resolve) => {
    const timer = setTimeout(() => resolve(false), STORE_WAIT_MS);
    const settle = (gone: boolean): void => {
      clearTimeout(timer);
      resolve(gone);
    };
    try {
      const request = indexedDB.deleteDatabase(name);
      request.onsuccess = () => settle(true);
      request.onerror = () => settle(false);
    } catch {
      settle(false);
    }
  });
}

async function openFormer(name: OwnDatabase): Promise<IDBDatabase | null> {
  if (typeof indexedDB.databases === "function") {
    const known = await within(indexedDB.databases());
    if (!known.some((entry) => entry.name === name)) {
      return null;
    }
  }
  let missing = false;
  try {
    return await openNamed(name, undefined, (request) => {
      missing = true;
      request.transaction?.abort();
    });
  } catch (failure) {
    if (missing) {
      return null;
    }
    throw failure;
  }
}

async function moveRow(from: IDBDatabase, to: IDBDatabase, store: string, key: IDBValidKey): Promise<void> {
  const value: unknown = await transact(from, store, "readonly", (rows) => answer(rows.get(key)));
  if (value === undefined) {
    return;
  }
  await transact(to, store, "readwrite", async (rows) => {
    if ((await answer(rows.get(key))) === undefined) {
      await answer(rows.keyPath === null ? rows.put(value, key) : rows.put(value));
    }
  });
  const kept: unknown = await transact(to, store, "readonly", (rows) => answer(rows.get(key)));
  if (kept === undefined) {
    throw new Error(JOURNAL);
  }
  if (!(await sameValue(value, kept))) {
    return;
  }
  const mark = sketch(value);
  await transact(from, store, "readwrite", async (rows) => {
    if (sketch(await answer(rows.get(key))) === mark) {
      await answer(rows.delete(key));
    }
  });
}

async function moveDatabase(name: OwnDatabase, owner: string): Promise<void> {
  const from = await openFormer(name);
  if (from === null) {
    return;
  }
  let left = 0;
  try {
    const stores = Array.from(from.objectStoreNames);
    const shape: StoreShape = stores.map((store) => {
      const { keyPath } = from.transaction(store).objectStore(store);
      return [store, typeof keyPath === "string" ? keyPath : null];
    });
    const to = await openShaped(ownName(name, owner), shape);
    try {
      for (const store of stores) {
        for (const key of await transact(from, store, "readonly", (rows) => answer(rows.getAllKeys()))) {
          await moveRow(from, to, store, key);
        }
        left += (await transact(from, store, "readonly", (rows) => answer(rows.getAllKeys()))).length;
      }
    } finally {
      to.close();
    }
  } finally {
    from.close();
  }
  if (left === 0) {
    void removeDatabase(name);
  }
}

function installedPart(raw: string | null): string | null {
  try {
    const { installed } = JSON.parse(raw ?? "{}") as { installed?: object };
    return installed === undefined || installed === null || Object.keys(installed).length === 0 ? null : JSON.stringify({ installed });
  } catch {
    return null;
  }
}

function withoutInstalled(raw: string): string {
  const { installed: _moved, ...shared } = JSON.parse(raw) as Record<string, unknown>;
  return JSON.stringify(shared);
}

function snapshot(recent: boolean): Record<string, string> {
  const keys: Record<string, string> = {};
  for (const key of storedNames()) {
    const value = recall(key);
    if (value !== null && (key.startsWith(KV_PREFIX) ? !key.includes("@") : (KEPT_KEYS as readonly string[]).includes(key)) && (recent || !(SYNCED_KEYS as readonly string[]).includes(key))) {
      keys[key] = value;
    }
  }
  const installed = installedPart(recall(MARKET_KEY));
  if (installed !== null) {
    keys[INSTALLED_KEY] = installed;
  }
  return keys;
}

function dropInstalled(): void {
  const market = recall(MARKET_KEY);
  if (market !== null && installedPart(market) !== null) {
    remember(MARKET_KEY, withoutInstalled(market));
  }
}

function dropFormerKeys(kept: readonly string[] = []): void {
  Object.keys(snapshot(true))
    .filter((key) => !kept.includes(key))
    .forEach((key) => remember(key, null));
  dropInstalled();
}

function moveKeys({ owner, keys, done }: Heir, journaled: boolean): void {
  const installed = installedPart(recall(MARKET_KEY));
  for (const [key, value] of Object.entries(keys)) {
    const own = ownName(key, owner);
    const former = recall(key);
    if (done && (key === INSTALLED_KEY ? installed : former) === null) {
      continue;
    }
    const place = (): boolean => remember(own, value) && recall(own) === value;
    if (recall(own) === null && !place()) {
      if (journaled) {
        remember(key, null);
      }
      if (!journaled || !place()) {
        remember(own, null);
        remember(key, former);
        throw new Error(key);
      }
    }
    if (recall(key) === value) {
      remember(key, null);
    }
  }
  if (installed === keys[INSTALLED_KEY]) {
    dropInstalled();
  }
  SYNCED_KEYS.forEach((key) => remember(key, null));
}

function moveTab(owner: string): void {
  try {
    for (const key of TAB_KEYS) {
      const value = sessionStorage.getItem(key);
      if (value !== null) {
        sessionStorage.setItem(ownName(key, owner), value);
        sessionStorage.removeItem(key);
      }
    }
  } catch {
    return;
  }
}

function openJournal(): Promise<IDBDatabase> {
  return openShaped(JOURNAL, [[PAGES, "id"]]);
}

async function heirOf(owner: string, recent: boolean): Promise<Heir> {
  const db = await openJournal();
  try {
    await transact(db, PAGES, "readwrite", async (rows) => {
      if ((await answer(rows.get(HEIR))) === undefined) {
        const marked = recall(LOOKS_KEY);
        await answer(rows.put({ id: HEIR, owner: marked ?? owner, keys: snapshot(recent || marked !== null), done: false } satisfies Heir));
      }
    });
    return (await transact(db, PAGES, "readonly", (rows) => answer(rows.get(HEIR)))) as Heir;
  } finally {
    db.close();
  }
}

async function closeJournal(heir: Heir): Promise<void> {
  const db = await openJournal();
  try {
    await transact(db, PAGES, "readwrite", (rows) => answer(rows.put({ ...heir, done: true } satisfies Heir)));
  } finally {
    db.close();
  }
}

async function nothingFormer(): Promise<boolean> {
  if (recall(LOOKS_KEY) !== null || Object.keys(snapshot(true)).length > 0 || typeof indexedDB.databases !== "function") {
    return false;
  }
  const known = (await within(indexedDB.databases())).map((entry) => entry.name);
  return ![JOURNAL, ...OWN_DATABASES].some((name) => known.includes(name));
}

function storeForbidden(failure: unknown): boolean {
  return failure instanceof Error && ["InvalidStateError", "SecurityError", "ReferenceError"].includes(failure.name);
}

async function moveLook(owner: string, recent: boolean): Promise<void> {
  if (!lookMoved()) {
    let heir: Heir | null;
    try {
      heir = (await nothingFormer()) ? null : await heirOf(owner, recent);
    } catch (failure) {
      if (!storeForbidden(failure)) {
        throw failure;
      }
      const marked = recall(LOOKS_KEY) ?? owner;
      remember(LOOKS_KEY, marked);
      if (marked === owner) {
        moveKeys({ id: HEIR, owner, keys: snapshot(recent), done: false }, false);
      }
      openLook(owner);
      return;
    }
    if (heir !== null) {
      if (!heir.done && heir.owner !== owner) {
        openLook(owner);
        return;
      }
      if (!heir.done) {
        remember(LOOKS_KEY, owner);
        moveKeys(heir, true);
        moveTab(owner);
        for (const name of OWN_DATABASES) {
          await moveDatabase(name, owner);
        }
        await closeJournal(heir);
      } else if (heir.owner === NOBODY) {
        dropFormerKeys();
      } else {
        moveKeys(heir, true);
      }
    }
  }
  remember(LOOKS_KEY, movedMark());
  openLook(owner);
}

function withoutAccount(raw: string | null, id: string): string | null {
  if (raw === null) {
    return null;
  }
  try {
    const held = JSON.parse(raw) as unknown;
    if (typeof held !== "object" || held === null || Array.isArray(held)) {
      return raw;
    }
    const kept = Object.entries(held).filter(([name]) => !name.endsWith(`|${id}`));
    return kept.length === 0 ? null : JSON.stringify(Object.fromEntries(kept));
  } catch {
    return raw;
  }
}

function withoutCursor(raw: string | null, id: string): string | null {
  try {
    const held = JSON.parse(raw ?? "null") as { cursors?: unknown } | null;
    if (typeof held?.cursors !== "object" || held.cursors === null) {
      return raw;
    }
    const cursors = withoutAccount(JSON.stringify(held.cursors), id);
    return JSON.stringify({ ...held, cursors: cursors === null ? {} : (JSON.parse(cursors) as unknown) });
  } catch {
    return raw;
  }
}

function eraseTraces(id: string): void {
  for (const key of ACCOUNT_KEYS) {
    remember(`${key.replace(/:$/, "")}:${id}`, null);
  }
  remember(`rcord.drafts.${id}`, null);
  for (const key of storedNames().filter((name) => name.startsWith(`${OUTBOX_KEY}:`) && name.endsWith(`:${id}`))) {
    remember(key, null);
  }
  if (recall(VOLUMES_OWNER_KEY) === id) {
    remember(VOLUMES_OWNER_KEY, null);
    remember(VOLUMES_KEY, null);
  }
  for (const [key, without] of [
    [CHECKS_KEY, withoutAccount],
    [MARKET_KEY, withoutCursor],
  ] as const) {
    const raw = recall(key);
    const kept = without(raw, id);
    if (kept !== raw) {
      remember(key, kept);
    }
  }
}

function dropOwn(owner: string, kept: readonly string[]): boolean {
  const tail = `@${owner}`;
  const leaves = (name: string): boolean => name.endsWith(tail) && !kept.includes(name.slice(0, -tail.length));
  storedNames()
    .filter(leaves)
    .forEach((key) => remember(key, null));
  try {
    namesIn(sessionStorage)
      .filter(leaves)
      .forEach((name) => sessionStorage.removeItem(name));
  } catch {
    return false;
  }
  return !storedNames().some(leaves);
}

async function erase(owner: string, kept: readonly string[] = []): Promise<boolean> {
  const whole = kept.length === 0;
  if (whole) {
    eraseTraces(owner.slice(owner.lastIndexOf("|") + 1));
  }
  if (!dropOwn(owner, kept)) {
    return false;
  }
  if (typeof indexedDB === "undefined") {
    return true;
  }
  const targets = OWN_DATABASES.map((name) => ownName(name, owner));
  const db = await openJournal().catch(() => null);
  if (db !== null) {
    try {
      const heir = (await transact(db, PAGES, "readonly", (rows) => answer(rows.get(HEIR)))) as Heir | undefined;
      if (heir?.owner === owner) {
        dropFormerKeys(kept);
        targets.push(...OWN_DATABASES);
        const left: Heir = whole
          ? { id: HEIR, owner: NOBODY, keys: {}, done: true }
          : { ...heir, keys: Object.fromEntries(Object.entries(heir.keys).filter(([key]) => kept.includes(key))) };
        await transact(db, PAGES, "readwrite", (rows) => answer(rows.put(left)));
        if (whole && recall(LOOKS_KEY) === owner) {
          remember(LOOKS_KEY, null);
        }
      }
    } finally {
      db.close();
    }
  }
  const gone = (await Promise.all(targets.map(removeDatabase))).every((removed) => removed);
  return dropOwn(owner, kept) && gone;
}

async function payErasures(asked: readonly string[] = []): Promise<void> {
  const due = [...new Set([...owedErasures(), ...asked])];
  const paid: string[] = [];
  for (const owner of due) {
    if (await erase(owner).catch(() => false)) {
      paid.push(owner);
    }
  }
  keepErasures([...new Set([...owedErasures(), ...due])].filter((owner) => !paid.includes(owner)));
}

async function payClears(asked: readonly string[] = []): Promise<void> {
  for (const owner of new Set([...owedClears(), ...asked])) {
    if (await erase(owner, CLEAR_KEEPS).catch(() => false)) {
      dropClears([owner]);
    } else {
      oweClear(owner);
    }
  }
}

function alone<T>(work: () => Promise<T>): Promise<T> {
  const locks = navigator.locks as LockManager | undefined;
  return locks === undefined ? work() : (locks.request(LOCK, work) as Promise<T>);
}

function tellWaiting(): void {
  pushToast(
    {
      title: "Votre personnalisation n'a pas pu être préparée",
      body: "Elle reste conservée sur cet appareil. Fermez les autres onglets de rcord et libérez de l'espace si le stockage est plein, puis rechargez la page.",
      tone: "warning",
      action: { label: "Recharger", testid: "look-reload", run: () => window.location.reload() },
    },
    TOLD_MS,
  );
}

function tellLeft(): void {
  pushToast(
    {
      title: "L'effacement de votre personnalisation n'est pas terminé",
      body: "Il en reste une partie sur cet appareil. Fermez les autres onglets de rcord, puis rechargez la page. Ce que vous personnalisez d'ici là sera effacé aussi.",
      tone: "warning",
      action: { label: "Recharger", testid: "look-clear-reload", run: () => window.location.reload() },
    },
    TOLD_MS,
  );
}

function tellLate(): number {
  return pushToast(
    {
      title: "Votre personnalisation arrive",
      body: "Elle est encore en cours de préparation. Attendez qu'elle s'affiche avant de changer un réglage d'apparence : il ne serait pas gardé.",
      tone: "info",
      action: null,
    },
    TOLD_MS * 10,
  );
}

function settle(owner: string, recent: boolean): Promise<void> {
  let late: number | null = null;
  const work = alone(async () => {
    if (owedErasures().length > 0) {
      await payErasures();
    }
    if (owedErasures().includes(owner)) {
      throw new Error(LOOKS_KEY);
    }
    await payClears();
    await moveLook(owner, recent);
    if (owedClears().includes(owner)) {
      tellLeft();
    }
  }).then(
    () => {
      if (late !== null) {
        dismissToast(late);
        if (lookOwner() === owner) {
          wearLook(owner, true);
        }
      }
    },
    () => {
      if (late !== null) {
        dismissToast(late);
      }
      tellWaiting();
    },
  );
  return new Promise<void>((resolve) => {
    const timer = setTimeout(() => {
      late = lookOpen(owner) ? null : tellLate();
      resolve();
    }, SETTLE_WAIT_MS);
    void work.finally(() => {
      clearTimeout(timer);
      resolve();
    });
  });
}

export async function settleLook(owner: string, id: string, last: string | null, still: () => boolean = () => true): Promise<boolean> {
  await settle(owner, last === null || last === id);
  if (!still()) {
    return false;
  }
  if ((recall(ACTIVE_KEY) ?? id) !== id) {
    window.location.reload();
    return false;
  }
  wearLook(owner, true);
  return true;
}

export async function forgetLook(owner: string): Promise<void> {
  oweErasure(owner);
  await alone(() => payErasures([owner]));
}

async function clearHere(owner: string, pay: () => Promise<void>): Promise<boolean> {
  try {
    await alone(pay);
  } finally {
    shutLook(null);
    if (lookOwner() === owner) {
      wearLook(owner, true);
    }
  }
  return !owedClears().includes(owner);
}

export async function clearLook(owner: string): Promise<boolean> {
  oweClear(owner);
  shutLook(owner);
  dropOwn(owner, CLEAR_KEEPS);
  wearLook(owner, true);
  const cleared = await clearHere(owner, () => payClears([owner]));
  if (!cleared) {
    tellLeft();
  }
  return cleared;
}

export async function followClear(owner: string): Promise<void> {
  await clearHere(owner, () => payClears());
  lookClears.update((count) => count + 1);
}
