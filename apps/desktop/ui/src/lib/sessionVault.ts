import { invoke } from "@tauri-apps/api/core";
import { writable } from "svelte/store";
import type { Readable } from "svelte/store";
import { ACTIVE_KEY, VAULT_KEY, readVault } from "./accountVault";
import { pushToast } from "./toasts";

const REFRESH_KEY = "rcord.refresh";
const TOKEN_KEY = "rcord.token";
const BASE_URL_KEY = "rcord.baseUrl";
export const RECORD_KEY = "rcord.vault";
export const VAULT_TIMES = { answer: 3_000, gap: 5_000, patience: 30_000, lost: 60_000 };
const LEFT_BEHIND = 1;
const ASK_AGAIN = 1;
const TOKEN = /^[0-9a-f]{64}$/;

export type Copy = { turn: number; token: string };
export type VaultBridge = {
  state: () => Promise<{ ready: boolean }>;
  read: (server: string, account: string) => Promise<Copy | null>;
  adopt: (server: string, account: string, token: string) => Promise<Copy>;
  store: (server: string, account: string, token: string, turn: number) => Promise<Copy>;
  erase: (server: string, account: string) => Promise<void>;
};
export type Shelf = Pick<Storage, "getItem" | "setItem" | "removeItem">;
export type VaultPlace = "opening" | "vault" | "page" | "mixed" | "silent";
export type VaultTrouble = "refused" | "silent";
type Account = { server: string; id: string };
type Held = { turns: Record<string, number>; copies: Record<string, Copy>; owed: string[] };
type Renewed = { refresh_token?: string | null; user?: { id: string } };
type Answer<T> = T | "refused" | "unavailable";

export class VaultUnreadable extends Error {
  override name = "VaultUnreadable";

  constructor() {
    super("Le coffre de Windows ne répond pas, mais rien n'a été effacé");
  }
}

function keyOf(server: string, id: string): string {
  return `${server} ${id}`;
}

function accountOf(key: string): Account {
  const cut = key.lastIndexOf(" ");
  return { server: key.slice(0, cut), id: key.slice(cut + 1) };
}

function copyOf(raw: unknown): Copy | null {
  const { turn, token } = (typeof raw === "object" && raw !== null ? raw : {}) as Record<string, unknown>;
  return typeof turn === "number" && Number.isSafeInteger(turn) && turn >= 0 && typeof token === "string" && TOKEN.test(token)
    ? { turn, token }
    : null;
}

function entriesOf(raw: unknown): [string, unknown][] {
  return typeof raw === "object" && raw !== null && !Array.isArray(raw) ? Object.entries(raw) : [];
}

export function readHeld(raw: string | null): Held {
  const held: Held = { turns: {}, copies: {}, owed: [] };
  let parsed: Record<string, unknown>;
  try {
    parsed = Object(JSON.parse(raw ?? "{}")) as Record<string, unknown>;
  } catch {
    return held;
  }
  for (const [key, turn] of entriesOf(parsed.turns)) {
    if (typeof turn === "number" && Number.isSafeInteger(turn)) {
      held.turns[key] = turn;
    }
  }
  for (const [key, value] of entriesOf(parsed.copies)) {
    const copy = copyOf(value);
    if (copy !== null) {
      held.copies[key] = copy;
    }
  }
  held.owed = Array.isArray(parsed.owed) ? parsed.owed.filter((key): key is string => typeof key === "string") : [];
  return held;
}

function nextTurn({ turns, copies }: Held, key: string): number {
  return Math.max((turns[key] ?? 0) + 1, (copies[key]?.turn ?? 0) + 1, Date.now());
}

function wholeList(raw: string | null): boolean {
  try {
    const parsed: unknown = JSON.parse(raw ?? "[]");
    return Array.isArray(parsed) && parsed.length === readVault(raw).length;
  } catch {
    return false;
  }
}

export class SessionVault {
  private readonly bridge: VaultBridge;
  private readonly shelf: Shelf;
  private readonly tell: (trouble: VaultTrouble) => void;
  private readonly times: typeof VAULT_TIMES;
  private readonly passes = new Map<string, number>();
  private readonly shown = writable<VaultPlace>("opening");
  private readonly unkept = new Set<string>();
  private readonly spent = new Set<string>();
  private readonly refusals = new Set<string>();
  private readonly told = new Set<VaultTrouble>();
  private queue: Promise<unknown> = Promise.resolve();
  private opening: Promise<void> | null = null;
  private entering = false;
  private open = false;
  private absent = false;
  private tried = 0;
  private late: { since: number } | null = null;
  private silentSince: number | null = null;
  private stopped: VaultUnreadable | null = null;

  constructor(bridge: VaultBridge, shelf: Shelf, tell: (trouble: VaultTrouble) => void, times = VAULT_TIMES) {
    this.bridge = bridge;
    this.shelf = shelf;
    this.tell = tell;
    this.times = times;
  }

  get place(): Readable<VaultPlace> {
    return this.shown;
  }

  get issue(): Error | null {
    return this.stopped;
  }

  holds(server: string, id: string | null): boolean {
    return this.open || (id !== null && this.knows(server, id));
  }

  ready(): Promise<void> {
    if (this.opening === null || (!this.open && !this.entering && Date.now() - this.tried >= this.times.gap)) {
      this.entering = true;
      this.opening = this.serial(() => this.enter()).finally(() => {
        this.entering = false;
      });
    }
    return this.opening;
  }

  async renew<T extends Renewed>(
    server: string,
    id: string | null,
    latest: string | null,
    present: (token: string) => Promise<Answer<T>>,
  ): Promise<Answer<T>> {
    const pass = id === null ? null : this.pass(server, id);
    const offered = new Set(this.spent);
    const offer = async (token: string): Promise<Answer<T>> => {
      offered.add(token);
      const answer = await present(token);
      if (answer !== "unavailable") {
        this.spent.add(token);
      }
      if (typeof answer !== "string") {
        this.secure(server, id, answer.user?.id ?? id, answer.refresh_token ?? null, pass);
        await this.ready();
        await this.keep(server, answer.user?.id ?? id, answer.refresh_token ?? null, pass);
      }
      return answer;
    };
    this.stopped = null;
    if (latest !== null && !offered.has(latest)) {
      const answer = await offer(latest);
      if (answer !== "refused") {
        return answer;
      }
    }
    await this.ready();
    const { tokens, sure } = await this.serial(() => this.copies(server, id));
    for (const token of tokens) {
      const answer = offered.has(token) ? "refused" : await offer(token);
      if (answer !== "refused") {
        return answer;
      }
    }
    if (!sure) {
      throw this.stop();
    }
    if (id !== null) {
      this.refusals.add(keyOf(server, id));
    }
    return "refused";
  }

  async arrive(server: string, id: string, token: string | null): Promise<void> {
    await this.ready();
    const pass = this.advance(server, id);
    await this.keep(server, id, token, pass);
  }

  async release(server: string, id: string, decided = true): Promise<void> {
    const key = keyOf(server, id);
    if (!decided && !this.refusals.has(key)) {
      return;
    }
    const pass = this.advance(server, id);
    this.unkept.delete(key);
    this.owe([key]);
    await this.ready();
    await this.serial(async () => {
      if (pass === this.pass(server, id)) {
        await this.settle();
      }
    });
    this.show();
  }

  knows(server: string, id: string): boolean {
    const { turns, copies } = this.held();
    const key = keyOf(server, id);
    return key in turns || key in copies;
  }

  private serial<T>(task: () => Promise<T>): Promise<T> {
    const turn = this.queue.then(task);
    this.queue = turn.catch(() => undefined);
    return turn;
  }

  private pass(server: string, id: string): number {
    return this.passes.get(keyOf(server, id)) ?? 0;
  }

  private advance(server: string, id: string): number {
    const next = this.pass(server, id) + 1;
    this.passes.set(keyOf(server, id), next);
    this.refusals.delete(keyOf(server, id));
    return next;
  }

  private timed<T>(call: () => Promise<T>): Promise<T> {
    if (this.late !== null && Date.now() - this.late.since < this.times.lost) {
      return Promise.reject(new VaultUnreadable());
    }
    const flight = call();
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        const late = { since: Date.now() };
        const answered = (): void => {
          this.late = this.late === late ? null : this.late;
        };
        this.late = late;
        this.open = false;
        flight.then(answered, answered);
        reject(new VaultUnreadable());
      }, this.times.answer);
      flight.then(resolve, reject).finally(() => clearTimeout(timer));
    });
  }

  private async ask<T>(call: () => Promise<T>): Promise<T> {
    try {
      const answer = await this.timed(call);
      this.heard();
      return answer;
    } catch (issue) {
      if (issue !== "refused" && issue !== "invalid" && issue !== "altered" && issue !== "stale") {
        this.silentSince ??= Date.now();
      }
      throw issue;
    }
  }

  private heard(): void {
    this.silentSince = null;
    this.stopped = null;
    this.told.delete("silent");
    if (!this.open && !this.absent) {
      this.tried = ASK_AGAIN;
    }
  }

  private warn(trouble: VaultTrouble): void {
    if (!this.told.has(trouble)) {
      this.told.add(trouble);
      this.tell(trouble);
    }
  }

  private async enter(): Promise<void> {
    const first = this.tried === 0;
    this.tried = Date.now();
    try {
      this.open = (await this.timed(() => this.bridge.state())).ready === true;
      this.absent = !this.open;
    } catch {
      this.open = false;
      this.absent = false;
      this.silentSince ??= Date.now();
    }
    if (first) {
      this.oweOrphans();
    }
    if (this.open) {
      await this.settle();
      await this.moveAll();
      await this.probe();
    }
    this.show();
  }

  private async probe(): Promise<void> {
    const [key] = Object.keys(this.held().turns);
    if (this.silentSince !== null && this.open) {
      if (key === undefined) {
        this.heard();
      } else {
        const { server, id } = accountOf(key);
        await this.ask(() => this.bridge.read(server, id)).catch(() => undefined);
      }
    }
  }

  private recall(key: string): string | null {
    try {
      return this.shelf.getItem(key);
    } catch {
      return null;
    }
  }

  private held(): Held {
    return readHeld(this.recall(RECORD_KEY));
  }

  private edit(change: (held: Held) => void): boolean {
    const held = this.held();
    change(held);
    const empty = Object.keys(held.turns).length + Object.keys(held.copies).length + held.owed.length === 0;
    try {
      if (empty) {
        this.shelf.removeItem(RECORD_KEY);
      } else {
        this.shelf.setItem(RECORD_KEY, JSON.stringify(held));
      }
      return true;
    } catch {
      return false;
    }
  }

  private owe(keys: readonly string[]): void {
    this.edit((held) => {
      for (const key of keys) {
        delete held.copies[key];
      }
      held.owed = [...new Set([...held.owed, ...keys])];
    });
  }

  private active(): Account | null {
    const server = this.recall(BASE_URL_KEY);
    const id = this.recall(ACTIVE_KEY);
    return server === null || id === null ? null : { server, id };
  }

  private isActive(server: string, id: string): boolean {
    const active = this.active();
    return active !== null && active.server === server && active.id === id;
  }

  private leftBehind(server: string, id: string | null): string | null {
    const current = id === null || this.isActive(server, id) ? this.recall(REFRESH_KEY) : null;
    const saved = readVault(this.recall(VAULT_KEY)).find((entry) => entry.server === server && entry.id === id);
    return current ?? saved?.refresh ?? null;
  }

  private sweep(server: string, id: string): void {
    const saved = readVault(this.recall(VAULT_KEY));
    if (saved.some((entry) => entry.server === server && entry.id === id && entry.refresh !== null)) {
      const swept = saved.map((entry) => (entry.server === server && entry.id === id ? { ...entry, refresh: null } : entry));
      this.shelf.setItem(VAULT_KEY, JSON.stringify(swept));
    }
    if (this.isActive(server, id)) {
      this.shelf.removeItem(REFRESH_KEY);
    }
  }

  private secure(server: string, asked: string | null, id: string | null, token: string | null, pass: number | null): void {
    if (id === null || token === null || (pass !== null && pass !== this.pass(server, id))) {
      return;
    }
    if (this.knows(server, id)) {
      const key = keyOf(server, id);
      this.edit((held) => {
        held.copies[key] = { turn: nextTurn(held, key), token };
      });
      return;
    }
    const saved = readVault(this.recall(VAULT_KEY));
    try {
      if (saved.some((entry) => entry.server === server && entry.id === id)) {
        const renewed = saved.map((entry) => (entry.server === server && entry.id === id ? { ...entry, refresh: token } : entry));
        this.shelf.setItem(VAULT_KEY, JSON.stringify(renewed));
      }
      if (asked === null || this.isActive(server, id)) {
        this.shelf.setItem(REFRESH_KEY, token);
      }
    } catch {
      return;
    }
  }

  private accounts(): Account[] {
    const active = this.active();
    const others = readVault(this.recall(VAULT_KEY)).filter(({ server, id }) => !this.isActive(server, id));
    return [...(active === null ? [] : [active]), ...others.map(({ server, id }) => ({ server, id }))];
  }

  private oweOrphans(): void {
    const list = this.recall(VAULT_KEY);
    if (!wholeList(list)) {
      return;
    }
    const active = this.active();
    const living = new Set(this.accounts().map(({ server, id }) => keyOf(server, id)));
    if (active !== null && this.recall(TOKEN_KEY) === null && !readVault(list).some((entry) => this.isActive(entry.server, entry.id))) {
      living.delete(keyOf(active.server, active.id));
    }
    const { turns, copies } = this.held();
    const orphans = Object.keys({ ...turns, ...copies }).filter((key) => !living.has(key));
    if (orphans.length > 0) {
      this.owe(orphans);
    }
  }

  private async moveAll(): Promise<void> {
    for (const { server, id } of this.accounts()) {
      try {
        await this.move(server, id);
      } catch {
        if (this.open) {
          this.unkept.add(keyOf(server, id));
        }
      }
      if (!this.open) {
        return;
      }
    }
  }

  private async move(server: string, id: string): Promise<void> {
    const key = keyOf(server, id);
    const old = this.leftBehind(server, id);
    const { copies, owed } = this.held();
    if (owed.includes(key)) {
      return;
    }
    if (key in copies) {
      await this.put(server, id, copies[key]);
      if (old === copies[key].token) {
        this.sweep(server, id);
      }
      return;
    }
    if (old === null) {
      return;
    }
    const kept = await this.ask(() => this.bridge.adopt(server, id, old));
    const read = await this.ask(() => this.bridge.read(server, id));
    if (read === null || read.token !== kept.token || read.turn !== kept.turn) {
      throw new VaultUnreadable();
    }
    const noted = this.edit((held) => {
      held.turns[key] = kept.turn;
    });
    if (noted && kept.token === old && this.leftBehind(server, id) === old) {
      this.sweep(server, id);
    }
  }

  private async put(server: string, id: string, copy: Copy): Promise<void> {
    const key = keyOf(server, id);
    const kept = await this.ask(() => this.bridge.store(server, id, copy.token, copy.turn));
    this.edit((held) => {
      held.turns[key] = kept.turn;
      held.owed = held.owed.filter((other) => other !== key);
      if (key in held.copies && held.copies[key].turn <= copy.turn) {
        delete held.copies[key];
      }
    });
    this.unkept.delete(key);
  }

  private async copies(server: string, id: string | null): Promise<{ tokens: string[]; sure: boolean }> {
    const old = this.leftBehind(server, id);
    if (id === null) {
      return { tokens: old === null ? [] : [old], sure: true };
    }
    const { turns, copies } = this.held();
    const key = keyOf(server, id);
    const onPage = key in copies || (old !== null && !(key in turns));
    let sure = true;
    const ranked: Copy[] = [];
    if (this.open || !this.absent || key in turns) {
      const kept = await this.ask(() => this.bridge.read(server, id)).catch((issue: unknown) => {
        this.silentSince ??= Date.now();
        const waited = Date.now() - this.silentSince >= this.times.patience;
        if (issue !== "invalid" && !(onPage && waited)) {
          throw this.stop();
        }
        sure = issue === "invalid";
        return null;
      });
      if (kept === null && !this.open && !onPage) {
        throw this.stop();
      }
      ranked.push(...(kept === null ? [] : [kept]));
    }
    if (key in copies) {
      ranked.push(copies[key]);
    }
    if (old !== null) {
      ranked.push({ turn: LEFT_BEHIND, token: old });
    }
    ranked.sort((left, right) => right.turn - left.turn);
    const tokens = [...new Set(ranked.map((copy) => copy.token))];
    return { tokens: sure ? tokens : tokens.slice(0, 1), sure };
  }

  private stop(): VaultUnreadable {
    this.stopped = new VaultUnreadable();
    this.show();
    this.warn("silent");
    return this.stopped;
  }

  private keep(server: string, id: string | null, token: string | null, pass: number | null): Promise<void> {
    return this.serial(async () => {
      if (id === null || token === null || (pass !== null && pass !== this.pass(server, id))) {
        return;
      }
      const key = keyOf(server, id);
      const before = this.held();
      const known = key in before.turns || key in before.copies;
      let copy = { turn: nextTurn(before, key), token };
      this.refusals.delete(key);
      if (this.open) {
        try {
          await this.put(server, id, copy).catch(async (issue: unknown) => {
            if (issue !== "stale") {
              throw issue;
            }
            const found = await this.ask(() => this.bridge.read(server, id));
            copy = { turn: Math.max(copy.turn, (found?.turn ?? 0) + 1), token };
            await this.put(server, id, copy);
          });
          this.sweep(server, id);
          this.show();
          return;
        } catch {
          this.unkept.add(key);
        }
      } else if (!known) {
        return;
      }
      this.edit((held) => {
        held.copies[key] = copy;
        held.owed = held.owed.filter((other) => other !== key);
      });
      this.show();
      if (this.open) {
        this.warn("refused");
      }
    });
  }

  private async settle(): Promise<void> {
    for (const key of this.held().owed) {
      if (!this.open) {
        return;
      }
      const { server, id } = accountOf(key);
      const erased = await this.ask(() => this.bridge.erase(server, id)).then(
        () => true,
        (issue: unknown) => issue === "invalid",
      );
      if (erased) {
        this.edit((held) => {
          held.owed = held.owed.filter((other) => other !== key);
          delete held.turns[key];
        });
      }
    }
  }

  private show(): void {
    const { turns, copies, owed } = this.held();
    const inside = Object.keys(turns).some((key) => !(key in copies) && !owed.includes(key));
    if (!this.open || this.silentSince !== null) {
      this.shown.set(inside ? "silent" : "page");
    } else {
      this.shown.set(this.unkept.size > 0 ? "mixed" : "vault");
    }
  }
}

const desktopBridge: VaultBridge = {
  state: () => invoke("vault_state"),
  read: (server, account) => invoke("vault_read", { server, account }),
  adopt: (server, account, token) => invoke("vault_adopt", { server, account, token }),
  store: (server, account, token, turn) => invoke("vault_store", { server, account, token, turn }),
  erase: (server, account) => invoke("vault_erase", { server, account }),
};

const TROUBLES: Readonly<Record<VaultTrouble, { title: string; body: string }>> = {
  refused: {
    title: "Session gardée hors du coffre de Windows",
    body: "Le coffre a refusé l'enregistrement. Vous restez connecté, et la session est gardée dans les données de rcord.",
  },
  silent: {
    title: "Le coffre de Windows ne répond pas",
    body: "Rien n'a été effacé : rcord réessaie tout seul, votre session revient dès qu'il répond. Si cela dure, redémarrez l'ordinateur ou connectez-vous avec votre mot de passe.",
  },
};

export function openVault(): SessionVault {
  const vault = new SessionVault(desktopBridge, localStorage, (trouble) => {
    pushToast({ ...TROUBLES[trouble], tone: "warning", action: null }, 30_000);
  });
  const retry = (): void => {
    if (document.visibilityState === "visible") {
      void vault.ready();
    }
  };
  document.addEventListener("visibilitychange", retry);
  window.addEventListener("focus", retry);
  void vault.ready();
  return vault;
}
