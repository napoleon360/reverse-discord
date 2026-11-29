export const OVERLAY_EVENT = "rcord:overlay";
export const OVERLAY_NOTICE_EVENT = "rcord:overlay-notice";
export const OVERLAY_TONES = 8;
export const OVERLAY_MAX_USERS = 25;
export const NOTICE_LIFETIME_MS = 5_000;
export const NOTICES_MAX = 3;
export const DEFAULT_LOCK_SHORTCUT = "Alt+Backquote";

export type AvatarSize = "large" | "small";
export type NameMode = "always" | "speaking" | "never";
export type UserMode = "always" | "speaking";
export type NoticeKind = "message" | "welcome" | "go_live" | "game_activity" | "playing";
export type ShortcutIssue = "invalid" | "modifier-only" | "needs-modifier" | "reserved";

export type OverlayWidgets = {
  voice: boolean;
  quick_actions: boolean;
  notifications: boolean;
  activity: boolean;
  video: boolean;
  streams: boolean;
};

export type VoiceWidget = { avatar_size: AvatarSize; names: NameMode; users: UserMode; max_users: number };

export type OverlayNotifications = {
  messages: boolean;
  welcome: boolean;
  go_live: boolean;
  game_activity: boolean;
  playing: boolean;
};

export type OverlayRow = {
  id: string;
  name: string;
  avatar: string | null;
  speaking: boolean;
  muted: boolean;
  deafened: boolean;
  whispering: boolean;
  streaming: boolean;
  video: boolean;
};

export type ShownRow = OverlayRow & { showName: boolean };

export type OverlaySnapshot = {
  locked: boolean;
  clickable: boolean;
  shortcut: string | null;
  widgets: OverlayWidgets;
  voice: VoiceWidget;
  channel: string | null;
  selfMuted: boolean;
  selfDeafened: boolean;
  activity: string | null;
  participants: OverlayRow[];
};

export type OverlayNotice = { kind: NoticeKind; title: string; body: string; avatar: string | null };

export const DEFAULT_WIDGETS: OverlayWidgets = {
  voice: true,
  quick_actions: true,
  notifications: true,
  activity: true,
  video: false,
  streams: true,
};

export const DEFAULT_VOICE: VoiceWidget = { avatar_size: "large", names: "always", users: "always", max_users: 0 };

export const DEFAULT_NOTIFICATIONS: OverlayNotifications = {
  messages: true,
  welcome: true,
  go_live: true,
  game_activity: false,
  playing: true,
};

export const NOTICE_KINDS: readonly NoticeKind[] = ["message", "welcome", "go_live", "game_activity", "playing"];

const MODIFIERS = ["Ctrl", "Alt", "Shift", "Meta"];
const COMMANDING = ["Ctrl", "Alt", "Meta"];
const RESERVED = ["Escape", "Tab", "Enter", "Space", "Backspace"];
const KEY_LABELS: Readonly<Record<string, string>> = {
  Backquote: "`",
  Shift: "Maj",
  Meta: "Win",
  Space: "Espace",
  Minus: "-",
  Equal: "=",
  BracketLeft: "[",
  BracketRight: "]",
  Semicolon: ";",
  Quote: "'",
  Backslash: "\\",
  Comma: ",",
  Period: ".",
  Slash: "/",
};

function flag(value: unknown): boolean {
  return value === true;
}

function record(value: unknown): Record<string, unknown> {
  return typeof value === "object" && value !== null ? (value as Record<string, unknown>) : {};
}

function text(value: unknown): string | null {
  return typeof value === "string" && value.trim() !== "" ? value : null;
}

function oneOf<T extends string>(value: unknown, allowed: readonly T[], fallback: T): T {
  return typeof value === "string" && (allowed as readonly string[]).includes(value) ? (value as T) : fallback;
}

function readRow(value: unknown): OverlayRow | null {
  if (typeof value !== "object" || value === null) {
    return null;
  }
  const entry = value as Record<string, unknown>;
  if (typeof entry.id !== "string" || typeof entry.name !== "string") {
    return null;
  }
  return {
    id: entry.id,
    name: entry.name,
    avatar: typeof entry.avatar === "string" ? entry.avatar : null,
    speaking: flag(entry.speaking),
    muted: flag(entry.muted),
    deafened: flag(entry.deafened),
    whispering: flag(entry.whispering),
    streaming: flag(entry.streaming),
    video: flag(entry.video),
  };
}

export function readWidgets(value: unknown): OverlayWidgets {
  const raw = record(value);
  const widgets = { ...DEFAULT_WIDGETS };
  for (const key of Object.keys(widgets) as (keyof OverlayWidgets)[]) {
    if (typeof raw[key] === "boolean") {
      widgets[key] = raw[key] as boolean;
    }
  }
  return widgets;
}

export function readVoice(value: unknown): VoiceWidget {
  const raw = record(value);
  const max = typeof raw.max_users === "number" && Number.isFinite(raw.max_users) ? Math.round(raw.max_users) : 0;
  return {
    avatar_size: oneOf(raw.avatar_size, ["large", "small"], DEFAULT_VOICE.avatar_size),
    names: oneOf(raw.names, ["always", "speaking", "never"], DEFAULT_VOICE.names),
    users: oneOf(raw.users, ["always", "speaking"], DEFAULT_VOICE.users),
    max_users: Math.min(Math.max(max, 0), OVERLAY_MAX_USERS),
  };
}

export function readNotifications(value: unknown): OverlayNotifications {
  const raw = record(value);
  const notifications = { ...DEFAULT_NOTIFICATIONS };
  for (const key of Object.keys(notifications) as (keyof OverlayNotifications)[]) {
    if (typeof raw[key] === "boolean") {
      notifications[key] = raw[key] as boolean;
    }
  }
  return notifications;
}

export function readSnapshot(value: unknown): OverlaySnapshot {
  const entry = record(value);
  const rows = Array.isArray(entry.participants) ? entry.participants : [];
  return {
    locked: entry.locked !== false,
    clickable: entry.clickable !== false,
    shortcut: text(entry.shortcut),
    widgets: readWidgets(entry.widgets),
    voice: readVoice(entry.voice),
    channel: text(entry.channel),
    selfMuted: flag(entry.self_muted),
    selfDeafened: flag(entry.self_deafened),
    activity: text(entry.activity),
    participants: rows.map(readRow).filter((row): row is OverlayRow => row !== null),
  };
}

export function readNotice(value: unknown): OverlayNotice | null {
  const entry = record(value);
  const title = text(entry.title);
  if (title === null || typeof entry.kind !== "string" || !(NOTICE_KINDS as readonly string[]).includes(entry.kind)) {
    return null;
  }
  return {
    kind: entry.kind as NoticeKind,
    title,
    body: typeof entry.body === "string" ? entry.body : "",
    avatar: text(entry.avatar),
  };
}

export function visibleRows(rows: readonly OverlayRow[], voice: VoiceWidget): { shown: ShownRow[]; hidden: number } {
  const listed = voice.users === "speaking" ? rows.filter((row) => row.speaking) : [...rows];
  const capped = voice.max_users > 0 ? listed.slice(0, voice.max_users) : listed;
  return {
    shown: capped.map((row) => ({
      ...row,
      showName: voice.names === "always" || (voice.names === "speaking" && row.speaking),
    })),
    hidden: listed.length - capped.length,
  };
}

export function streamingRows(rows: readonly OverlayRow[]): OverlayRow[] {
  return rows.filter((row) => row.streaming);
}

export function cameraRows(rows: readonly OverlayRow[]): OverlayRow[] {
  return rows.filter((row) => row.video);
}

export function lockShortcutIssue(spec: string | null): ShortcutIssue | null {
  if (spec === null) {
    return null;
  }
  const parts = spec.split("+");
  const key = parts.pop() ?? "";
  if (key === "" || parts.some((part) => part === "")) {
    return "invalid";
  }
  const seen = new Set<string>();
  for (const part of parts) {
    if (!MODIFIERS.includes(part) || seen.has(part)) {
      return "invalid";
    }
    seen.add(part);
  }
  if (MODIFIERS.includes(key)) {
    return "modifier-only";
  }
  if (key.length > 24 || !/^[A-Za-z0-9]+$/.test(key)) {
    return "invalid";
  }
  const commanded = [...seen].some((part) => COMMANDING.includes(part));
  if (RESERVED.includes(key) && !commanded) {
    return "reserved";
  }
  const bare = /^(F([1-9]|1\d|2[0-4])|Numpad.+|Pause|ScrollLock|Insert)$/.test(key);
  if (!commanded && !bare) {
    return "needs-modifier";
  }
  return null;
}

export function shortcutLabel(spec: string | null): string {
  if (spec === null) {
    return "Aucun";
  }
  return spec
    .split("+")
    .map((part) => KEY_LABELS[part] ?? (part.startsWith("Key") && part.length === 4 ? part.slice(3) : part.replace(/^Digit/, "")))
    .join(" + ");
}

export function initialsOf(name: string): string {
  const letters = name
    .split(/\s+/)
    .filter((word) => word !== "")
    .slice(0, 2)
    .map((word) => Array.from(word)[0]?.toUpperCase() ?? "")
    .join("");
  return letters === "" ? "?" : letters;
}

export function toneOf(id: string): number {
  let hash = 0;
  for (const character of id) {
    hash = (hash * 31 + character.charCodeAt(0)) % 9973;
  }
  return hash % OVERLAY_TONES;
}

export function describeRow(row: OverlayRow): string {
  const parts = [row.name];
  if (row.speaking) {
    parts.push("parle");
  }
  if (row.muted) {
    parts.push("micro coupé");
  }
  if (row.deafened) {
    parts.push("sourdine");
  }
  if (row.whispering) {
    parts.push("chuchote");
  }
  if (row.streaming) {
    parts.push("en direct");
  }
  if (row.video) {
    parts.push("caméra allumée");
  }
  return parts.join(", ");
}
