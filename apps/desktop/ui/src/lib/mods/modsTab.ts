import { writable } from "svelte/store";

export type ModsTab = "appearance" | "sounds" | "plugins" | "market" | "creations";

export const MODS_TABS: ReadonlyArray<{ id: ModsTab; label: string }> = [
  { id: "appearance", label: "Apparence et thèmes CSS" },
  { id: "sounds", label: "Packs de sons" },
  { id: "plugins", label: "Plugins JavaScript (isolés)" },
  { id: "market", label: "Marketplace" },
  { id: "creations", label: "Mes créations" },
];

export const SOUND_ANCHORS: readonly string[] = ["sound-packs", "pack-creator"];

export const PLUGIN_ANCHORS: readonly string[] = ["plugins"];

export const MARKET_ANCHORS: readonly string[] = ["marketplace"];

export const CREATION_ANCHORS: readonly string[] = ["my-creations"];

export type PublishOffer = {
  kind: "theme" | "soundpack";
  name: string;
  manifestId: string;
  version: string;
  build: (version: string) => Promise<Uint8Array>;
};

export const modsTab = writable<ModsTab>("appearance");

export const publishOffer = writable<PublishOffer | null>(null);

export function offerPublication(offer: PublishOffer): void {
  publishOffer.set(offer);
  modsTab.set("creations");
}

export function tabForAnchor(anchor: string | null): ModsTab | null {
  if (anchor === null) {
    return null;
  }
  if (SOUND_ANCHORS.includes(anchor)) {
    return "sounds";
  }
  if (PLUGIN_ANCHORS.includes(anchor)) {
    return "plugins";
  }
  if (MARKET_ANCHORS.includes(anchor)) {
    return "market";
  }
  return CREATION_ANCHORS.includes(anchor) ? "creations" : "appearance";
}
