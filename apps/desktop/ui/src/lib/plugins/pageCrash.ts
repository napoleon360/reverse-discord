import { lookOwner, ownName } from "../look";
import { namesIn } from "../ownDatabase";

const RUN_KEY = "rcord.plugins.run";
const WINDOW_KEY = "rcord.plugins.window";
const LOCK_PREFIX = "rcord-run-";
const STAYED_MS = 30_000;

export type Ending = {
  sameWindow: boolean;
  alive: boolean;
  navigation: string;
  discarded: boolean;
  seen: boolean;
  reportsDiscards: boolean;
};

type Run = { window: string; id: string; seen: boolean; plugins: Record<string, string>; crashed?: boolean };

export function pageCrashed(ending: Ending): boolean {
  const reopened = ending.navigation === "reload" || ending.navigation === "navigate";
  return ending.sameWindow && reopened && !ending.alive && !ending.discarded && (ending.seen || ending.reportsDiscards);
}

export function crashReason(count: number): string {
  return count === 1
    ? "rcord l'a arrêté : la page a planté pendant qu'il tournait."
    : `rcord l'a arrêté : la page a planté pendant que ${count} plugins tournaient, et rien ne dit lequel est en cause.`;
}

let current: { window: string; id: string } | null = null;
let claimed: Promise<void> | null = null;
let settled = false;
let leaving = false;
let slot: string | null = null;
const running = new Map<string, string>();

function readRun(key: string): Run | null {
  try {
    const run = JSON.parse(sessionStorage.getItem(key) ?? "null") as Run | null;
    return run !== null && typeof run.window === "string" && typeof run.plugins === "object" && run.plugins !== null ? run : null;
  } catch {
    return null;
  }
}

function keepRun(key: string, run: Run | null): void {
  try {
    if (run === null) {
      sessionStorage.removeItem(key);
    } else {
      sessionStorage.setItem(key, JSON.stringify(run));
    }
  } catch {
    return;
  }
}

function writeRun(): void {
  if (!settled || slot === null) {
    return;
  }
  keepRun(slot, current === null || leaving || running.size === 0 ? null : { ...current, seen: document.visibilityState === "visible", plugins: Object.fromEntries(running) });
}

function reportsDiscards(): boolean {
  const agent = (navigator as Navigator & { userAgentData?: { platform: string } }).userAgentData;
  return "wasDiscarded" in document && agent !== undefined && agent.platform !== "Android";
}

function hold(locks: LockManager, name: string): Promise<() => void> {
  return new Promise((resolve, reject) => {
    locks.request(name, () => new Promise<void>((release) => resolve(release))).catch(reject);
  });
}

function nameWindow(id: string): boolean {
  try {
    if (window.name !== "" && window.name !== sessionStorage.getItem(WINDOW_KEY)) {
      return false;
    }
    sessionStorage.setItem(WINDOW_KEY, id);
  } catch {
    return false;
  }
  window.name = id;
  return true;
}

async function occupy(locks: LockManager, id: string): Promise<string> {
  const lock = `${LOCK_PREFIX}${id}`;
  let release = await hold(locks, lock);
  const own = nameWindow(id);
  let stayed: ReturnType<typeof setTimeout> | undefined;
  const depart = (): void => {
    clearTimeout(stayed);
    leaving = true;
    writeRun();
    release();
    if (own) {
      window.name = "";
    }
  };
  const settleIn = async (): Promise<void> => {
    if (!leaving) {
      return;
    }
    clearTimeout(stayed);
    leaving = false;
    if (own) {
      window.name = id;
    }
    writeRun();
    const freed = await hold(locks, lock).catch(() => () => undefined);
    if (leaving) {
      freed();
    } else {
      release = freed;
    }
  };
  window.addEventListener("beforeunload", () => {
    depart();
    stayed = setTimeout(() => void settleIn(), STAYED_MS);
  });
  window.addEventListener("pagehide", depart);
  window.addEventListener("pageshow", () => void settleIn());
  return window.name;
}

function pastRuns(): string[] {
  try {
    return namesIn(sessionStorage).filter((key) => key.startsWith(`${RUN_KEY}@`));
  } catch {
    return [];
  }
}

async function claim(): Promise<void> {
  const locks = navigator.locks as LockManager | undefined;
  if (locks === undefined) {
    return;
  }
  const { held } = await locks.query();
  const [entry] = performance.getEntriesByType("navigation") as PerformanceNavigationTiming[];
  for (const key of pastRuns()) {
    const past = readRun(key);
    const crashed =
      past !== null &&
      (past.crashed === true ||
        pageCrashed({
          sameWindow: past.window !== "" && past.window === window.name,
          alive: (held ?? []).some((lock) => lock.name === `${LOCK_PREFIX}${past.id}`),
          navigation: entry?.type ?? "",
          discarded: (document as Document & { wasDiscarded?: boolean }).wasDiscarded === true,
          seen: past.seen,
          reportsDiscards: reportsDiscards(),
        }));
    keepRun(key, crashed ? { ...past, crashed } : null);
  }
  const id = crypto.randomUUID();
  const name = await occupy(locks, id);
  current = name === "" ? null : { window: name, id };
  document.addEventListener("visibilitychange", writeRun);
}

export async function pluginsBeforeCrash(): Promise<Record<string, string>> {
  const at = lookOwner();
  claimed ??= claim().catch(() => undefined);
  await claimed;
  if (at === null || at !== lookOwner()) {
    return {};
  }
  slot = ownName(RUN_KEY, at);
  const past = readRun(slot);
  return past?.crashed === true ? past.plugins : {};
}

export function leaveRun(): void {
  settled = false;
  slot = null;
}

export function settleCrash(): void {
  settled = true;
  writeRun();
}

export function markPlugin(id: string, sha256: string | null): void {
  if (sha256 === null) {
    running.delete(id);
  } else {
    running.set(id, sha256);
  }
  writeRun();
}
