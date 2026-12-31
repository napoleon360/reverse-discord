import { invoke } from "@tauri-apps/api/core";
import { writable } from "svelte/store";
import type { Readable } from "svelte/store";
import { ACTIVE_KEY, VAULT_KEY, readVault } from "./accountVault";
import { pushToast } from "./toasts";

const REFRESH_KEY = "rcord.refresh";
const TOKEN_KEY = "rcord.token";
const BASE_URL_KEY = "rcord.baseUrl";
export const RECORD_KEY = "rcord.vault";
export const BRIDGE_TIMEOUT_MS = 5000;
const LEFT_BEHIND = 1;
const TOKEN = /^[0-9a-f]{64}$/;

export type Copy = { turn: number; token: string };
export type VaultBridge = {
  state: () => Promise<{ ready: boolean }>;
  read: (server: string, account: string) => Promise<Copy | null>;
  adopt: (server: string, account: string, token: string) => Promise<Copy>;
  store: (server: string, account: string, token: string, after: number) => Promise<Copy>;
  erase: (server: string, account: string) => Promise<void>;
};
export type Shelf = Pick<Storage, "getItem" | "setItem" | "removeItem">;
export type VaultPlace = "opening" | "vault" | "page" | "mixed";
type Account = { server: string; id: string };
type Held = { turns: Record<string, number>; copies: Record<string, Copy>; owed: string[] };
type Renewed = { refresh_token?: string | null; user?: { id: string } };
type Answer<T> = T | "refused" | "unavailable";

export class VaultUnreadable extends Error {
  override name = "VaultUnreadable";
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

export class SessionVault {
  private readonly bridge: VaultBridge;
  private readonly shelf: Shelf;
  private readonly tell: () => void;
  private readonly passes = new Map<string, number>();
  private readonly shown = writable<VaultPlace>("opening");
  private readonly unkept = new Set<string>();
  private queue: Promise<unknown> = Promise.resolve();
  private opening: Promise<void> | null = null;
  private told = false;
  private open = false;

  constructor(bridge: VaultBridge, shelf: Shelf, tell: () => void) {
    this.bridge = bridge;
    this.shelf = shelf;
    this.tell = tell;
  }

  get place(): Readable<VaultPlace> {
    return this.shown;
  }

  get holds(): boolean {
    return this.open;
  }

  ready(): Promise<void> {
    this.opening ??= this.serial(async () => {
      this.open = await this.bridge.state().then(
        (state) => state.ready === true,
        () => false,
      );
      if (this.open) {
        await this.moveAll();
        await this.settle();
      }
      this.show();
    });
    return this.opening;
  }

  async renew<T extends Renewed>(
    server: string,
    id: string | null,
    latest: string | null,
    present: (token: string) => Promise<Answer<T>>,
  ): Promise<Answer<T>> {
    await this.ready();
    const pass = this.pass(server, id);
    const known = await this.serial(() => this.copies(server, id));
    for (const token of new Set(latest === null ? known : [latest, ...known])) {
      const answer = await present(token);
      if (answer === "refused") {
        continue;
      }
      if (answer !== "unavailable") {
        await this.keep(server, answer.user?.id ?? id, answer.refresh_token ?? null, id === null ? null : pass);
      }
      return answer;
    }
    return "refused";
  }

  async arrive(server: string, id: string, token: string | null): Promise<void> {
    await this.ready();
    const pass = this.advance(server, id);
    await this.keep(server, id, token, pass);
  }

  async release(server: string, id: string): Promise<void> {
    const key = keyOf(server, id);
    const pass = this.advance(server, id);
    this.unkept.delete(key);
    this.edit((held) => {
      delete held.copies[key];
      if (key in held.turns) {
        held.owed = [...new Set([...held.owed, key])];
      }
    });
    await this.ready();
    await this.serial(async () => {
      if (this.open && pass === this.pass(server, id)) {
        this.edit((held) => {
          held.owed = [...new Set([...held.owed, key])];
        });
        await this.settle();
      }
    });
    this.show();
  }

  knows(server: string, id: string): boolean {
    return this.open && keyOf(server, id) in this.held().turns;
  }

  private serial<T>(task: () => Promise<T>): Promise<T> {
    const turn = this.queue.then(task);
    this.queue = turn.catch(() => undefined);
    return turn;
  }

  private pass(server: string, id: string | null): number {
    return id === null ? 0 : (this.passes.get(keyOf(server, id)) ?? 0);
  }

  private advance(server: string, id: string): number {
    const next = this.pass(server, id) + 1;
    this.passes.set(keyOf(server, id), next);
    return next;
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

  private async moveAll(): Promise<void> {
    const active = this.active();
    const accounts: Account[] = active === null ? [] : [active];
    for (const { server, id } of readVault(this.recall(VAULT_KEY))) {
      if (active === null || !this.isActive(server, id)) {
        accounts.push({ server, id });
      }
    }
    for (const { server, id } of accounts) {
      try {
        await this.move(server, id);
      } catch {
        this.unkept.add(keyOf(server, id));
      }
    }
    const living = new Set(accounts.map(({ server, id }) => keyOf(server, id)));
    if (active !== null && this.recall(TOKEN_KEY) === null && !readVault(this.recall(VAULT_KEY)).some((entry) => this.isActive(entry.server, entry.id))) {
      living.delete(keyOf(active.server, active.id));
    }
    const orphans = Object.keys(this.held().turns).filter((key) => !living.has(key));
    if (orphans.length > 0) {
      this.edit((held) => {
        held.owed = [...new Set([...held.owed, ...orphans])];
      });
    }
  }

  private async move(server: string, id: string): Promise<void> {
    const old = this.leftBehind(server, id);
    if (old === null) {
      return;
    }
    const kept = await this.bridge.adopt(server, id, old);
    const read = await this.bridge.read(server, id);
    if (read === null || read.token !== kept.token || read.turn !== kept.turn) {
      throw new VaultUnreadable();
    }
    const key = keyOf(server, id);
    const noted = this.edit((held) => {
      held.turns[key] = kept.turn;
      held.owed = held.owed.filter((other) => other !== key);
    });
    if (noted && kept.token === old) {
      this.sweep(server, id);
    }
  }

  private async copies(server: string, id: string | null): Promise<string[]> {
    const old = this.leftBehind(server, id);
    if (id === null) {
      return old === null ? [] : [old];
    }
    const { turns, copies } = this.held();
    const key = keyOf(server, id);
    const ranked: Copy[] = [];
    if (this.open) {
      const kept = await this.bridge.read(server, id).catch((issue: unknown) => {
        if (issue !== "invalid" && !(key in copies) && (key in turns || old === null)) {
          throw new VaultUnreadable();
        }
        return null;
      });
      ranked.push(...(kept === null ? [] : [kept]));
    }
    if (key in copies) {
      ranked.push(copies[key]);
    }
    if (old !== null) {
      ranked.push({ turn: LEFT_BEHIND, token: old });
    }
    ranked.sort((left, right) => right.turn - left.turn);
    return [...new Set(ranked.map((copy) => copy.token))];
  }

  private keep(server: string, id: string | null, token: string | null, pass: number | null): Promise<void> {
    return this.serial(async () => {
      if (id === null || token === null || (pass !== null && pass !== this.pass(server, id))) {
        return;
      }
      const key = keyOf(server, id);
      const before = this.held();
      const after = Math.max(before.turns[key] ?? 0, before.copies[key]?.turn ?? 0);
      if (this.open) {
        try {
          const kept = await this.bridge.store(server, id, token, after);
          this.edit((held) => {
            held.turns[key] = kept.turn;
            held.owed = held.owed.filter((other) => other !== key);
            delete held.copies[key];
          });
          this.sweep(server, id);
          this.unkept.delete(key);
          this.show();
          return;
        } catch {
          this.unkept.add(key);
        }
      } else if (!(key in before.turns) && !(key in before.copies)) {
        return;
      }
      this.edit((held) => {
        held.copies[key] = { turn: Math.max(after + 1, Date.now()), token };
        held.owed = held.owed.filter((other) => other !== key);
      });
      this.show();
      if (this.open && !this.told) {
        this.told = true;
        this.tell();
      }
    });
  }

  private async settle(): Promise<void> {
    if (!this.open) {
      return;
    }
    for (const key of this.held().owed) {
      const { server, id } = accountOf(key);
      const erased = await this.bridge.erase(server, id).then(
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
    this.shown.set(!this.open ? "page" : this.unkept.size > 0 ? "mixed" : "vault");
  }
}

function within<T>(call: Promise<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => reject(new VaultUnreadable()), BRIDGE_TIMEOUT_MS);
    call.then(resolve, reject).finally(() => clearTimeout(timer));
  });
}

const desktopBridge: VaultBridge = {
  state: () => within(invoke("vault_state")),
  read: (server, account) => within(invoke("vault_read", { server, account })),
  adopt: (server, account, token) => within(invoke("vault_adopt", { server, account, token })),
  store: (server, account, token, after) => within(invoke("vault_store", { server, account, token, after })),
  erase: (server, account) => within(invoke("vault_erase", { server, account })),
};

export function openVault(): SessionVault {
  const vault = new SessionVault(desktopBridge, localStorage, () => {
    pushToast(
      {
        title: "Session gardée hors du coffre de Windows",
        body: "Le coffre a refusé l'enregistrement. Vous restez connecté, et la session est gardée dans les données de rcord.",
        tone: "warning",
        action: null,
      },
      30_000,
    );
  });
  void vault.ready();
  return vault;
}
