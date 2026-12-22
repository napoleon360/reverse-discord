import { get, writable, type Readable } from "svelte/store";
import { ApiError, UnreachableError, getBaseUrl } from "../api";
import { SAFE_MODE_EVENT, SAFE_MODE_KEY } from "../cssBoot";
import { onDispatch } from "../panels";
import { isChunkFailure } from "../pwa";
import { app } from "../store";
import { GuardLoop, IDLE_VIEW, NOTICE_AFTER } from "./guardLoop";
import type { GuardTrouble, GuardVerdict, GuardView } from "./guardLoop";
import { endGuardNotice, hideGuardNotice, showGuardNotice } from "./guardNotice";
import { rememberRevoked } from "./marketRegistry";
import {
  CHECKS_KEY,
  FORCED_SYNC_SPACING_MS,
  MOD_REVOKED,
  SYNC_BACKOFF_MS,
  SYNC_STAMP_KEY,
  checkedLately,
  readRevoked,
  readStamp,
  syncDelay,
  withCheck,
} from "./marketText";

export type ModSource = "theme" | "soundpack" | "plugin" | "settings";

const READY_GRACE_MS = 5_000;
export const IMPORT_WAIT_MS = 8_000;

const view = writable<GuardView>(IDLE_VIEW);
const sources = new Set<ModSource>();
let watching = false;
let started = false;
let closed = false;
let held = false;
let lastSync = 0;
let grace: ReturnType<typeof setTimeout> | null = null;

export const guardView: Readable<GuardView> = { subscribe: view.subscribe };

function read(storage: () => Storage, key: string): string | null {
  try {
    return storage().getItem(key);
  } catch {
    return null;
  }
}

function write(storage: () => Storage, key: string, value: string): void {
  try {
    storage().setItem(key, value);
  } catch {
    return;
  }
}

const local = (): Storage => localStorage;
const session = (): Storage => sessionStorage;

function stamp(at: number): void {
  lastSync = at;
  write(session, SYNC_STAMP_KEY, String(at));
}

function nameOf(user: { id: string } | null): string | null {
  return user === null ? null : `${getBaseUrl()}|${user.id}`;
}

function identity(): string | null {
  return nameOf(get(app).user);
}

function endGrace(): void {
  if (grace !== null) {
    clearTimeout(grace);
    grace = null;
  }
}

function safe(): boolean {
  return read(local, SAFE_MODE_KEY) === "1";
}

async function replaced(): Promise<boolean> {
  const own = document.querySelector<HTMLScriptElement>('script[type="module"][src]');
  if (own === null) {
    return false;
  }
  try {
    const response = await fetch(window.location.pathname, { cache: "no-store" });
    const served = response.ok ? /<script\b[^>]*\btype="module"[^>]*\bsrc="([^"]+\.js)"/.exec(await response.text()) : null;
    return served !== null && new URL(served[1], window.location.href).href !== own.src;
  } catch {
    return false;
  }
}

async function troubleOf(failure: unknown): Promise<GuardTrouble> {
  if (failure instanceof UnreachableError) {
    return "network";
  }
  if (failure instanceof ApiError) {
    return failure.status === 429 ? "busy" : "server";
  }
  if (isChunkFailure(failure)) {
    return (await replaced()) ? "version" : "module";
  }
  return "server";
}

async function attempt(urgent: boolean): Promise<GuardVerdict> {
  const who = identity() ?? "";
  try {
    const guard = await import("./marketGuard");
    const now = Date.now();
    const wait = syncDelay(lastSync, now, urgent || !started);
    if (wait > 0) {
      return checkedLately(read(local, CHECKS_KEY), who, now) ? { kind: "done", againMs: wait } : { kind: "wait", ms: wait };
    }
    started = true;
    stamp(now);
    if (!(await guard.syncRevocations(who, () => identity() === who))) {
      return { kind: "wait", ms: syncDelay(lastSync, Date.now(), true) };
    }
    write(local, CHECKS_KEY, withCheck(read(local, CHECKS_KEY), who, Date.now()));
    return { kind: "done" };
  } catch (failure) {
    const trouble = await troubleOf(failure);
    if (trouble !== "busy") {
      stamp(0);
      return { kind: "failed", trouble };
    }
    const pause = Math.max((failure instanceof ApiError ? (failure.retryAfter ?? 0) : 0) * 1_000, SYNC_BACKOFF_MS);
    const now = Date.now();
    stamp(now + pause - FORCED_SYNC_SPACING_MS);
    return checkedLately(read(local, CHECKS_KEY), who, now) ? { kind: "done", againMs: pause } : { kind: "failed", trouble, ms: pause };
  }
}

const loop = new GuardLoop({
  attempt,
  identity,
  now: () => Date.now(),
  later: (run, ms) => {
    const timer = setTimeout(run, ms);
    return () => clearTimeout(timer);
  },
  publish: (next) => {
    const before = get(view);
    view.set(next);
    draw(before, next);
  },
});

function draw(before: GuardView, next: GuardView): void {
  if (next.phase === "checked") {
    closed = false;
    if (before.failures >= NOTICE_AFTER) {
      endGuardNotice();
    }
    return;
  }
  const running = sources.has("theme") || sources.has("soundpack") || sources.has("plugin");
  if (closed || held || !running || next.trouble === null || next.failures < NOTICE_AFTER || safe()) {
    if (next.phase === "idle" || held || safe()) {
      hideGuardNotice();
    }
    return;
  }
  showGuardNotice(
    {
      trouble: next.trouble,
      checking: next.phase === "checking",
      nextAt: next.nextAt,
      plugins: sources.has("plugin"),
      declarative: sources.has("theme") || sources.has("soundpack"),
    },
    {
      retry: () => void loop.wake(true),
      reload: () => window.location.reload(),
      close: () => {
        closed = true;
        hideGuardNotice();
      },
    },
  );
}

async function revokedNow(payload: Record<string, unknown>): Promise<void> {
  const revoked = readRevoked(payload);
  if (revoked === null) {
    return;
  }
  rememberRevoked(revoked.sha256);
  try {
    const guard = await import("./marketGuard");
    await guard.enforce([revoked]);
  } catch (failure) {
    stamp(0);
    loop.report(await troubleOf(failure));
  }
}

function watch(): void {
  watching = true;
  lastSync = readStamp(read(session, SYNC_STAMP_KEY), Date.now());
  onDispatch((event, payload) => {
    if (event === MOD_REVOKED) {
      void revokedNow(payload);
    } else if (event === "READY") {
      endGrace();
      void loop.wake();
    }
  });
  window.addEventListener("online", () => {
    if (get(view).phase === "failed") {
      void loop.wake(true);
    }
  });
  window.addEventListener(SAFE_MODE_EVENT, () => draw(get(view), get(view)));
  let who = identity();
  let last = who;
  void loop.wake();
  app.subscribe((state) => {
    const next = nameOf(state.user);
    if (next === who) {
      return;
    }
    who = next;
    if (next !== null) {
      if (last !== null && last !== next) {
        started = false;
        stamp(0);
      }
      last = next;
    }
    endGrace();
    if (next === null) {
      void loop.wake();
    } else {
      grace = setTimeout(() => void loop.wake(), READY_GRACE_MS);
    }
  });
}

export function watchMods(source: ModSource): void {
  const known = sources.has(source);
  sources.add(source);
  if (!watching) {
    watch();
  } else if (!known) {
    draw(get(view), get(view));
  }
}

export function holdNotice(on: boolean): void {
  held = on;
  draw(get(view), get(view));
}

export function checkMods(): Promise<void> {
  return loop.wake(true);
}

export function modsVerified(): boolean {
  return loop.verified();
}

export async function checkBeforeImport(): Promise<boolean> {
  watchMods("settings");
  await new Promise<void>((resolve) => {
    const timer = setTimeout(resolve, IMPORT_WAIT_MS);
    void loop.wake(true).then(() => {
      clearTimeout(timer);
      resolve();
    });
  });
  return loop.verified();
}
