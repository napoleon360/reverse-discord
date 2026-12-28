import type { Cosmetics, NameFont, NameStyle } from "./cosmeticIds";

export type IdentityDraft = {
  frame: string | null;
  nameStyle: NameStyle | null;
  tagGuildId: string | null;
  customDecoration: string | null;
};

export type BadgeLayout = { order: string[]; hidden: string[] };

export type WearableTag = { guild_id: string; guild_name: string; tag: { text: string; badge: string; color: number } };

export type InstanceDecoration = { id: string; name: string; url: string; still_url: string; animated: boolean };

export type EntranceChoice = { builtin: string } | { sound_id: string };

export const LOCKED_BADGE_KEYS: readonly string[] = ["system", "official", "bot", "instance_admin", "guild_moderator"];

export const PERSONAL_BADGE_KEYS: readonly string[] = [
  "active_developer",
  "long_time_member",
  "founder",
  "pioneer",
  "seniority",
  "voice_hours",
  "stream_hours",
  "game_hours",
  "game_wins",
  "guild_supporter",
];

const HEX = /^#[0-9a-f]{6}$/i;

export function hexOf(color: number): string {
  return `#${(color & 0xffffff).toString(16).padStart(6, "0")}`;
}

export function colorFromHex(raw: string): number | null {
  return HEX.test(raw) ? Number.parseInt(raw.slice(1), 16) : null;
}

export function identityDraftOf(cosmetics: Cosmetics | null | undefined): IdentityDraft {
  return {
    frame: cosmetics?.profile_frame ?? null,
    nameStyle: cosmetics?.display_name_style ?? null,
    tagGuildId: cosmetics?.tag?.guild_id ?? null,
    customDecoration: cosmetics?.custom_decoration?.id ?? null,
  };
}

function sameStyle(left: NameStyle | null, right: NameStyle | null): boolean {
  return (
    left?.font === right?.font && left?.color === right?.color && left?.gradient === right?.gradient
  );
}

function styleBody(style: NameStyle | null): Record<string, string> | null {
  if (style === null || (style.font === "default" && style.color === undefined)) {
    return null;
  }
  const body: Record<string, string> = { font: style.font };
  if (style.color !== undefined) {
    body.color = hexOf(style.color);
    if (style.gradient !== undefined) {
      body.gradient = hexOf(style.gradient);
    }
  }
  return body;
}

export function identityPatch(before: IdentityDraft, after: IdentityDraft): Record<string, unknown> {
  const patch: Record<string, unknown> = {};
  if (before.frame !== after.frame) {
    patch.profile_frame = after.frame;
  }
  if (!sameStyle(before.nameStyle, after.nameStyle)) {
    patch.display_name_style = styleBody(after.nameStyle);
  }
  if (before.tagGuildId !== after.tagGuildId) {
    patch.active_tag_guild_id = after.tagGuildId;
  }
  if (before.customDecoration !== after.customDecoration) {
    patch.custom_decoration_id = after.customDecoration;
  }
  return patch;
}

export function styled(style: NameStyle | null, change: { font?: NameFont; color?: number | null; gradient?: number | null }): NameStyle | null {
  const font = change.font ?? style?.font ?? "default";
  const color = change.color === undefined ? style?.color : (change.color ?? undefined);
  const gradient = color === undefined ? undefined : change.gradient === undefined ? style?.gradient : (change.gradient ?? undefined);
  if (font === "default" && color === undefined) {
    return null;
  }
  const next: NameStyle = { font };
  if (color !== undefined) {
    next.color = color;
    if (gradient !== undefined) {
      next.gradient = gradient;
    }
  }
  return next;
}

export function arrangedKeys(owned: readonly string[], layout: BadgeLayout): string[] {
  const personal = owned.filter((key) => PERSONAL_BADGE_KEYS.includes(key));
  const rank = (key: string): number => {
    const index = layout.order.indexOf(key);
    return index === -1 ? layout.order.length + personal.indexOf(key) : index;
  };
  return [...personal].sort((left, right) => rank(left) - rank(right));
}

export function movedKey(order: readonly string[], key: string, delta: -1 | 1): string[] {
  const index = order.indexOf(key);
  const target = index + delta;
  if (index === -1 || target < 0 || target >= order.length) {
    return [...order];
  }
  const next = [...order];
  const [moved] = next.splice(index, 1);
  next.splice(target, 0, moved as string);
  return next;
}

export function toggledHidden(hidden: readonly string[], key: string, hide: boolean): string[] {
  if (!PERSONAL_BADGE_KEYS.includes(key)) {
    return [...hidden];
  }
  const rest = hidden.filter((entry) => entry !== key);
  return hide ? [...rest, key] : rest;
}

export function readLayout(raw: unknown): BadgeLayout {
  const entry = raw !== null && typeof raw === "object" ? (raw as Record<string, unknown>) : {};
  const keys = (value: unknown): string[] =>
    Array.isArray(value)
      ? value.filter((key): key is string => typeof key === "string" && PERSONAL_BADGE_KEYS.includes(key))
      : [];
  return { order: keys(entry.order), hidden: keys(entry.hidden) };
}

export function readEntrance(raw: unknown): EntranceChoice | null {
  const entry = raw !== null && typeof raw === "object" ? (raw as Record<string, unknown>) : null;
  if (entry === null) {
    return null;
  }
  if (typeof entry.builtin === "string" && entry.builtin !== "") {
    return { builtin: entry.builtin };
  }
  return typeof entry.sound_id === "string" && /^\d{1,20}$/.test(entry.sound_id) ? { sound_id: entry.sound_id } : null;
}

export function entranceKey(choice: EntranceChoice | null): string {
  if (choice === null) {
    return "none";
  }
  return "builtin" in choice ? `builtin:${choice.builtin}` : `sound:${choice.sound_id}`;
}

export function entranceOfKey(key: string): EntranceChoice | null {
  if (key.startsWith("builtin:")) {
    return { builtin: key.slice(8) };
  }
  if (key.startsWith("sound:")) {
    return { sound_id: key.slice(6) };
  }
  return null;
}
