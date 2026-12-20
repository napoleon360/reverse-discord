import { writable } from "svelte/store";

export type ModsTab = "appearance" | "sounds" | "plugins";

export const MODS_TABS: ReadonlyArray<{ id: ModsTab; label: string }> = [
  { id: "appearance", label: "Apparence et thèmes CSS" },
  { id: "sounds", label: "Packs de sons" },
  { id: "plugins", label: "Plugins JavaScript (isolés)" },
];

export const SOUND_ANCHORS: readonly string[] = ["sound-packs", "pack-creator"];

export const PLUGIN_ANCHORS: readonly string[] = ["plugins"];

export const modsTab = writable<ModsTab>("appearance");

export function tabForAnchor(anchor: string | null): ModsTab | null {
  if (anchor === null) {
    return null;
  }
  return SOUND_ANCHORS.includes(anchor) ? "sounds" : PLUGIN_ANCHORS.includes(anchor) ? "plugins" : "appearance";
}
