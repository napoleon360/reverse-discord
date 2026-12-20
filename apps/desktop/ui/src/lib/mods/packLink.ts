import { setSoundOverrides } from "../audio/soundEngine";
import { SAFE_MODE_EVENT, SAFE_MODE_KEY } from "../cssBoot";

export const PACKS_FLAG_KEY = "rcord.mods.soundPacks";
export const MODS_REVISION_KEY = "rcord.mods.revision";

let watching = false;

function stored(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

export function packsInstalled(): boolean {
  return stored(PACKS_FLAG_KEY) === "1";
}

export function packsWanted(): boolean {
  return packsInstalled() && stored(SAFE_MODE_KEY) !== "1";
}

export function reloadPacks(): Promise<void> {
  if (!packsWanted()) {
    setSoundOverrides(new Map());
    return Promise.resolve();
  }
  return import("./soundPacks").then(
    (packs) => packs.refreshPackOverrides(),
    () => undefined,
  );
}

export function linkPacks(): Promise<void> {
  if (!watching) {
    watching = true;
    if (packsInstalled()) {
      void import("./marketGuard").then((guard) => guard.armMarketGuard()).catch(() => undefined);
    }
    window.addEventListener(SAFE_MODE_EVENT, () => void reloadPacks());
    window.addEventListener("storage", (event) => {
      if (event.key === null || [PACKS_FLAG_KEY, MODS_REVISION_KEY, SAFE_MODE_KEY].includes(event.key)) {
        void reloadPacks();
      }
    });
  }
  return reloadPacks();
}
