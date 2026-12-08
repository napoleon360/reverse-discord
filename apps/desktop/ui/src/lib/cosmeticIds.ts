import { writable } from "svelte/store";

export type CosmeticTheme = { primary: number; accent: number };

export type Cosmetics = {
  theme?: CosmeticTheme;
  avatar_decoration?: string;
  profile_effect?: string;
  nameplate?: string;
};

export type ProfileMotionMode = "auto" | "reduce" | "full";

export type ProfileLook = { mode: ProfileMotionMode; chatDecorations: boolean; hideOthers: boolean };

export const PLATE_VEILS: Readonly<Record<string, Readonly<Record<string, number>>>> = {
  dark: {
    dusk: 0.44,
    lagoon: 0.72,
    forest: 0.7,
    ember: 0.54,
    aurora: 0.72,
    sakura: 0.66,
    cosmos: 0.72,
    slate: 0.68,
    circuit: 0.6,
    koi: 0.72,
    peaks: 0.72,
    meadow: 0.68,
  },
  light: {
    dusk: 0.54,
    lagoon: 0.44,
    forest: 0.4,
    ember: 0.56,
    aurora: 0.56,
    sakura: 0.38,
    cosmos: 0.48,
    slate: 0.46,
    circuit: 0.56,
    koi: 0.34,
    peaks: 0.54,
    meadow: 0.28,
  },
  midnight_obsidian: {
    dusk: 0.4,
    lagoon: 0.68,
    forest: 0.66,
    ember: 0.5,
    aurora: 0.68,
    sakura: 0.62,
    cosmos: 0.68,
    slate: 0.64,
    circuit: 0.54,
    koi: 0.66,
    peaks: 0.66,
    meadow: 0.62,
  },
  abyssal_cyan: {
    dusk: 0.42,
    lagoon: 0.7,
    forest: 0.68,
    ember: 0.52,
    aurora: 0.7,
    sakura: 0.64,
    cosmos: 0.7,
    slate: 0.66,
    circuit: 0.58,
    koi: 0.7,
    peaks: 0.7,
    meadow: 0.66,
  },
  crimson_eclipse: {
    dusk: 0.42,
    lagoon: 0.66,
    forest: 0.66,
    ember: 0.5,
    aurora: 0.68,
    sakura: 0.62,
    cosmos: 0.68,
    slate: 0.64,
    circuit: 0.54,
    koi: 0.66,
    peaks: 0.66,
    meadow: 0.62,
  },
  emerald_forest: {
    dusk: 0.42,
    lagoon: 0.7,
    forest: 0.68,
    ember: 0.52,
    aurora: 0.7,
    sakura: 0.64,
    cosmos: 0.7,
    slate: 0.66,
    circuit: 0.58,
    koi: 0.7,
    peaks: 0.7,
    meadow: 0.66,
  },
};

export function plateVeilFor(theme: string, plate: string): number {
  return PLATE_VEILS[theme]?.[plate] ?? 0.9;
}

export const DECORATION_SCALE = 1.25;

const ID = /^[a-z][a-z_]{0,31}$/;
const ROOT = "/assets/cosmetics";
const KEY = "rcord.profileLook";

function colorOf(value: unknown): number | null {
  return typeof value === "number" && Number.isInteger(value) && value >= 0 && value <= 0xffffff ? value : null;
}

function idOf(value: unknown): string | undefined {
  return typeof value === "string" && ID.test(value) ? value : undefined;
}

export function readCosmetics(raw: unknown): Cosmetics | undefined {
  if (raw === null || typeof raw !== "object" || Array.isArray(raw)) {
    return undefined;
  }
  const entry = raw as Record<string, unknown>;
  const theme = entry.theme !== null && typeof entry.theme === "object" ? (entry.theme as Record<string, unknown>) : null;
  const primary = colorOf(theme?.primary);
  const accent = colorOf(theme?.accent);
  const read: Cosmetics = {};
  if (primary !== null && accent !== null) {
    read.theme = { primary, accent };
  }
  const decoration = idOf(entry.avatar_decoration);
  const effect = idOf(entry.profile_effect);
  const nameplate = idOf(entry.nameplate);
  if (decoration !== undefined) {
    read.avatar_decoration = decoration;
  }
  if (effect !== undefined) {
    read.profile_effect = effect;
  }
  if (nameplate !== undefined) {
    read.nameplate = nameplate;
  }
  return read;
}

export function decorationUrl(id: string, still: boolean): string | null {
  return ID.test(id) ? `${ROOT}/decorations/${id}${still ? ".still" : ""}.svg` : null;
}

export function effectUrl(id: string, still: boolean): string | null {
  return ID.test(id) ? `${ROOT}/effects/${id}${still ? ".still" : ""}.svg` : null;
}

export function nameplateUrl(id: string): string | null {
  return ID.test(id) ? `${ROOT}/nameplates/${id}.svg` : null;
}

function storedLook(): ProfileLook {
  const fallback: ProfileLook = { mode: "auto", chatDecorations: false, hideOthers: false };
  try {
    const raw: unknown = JSON.parse(localStorage.getItem(KEY) ?? "null");
    if (raw === null || typeof raw !== "object") {
      return fallback;
    }
    const entry = raw as Record<string, unknown>;
    const mode = entry.mode === "reduce" || entry.mode === "full" ? entry.mode : "auto";
    return { mode, chatDecorations: entry.chatDecorations === true, hideOthers: entry.hideOthers === true };
  } catch {
    return fallback;
  }
}

export const profileLook = writable<ProfileLook>(storedLook());

export function setProfileLook(patch: Partial<ProfileLook>): void {
  profileLook.update((current) => {
    const next = { ...current, ...patch };
    try {
      localStorage.setItem(KEY, JSON.stringify(next));
    } catch {
      return next;
    }
    return next;
  });
}

export function memberCosmetics(base: Cosmetics | undefined, local: Cosmetics | null | undefined): Cosmetics | undefined {
  if (local === null || local === undefined) {
    return base;
  }
  const merged: Cosmetics = { ...base };
  if (local.theme !== undefined) {
    merged.theme = local.theme;
  }
  if (local.avatar_decoration !== undefined) {
    merged.avatar_decoration = local.avatar_decoration;
  }
  if (local.profile_effect !== undefined) {
    merged.profile_effect = local.profile_effect;
  }
  if (local.nameplate !== undefined) {
    merged.nameplate = local.nameplate;
  }
  return merged;
}

export function profileStill(look: ProfileLook, reduced: boolean): boolean {
  return look.mode === "reduce" || (look.mode === "auto" && reduced);
}

export function shownCosmetics(
  cosmetics: Cosmetics | undefined,
  look: ProfileLook,
  own: boolean,
): Cosmetics | undefined {
  return look.hideOthers && !own ? undefined : cosmetics;
}

export type CosmeticDraft = {
  theme: CosmeticTheme | null;
  avatar_decoration: string | null;
  profile_effect: string | null;
  nameplate: string | null;
};

export function draftOf(cosmetics: Cosmetics | null | undefined): CosmeticDraft {
  return {
    theme: cosmetics?.theme ?? null,
    avatar_decoration: cosmetics?.avatar_decoration ?? null,
    profile_effect: cosmetics?.profile_effect ?? null,
    nameplate: cosmetics?.nameplate ?? null,
  };
}

export function cosmeticsOf(draft: CosmeticDraft): Cosmetics {
  const shaped: Cosmetics = {};
  if (draft.theme !== null) {
    shaped.theme = draft.theme;
  }
  if (draft.avatar_decoration !== null) {
    shaped.avatar_decoration = draft.avatar_decoration;
  }
  if (draft.profile_effect !== null) {
    shaped.profile_effect = draft.profile_effect;
  }
  if (draft.nameplate !== null) {
    shaped.nameplate = draft.nameplate;
  }
  return shaped;
}

export type ChatDecoration = { still: string; moving: string };

export function chatDecoration(
  cosmetics: Cosmetics | undefined,
  look: ProfileLook,
  own: boolean,
  frozen: boolean,
): ChatDecoration | null {
  if (!look.chatDecorations) {
    return null;
  }
  const id = shownCosmetics(cosmetics, look, own)?.avatar_decoration;
  if (id === undefined) {
    return null;
  }
  const still = decorationUrl(id, true);
  const moving = decorationUrl(id, frozen);
  return still === null || moving === null ? null : { still, moving };
}
