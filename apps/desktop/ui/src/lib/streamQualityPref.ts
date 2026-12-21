import type { StreamQuality } from "./api";

export type ViewerQuality = "auto" | "high" | "medium" | "data_saver";

export const VIEWER_QUALITIES: readonly ViewerQuality[] = ["auto", "high", "medium", "data_saver"];

export const VIEWER_QUALITY_LABELS: Record<ViewerQuality, string> = {
  auto: "Auto",
  high: "Haute",
  medium: "Moyenne",
  data_saver: "Économie de données",
};

export const VIEWER_QUALITY_HINTS: Record<ViewerQuality, string> = {
  auto: "Suit votre connexion : monte prudemment, redescend vite",
  high: "Toujours la meilleure couche envoyée par le diffuseur",
  medium: "Couche intermédiaire, environ 720p",
  data_saver: "Couche la plus légère, environ 360p",
};

const KEY = "rcord.streamQuality";

type Storage = Pick<globalThis.Storage, "getItem" | "setItem">;

function storage(): Storage | null {
  try {
    return typeof localStorage === "undefined" ? null : localStorage;
  } catch {
    return null;
  }
}

export function viewerQuality(value: unknown): ViewerQuality | null {
  return VIEWER_QUALITIES.find((quality) => quality === value) ?? null;
}

export function shownQuality(quality: StreamQuality): ViewerQuality {
  if (quality === "data_saver" || quality === "medium" || quality === "high") {
    return quality;
  }
  if (quality === "720p30" || quality === "720p60") {
    return "medium";
  }
  return quality === "auto" ? "auto" : "high";
}

function keyOf(selfId: string | null): string | null {
  return selfId === null || !/^\d{1,20}$/.test(selfId) ? null : `${KEY}.${selfId}`;
}

export function preferredQuality(selfId: string | null, store: Storage | null = storage()): ViewerQuality {
  const key = keyOf(selfId);
  if (key === null || store === null) {
    return "auto";
  }
  try {
    return viewerQuality(store.getItem(key)) ?? "auto";
  } catch {
    return "auto";
  }
}

export function rememberQuality(selfId: string | null, quality: ViewerQuality, store: Storage | null = storage()): boolean {
  const key = keyOf(selfId);
  if (key === null || store === null) {
    return false;
  }
  try {
    store.setItem(key, quality);
    return true;
  } catch {
    return false;
  }
}
