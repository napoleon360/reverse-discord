import { writable } from "svelte/store";
import type { LookKey } from "./look";

type Cleared = { label: string; keys: readonly LookKey[] };

export const CLEARED: readonly Cleared[] = [
  { label: "Image de fond, couleurs, police et arrondis", keys: ["rcord.customCss.guided", "rcord.customCss.wallpaper"] },
  {
    label: "Thèmes et CSS personnalisé",
    keys: ["rcord.customCss.compiled", "rcord.customCss.version", "rcord.customCss.mods", "rcord.customCss.revision"],
  },
  { label: "Packs de sons", keys: ["rcord.mods.soundPacks", "rcord.mods.revision"] },
  {
    label: "Mods et leurs données",
    keys: ["rcord.plugins.on", "rcord.plugins.revision", "rcord.plugins.run", "rcord.market.installed", "rcord.market.view"],
  },
  { label: "Image de fond de votre caméra", keys: ["rcord.cameraBackdrop"] },
  { label: "Aspect de l'échiquier et de la table de poker", keys: ["rcord.chess.prefs", "rcord.poker.prefs"] },
];

export const CLEAR_KEEPS: readonly LookKey[] = [
  "rcord.appearance",
  "rcord.avatarMotion",
  "rcord.appIcon",
  "rcord.typingIndicator",
  "rcord.display",
  "rcord.profileLook",
];

export const lookClears = writable(0);
