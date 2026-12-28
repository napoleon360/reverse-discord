import { setSoundOverrides } from "../audio/soundEngine";
import { SAFE_MODE_EVENT, SAFE_MODE_KEY } from "../cssBoot";
import { onLook, ownName, readOwn, recall } from "../look";

export const PACKS_FLAG_KEY = "rcord.mods.soundPacks";
export const MODS_REVISION_KEY = "rcord.mods.revision";

let watching = false;

export function packsInstalled(): boolean {
  return readOwn(PACKS_FLAG_KEY) === "1";
}

export function packsWanted(): boolean {
  return packsInstalled() && recall(SAFE_MODE_KEY) !== "1";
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
    window.addEventListener(SAFE_MODE_EVENT, () => void reloadPacks());
    onLook(() => {
      setSoundOverrides(new Map());
      void reloadPacks();
    });
    window.addEventListener("storage", (event) => {
      if (event.key === null || [ownName(PACKS_FLAG_KEY), ownName(MODS_REVISION_KEY), SAFE_MODE_KEY].includes(event.key)) {
        void reloadPacks();
      }
    });
  }
  return reloadPacks();
}
