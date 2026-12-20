import { writable } from "svelte/store";

export type ModsTab = "appearance" | "sounds";

export const MODS_TABS: ReadonlyArray<{ id: ModsTab; label: string }> = [
  { id: "appearance", label: "Apparence et thèmes CSS" },
  { id: "sounds", label: "Packs de sons" },
];

export const SOUND_ANCHORS: readonly string[] = ["sound-packs", "pack-creator"];

export const modsTab = writable<ModsTab>("appearance");

export function tabForAnchor(anchor: string | null): ModsTab | null {
  if (anchor === null) {
    return null;
  }
  return SOUND_ANCHORS.includes(anchor) ? "sounds" : "appearance";
}
