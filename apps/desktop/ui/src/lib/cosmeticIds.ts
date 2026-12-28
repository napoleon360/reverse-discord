import { writable } from "svelte/store";

export type CosmeticTheme = { primary: number; accent: number };

export type NameFont = "default" | "mono" | "serif" | "condensed" | "rounded";

export type NameStyle = { font: NameFont; color?: number; gradient?: number };

export type CustomDecoration = { id: string; url: string; still_url: string; animated: boolean };

export type WornTag = { guild_id: string; text: string; badge: string; color: number };

export type Cosmetics = {
  theme?: CosmeticTheme;
  avatar_decoration?: string;
  profile_effect?: string;
  nameplate?: string;
  profile_frame?: string;
  display_name_style?: NameStyle;
  custom_decoration?: CustomDecoration;
  tag?: WornTag;
};

export const NAME_FONTS: readonly NameFont[] = ["default", "mono", "serif", "condensed", "rounded"];

export type ProfileMotionMode = "auto" | "reduce" | "full";

export type ProfileLook = { mode: ProfileMotionMode; chatDecorations: boolean; hideOthers: boolean };

const PLATES = "dusk lagoon forest ember aurora sakura cosmos slate circuit koi peaks meadow".split(" ");
const VEIL_PERCENTS: Readonly<Record<string, string>> = {
  dark: "44 72 70 54 72 66 72 68 60 72 72 68",
  light: "54 44 40 56 56 38 48 46 56 34 54 28",
  midnight_obsidian: "40 68 66 50 68 62 68 64 54 66 66 62",
  abyssal_cyan: "42 70 68 52 70 64 70 66 58 70 70 66",
  crimson_eclipse: "42 66 66 50 68 62 68 64 54 66 66 62",
  emerald_forest: "42 70 68 52 70 64 70 66 58 70 70 66",
};

export const PLATE_VEILS: Readonly<Record<string, Readonly<Record<string, number>>>> = Object.fromEntries(
  Object.entries(VEIL_PERCENTS).map(([theme, percents]) => [
    theme,
    Object.fromEntries(percents.split(" ").map((percent, index) => [PLATES[index], Number(percent) / 100])),
  ]),
);

export function plateVeilFor(theme: string, plate: string): number {
  return PLATE_VEILS[theme]?.[plate] ?? 0.9;
}

export const DECORATION_SCALE = 1.25;

const ID = /^[a-z][a-z_]{0,31}$/;
const DIGITS = /^\d{1,20}$/;
const TAG_TEXT = /^[A-Za-z0-9]{2,4}$/;
const TAG_BADGE = /^[a-z]{2,16}$/;
const ROOT = "/assets/cosmetics";

function colorOf(value: unknown): number | null {
  return typeof value === "number" && Number.isInteger(value) && value >= 0 && value <= 0xffffff ? value : null;
}

function idOf(value: unknown): string | undefined {
  return typeof value === "string" && ID.test(value) ? value : undefined;
}

function entryOf(value: unknown): Record<string, unknown> | null {
  return value !== null && typeof value === "object" && !Array.isArray(value) ? (value as Record<string, unknown>) : null;
}

function readStyle(value: unknown): NameStyle | undefined {
  const entry = entryOf(value);
  const font = NAME_FONTS.find((known) => known === entry?.font);
  if (entry === null || font === undefined) {
    return undefined;
  }
  const style: NameStyle = { font };
  const color = colorOf(entry.color);
  const gradient = colorOf(entry.gradient);
  if (color !== null) {
    style.color = color;
    if (gradient !== null) {
      style.gradient = gradient;
    }
  }
  return style;
}

function readCustom(value: unknown): CustomDecoration | undefined {
  const entry = entryOf(value);
  const id = entry?.id;
  if (entry === null || typeof id !== "string" || !DIGITS.test(id)) {
    return undefined;
  }
  const url = `/api/v1/decorations/${id}/image`;
  const still = `/api/v1/decorations/${id}/still`;
  return entry.url === url && entry.still_url === still
    ? { id, url, still_url: still, animated: entry.animated === true }
    : undefined;
}

function readTag(value: unknown): WornTag | undefined {
  const entry = entryOf(value);
  const color = colorOf(entry?.color);
  if (
    entry === null ||
    color === null ||
    typeof entry.guild_id !== "string" ||
    !DIGITS.test(entry.guild_id) ||
    typeof entry.text !== "string" ||
    !TAG_TEXT.test(entry.text) ||
    typeof entry.badge !== "string" ||
    !TAG_BADGE.test(entry.badge)
  ) {
    return undefined;
  }
  return { guild_id: entry.guild_id, text: entry.text, badge: entry.badge, color };
}

export function readWornTag(value: unknown): WornTag | undefined {
  return readTag(value);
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
  const frame = idOf(entry.profile_frame);
  if (frame !== undefined) {
    read.profile_frame = frame;
  }
  const style = readStyle(entry.display_name_style);
  if (style !== undefined) {
    read.display_name_style = style;
  }
  const custom = readCustom(entry.custom_decoration);
  if (custom !== undefined) {
    read.custom_decoration = custom;
  }
  const tag = readTag(entry.tag);
  if (tag !== undefined) {
    read.tag = tag;
  }
  return read;
}

export function tagBadgeUrl(badge: string): string | null {
  return TAG_BADGE.test(badge) ? `${ROOT}/tags/${badge}.svg` : null;
}

let served: (path: string) => string | null = (path) => path;

export function serveDecorationsWith(resolve: (path: string) => string | null): void {
  served = resolve;
}

export function decorationOf(cosmetics: Cosmetics | undefined, still: boolean): string | null {
  const custom = cosmetics?.custom_decoration;
  if (custom !== undefined) {
    return served(still || !custom.animated ? custom.still_url : custom.url);
  }
  const id = cosmetics?.avatar_decoration;
  return id === undefined ? null : decorationUrl(id, still);
}

const NAME_SURFACES: Readonly<Record<string, number>> = {
  dark: 0x30374a,
  light: 0xc6cbda,
  midnight_obsidian: 0x2a2848,
  abyssal_cyan: 0x174253,
  crimson_eclipse: 0x47202f,
  emerald_forest: 0x1c4733,
};

function linear(channel: number): number {
  const value = channel / 255;
  return value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4;
}

function luminance(color: number): number {
  return 0.2126 * linear((color >> 16) & 255) + 0.7152 * linear((color >> 8) & 255) + 0.0722 * linear(color & 255);
}

export function contrastOf(left: number, right: number): number {
  const [high, low] = [luminance(left), luminance(right)].sort((a, b) => b - a) as [number, number];
  return (high + 0.05) / (low + 0.05);
}

function mixed(color: number, toward: number, share: number): number {
  const channel = (shift: number): number =>
    Math.round(((color >> shift) & 255) * (1 - share) + toward * share) << shift;
  return channel(16) | channel(8) | channel(0);
}

export function readableNameColor(color: number, theme: string, minimum = 4.5): number {
  return readableNameGradient(color, color, theme, minimum)[0];
}

export function readableNameGradient(from: number, to: number, theme: string, minimum = 4.5): [number, number] {
  const surface = NAME_SURFACES[theme] ?? 0x30374a;
  const toward = luminance(surface) > 0.3 ? 0 : 255;
  for (let step = 0; step <= 20; step += 1) {
    const start = mixed(from, toward, step / 20);
    const end = mixed(to, toward, step / 20);
    let readable = true;
    for (let sample = 0; sample <= 16 && readable; sample += 1) {
      readable = contrastOf(blend(start, end, sample / 16), surface) >= minimum;
    }
    if (readable) {
      return [start, end];
    }
  }
  const extreme = toward === 0 ? 0 : 0xffffff;
  return [extreme, extreme];
}

function blend(from: number, to: number, share: number): number {
  const channel = (shift: number): number =>
    Math.round(((from >> shift) & 255) * (1 - share) + ((to >> shift) & 255) * share) << shift;
  return channel(16) | channel(8) | channel(0);
}

export type NameLook = { font: NameFont; color: string | null; gradient: string | null };

export function cssColor(color: number): string {
  return `#${color.toString(16).padStart(6, "0")}`;
}

export function nameLook(cosmetics: Cosmetics | undefined, theme: string, roleColored: boolean): NameLook | null {
  const style = cosmetics?.display_name_style;
  if (style === undefined) {
    return null;
  }
  if (roleColored || style.color === undefined) {
    return { font: style.font, color: null, gradient: null };
  }
  if (style.gradient === undefined) {
    return { font: style.font, color: cssColor(readableNameColor(style.color, theme)), gradient: null };
  }
  const [start, end] = readableNameGradient(style.color, style.gradient, theme);
  return { font: style.font, color: cssColor(start), gradient: cssColor(end) };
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

export function readProfileLook(raw: string | null): ProfileLook {
  let entry: Record<string, unknown> | null = null;
  try {
    entry = entryOf(JSON.parse(raw ?? "null"));
  } catch {
    entry = null;
  }
  const mode = entry?.mode === "reduce" || entry?.mode === "full" ? entry.mode : "auto";
  return { mode, chatDecorations: entry?.chatDecorations === true, hideOthers: entry?.hideOthers === true };
}

export const profileLook = writable<ProfileLook>(readProfileLook(null));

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
    delete merged.custom_decoration;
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
  const shown = shownCosmetics(cosmetics, look, own);
  const still = decorationOf(shown, true);
  const moving = decorationOf(shown, frozen);
  return still === null || moving === null ? null : { still, moving };
}
