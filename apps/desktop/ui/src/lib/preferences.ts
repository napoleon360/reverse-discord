import type {
  Id,
  NotificationLevel,
  NotificationScope,
  NotificationSetting,
  NotificationTarget,
  ThemeName,
  UiSettings,
  UserSettings,
  UserSettingsPatch,
} from "./api";
import type { StreamerSync } from "./streamerSync";

import { DEFAULT_LEVEL, findSetting, sameTarget } from "./notifyRule";
import type { PresenceChoice } from "./notifyRule";

export { DEFAULT_LEVEL, findSetting, isMuted, notificationDecision, sameTarget } from "./notifyRule";
export type { NotifyContext, NotifyDecision, PresenceChoice } from "./notifyRule";

export type LevelChoice = NotificationLevel | "default";

export type MuteChoice = { id: string; label: string; seconds: number | null };

export type Inherited = {
  level: NotificationLevel;
  suppress: boolean;
  source: NotificationScope | null;
};

export const MUTED_FOREVER = 32_503_680_000;
export const PTT_RELEASE_MAX = 500;
export const PTT_RELEASE_STEP = 10;
export const VAD_THRESHOLD_MAX = 0.2;
import { isAccent } from "./accent";
import { isTheme } from "./appearance";
import { readFolders } from "./guildFolders";
import { readUserVolumes } from "./volumeSync";

export const VAD_THRESHOLD_STEP = 0.005;

const APP_ICON_CHOICES = ["classic", "aurora", "ember", "forest", "night", "petal"] as const;
const TYPING_CHOICES = ["dots", "wave", "bar", "keyboard"] as const;

export const DEFAULT_UI: UiSettings = {
  theme: "dark",
  font_scale: 100,
  ptt_enabled: false,
  ptt_key: "Backquote",
  ptt_release_ms: 200,
  vad_threshold: 0.02,
  accent_color: null,
  dm_privacy: "guild_members",
  friend_request_privacy: "everyone",
  dnd_allow_close_friends: true,
  receive_system_announcements: true,
  onboarding_completed: true,
  data_saver_mode: false,
  friend_online_alerts: true,
  missed_digest: true,
  updated_at: null,
};

export const DEFAULT_SETTINGS: UserSettings = { ui: DEFAULT_UI, notifications: [] };

export const LEVEL_LABELS: Readonly<Record<NotificationLevel, string>> = {
  all: "Tous les messages",
  mentions: "Mentions seulement",
  nothing: "Rien",
};

export const SCOPE_LABELS: Readonly<Record<NotificationScope, string>> = {
  global: "réglage global",
  guild: "réglage du serveur",
  channel: "réglage du salon",
  dm: "réglage de la conversation",
};

export const MUTE_CHOICES: readonly MuteChoice[] = [
  { id: "15m", label: "15 minutes", seconds: 15 * 60 },
  { id: "1h", label: "1 heure", seconds: 60 * 60 },
  { id: "8h", label: "8 heures", seconds: 8 * 60 * 60 },
  { id: "24h", label: "24 heures", seconds: 24 * 60 * 60 },
  { id: "forever", label: "Jusqu'à réactivation", seconds: null },
];

export const PRESENCE_LABELS: Readonly<Record<PresenceChoice, string>> = {
  online: "En ligne",
  idle: "Absent",
  dnd: "Ne pas déranger",
  offline: "Invisible",
};

const LEVELS: readonly string[] = ["all", "mentions", "nothing"];
const SCOPES: readonly string[] = ["global", "guild", "channel", "dm"];
const SCOPE_ORDER: Readonly<Record<NotificationScope, number>> = { global: 0, guild: 1, channel: 2, dm: 3 };
const PTT_KEY = /^[A-Za-z0-9]{1,32}$/;
const DECIMAL_ID = /^\d{1,20}$/;
const FONT_SCALES: readonly number[] = [90, 100, 110, 125];

function record(value: unknown): Record<string, unknown> | null {
  return typeof value === "object" && value !== null ? (value as Record<string, unknown>) : null;
}

function finite(value: unknown): number | null {
  return typeof value === "number" && Number.isFinite(value) ? value : null;
}

export function isPttKey(value: unknown): value is string {
  return typeof value === "string" && PTT_KEY.test(value);
}

export function isPresenceChoice(value: unknown): value is PresenceChoice {
  return value === "online" || value === "idle" || value === "dnd" || value === "offline";
}

function readUi(value: unknown): UiSettings {
  const payload = record(value);
  if (payload === null) {
    return DEFAULT_UI;
  }
  const theme: ThemeName = isTheme(payload.theme) ? payload.theme : DEFAULT_UI.theme;
  const scale = finite(payload.font_scale);
  const release = finite(payload.ptt_release_ms);
  const threshold = finite(payload.vad_threshold);
  const updated = finite(payload.updated_at);
  return {
    theme,
    font_scale: scale !== null && FONT_SCALES.includes(scale) ? scale : DEFAULT_UI.font_scale,
    ptt_enabled: payload.ptt_enabled === true,
    ptt_key: isPttKey(payload.ptt_key) ? payload.ptt_key : DEFAULT_UI.ptt_key,
    ptt_release_ms:
      release !== null && release >= 0 && release <= PTT_RELEASE_MAX
        ? Math.round(release)
        : DEFAULT_UI.ptt_release_ms,
    vad_threshold:
      threshold !== null && threshold >= 0 && threshold <= 1 ? threshold : DEFAULT_UI.vad_threshold,
    accent_color: isAccent(payload.accent_color) ? payload.accent_color : null,
    dm_privacy:
      payload.dm_privacy === "everyone" || payload.dm_privacy === "friends_only"
        ? payload.dm_privacy
        : "guild_members",
    friend_request_privacy:
      payload.friend_request_privacy === "guild_members" || payload.friend_request_privacy === "none"
        ? payload.friend_request_privacy
        : "everyone",
    dnd_allow_close_friends: payload.dnd_allow_close_friends !== false,
    receive_system_announcements: payload.receive_system_announcements !== false,
    onboarding_completed: payload.onboarding_completed !== false,
    data_saver_mode: payload.data_saver_mode === true,
    friend_online_alerts: payload.friend_online_alerts !== false,
    missed_digest: payload.missed_digest !== false,
    streamer_mode: record(payload.streamer_mode) as StreamerSync | null,
    guild_folders: readFolders(payload.guild_folders),
    user_volumes: readUserVolumes(payload.user_volumes),
    avatar_motion:
      payload.avatar_motion === "always" || payload.avatar_motion === "hover" ? payload.avatar_motion : null,
    app_icon: APP_ICON_CHOICES.find((icon) => icon === payload.app_icon) ?? null,
    typing_indicator: TYPING_CHOICES.find((style) => style === payload.typing_indicator) ?? null,
    updated_at: updated,
  };
}

function readSetting(value: unknown): NotificationSetting | null {
  const payload = record(value);
  if (payload === null) {
    return null;
  }
  const scope = payload.scope;
  const level = payload.level;
  if (typeof scope !== "string" || !SCOPES.includes(scope)) {
    return null;
  }
  if (typeof level !== "string" || !LEVELS.includes(level)) {
    return null;
  }
  const rawId = payload.scope_id;
  const scopeId = typeof rawId === "string" && DECIMAL_ID.test(rawId) ? rawId : null;
  if ((scope === "global") !== (scopeId === null)) {
    return null;
  }
  const until = finite(payload.muted_until);
  return {
    scope: scope as NotificationScope,
    scope_id: scopeId,
    level: level as NotificationLevel,
    muted_until: until,
    suppress_everyone: payload.suppress_everyone === true,
  };
}

function compareSettings(left: NotificationTarget, right: NotificationTarget): number {
  const order = SCOPE_ORDER[left.scope] - SCOPE_ORDER[right.scope];
  if (order !== 0) {
    return order;
  }
  const a = left.scope_id ?? "";
  const b = right.scope_id ?? "";
  return a.length - b.length || (a < b ? -1 : a > b ? 1 : 0);
}

export function readSettings(value: unknown): UserSettings | null {
  const payload = record(value);
  if (payload === null) {
    return null;
  }
  const listed = Array.isArray(payload.notifications) ? payload.notifications : [];
  const notifications: NotificationSetting[] = [];
  for (const entry of listed) {
    const setting = readSetting(entry);
    if (setting !== null) {
      notifications.push(setting);
    }
  }
  return { ui: readUi(payload.ui), notifications: notifications.sort(compareSettings) };
}

export function inheritedLevel(
  settings: UserSettings,
  scope: NotificationScope,
  guildId: Id | null,
): Inherited {
  if (scope === "channel" && guildId !== null) {
    const guild = findSetting(settings, "guild", guildId);
    if (guild !== null) {
      return { level: guild.level, suppress: guild.suppress_everyone, source: "guild" };
    }
  }
  if (scope !== "global") {
    const global = findSetting(settings, "global", null);
    if (global !== null) {
      return { level: global.level, suppress: global.suppress_everyone, source: "global" };
    }
  }
  return { level: DEFAULT_LEVEL, suppress: false, source: null };
}

export function nextMuteExpiry(settings: UserSettings, now: number): number | null {
  let next: number | null = null;
  for (const entry of settings.notifications) {
    const until = entry.muted_until;
    if (until !== null && until > now && until < MUTED_FOREVER && (next === null || until < next)) {
      next = until;
    }
  }
  return next;
}

export function applyPatch(settings: UserSettings, patch: UserSettingsPatch): UserSettings {
  const ui = patch.ui === undefined ? settings.ui : { ...settings.ui, ...patch.ui };
  let notifications = settings.notifications;
  for (const target of patch.reset ?? []) {
    notifications = notifications.filter((entry) => !sameTarget(entry, target));
  }
  for (const setting of patch.notifications ?? []) {
    notifications = [...notifications.filter((entry) => !sameTarget(entry, setting)), setting];
  }
  return { ui, notifications: [...notifications].sort(compareSettings) };
}

export function mergePatches(first: UserSettingsPatch, second: UserSettingsPatch): UserSettingsPatch {
  const merged: UserSettingsPatch = {};
  if (first.ui !== undefined || second.ui !== undefined) {
    merged.ui = { ...first.ui, ...second.ui };
  }
  const touched = (target: NotificationTarget): boolean =>
    (second.notifications ?? []).some((entry) => sameTarget(entry, target)) ||
    (second.reset ?? []).some((entry) => sameTarget(entry, target));
  const notifications = [
    ...(first.notifications ?? []).filter((entry) => !touched(entry)),
    ...(second.notifications ?? []),
  ];
  const reset = [...(first.reset ?? []).filter((entry) => !touched(entry)), ...(second.reset ?? [])];
  if (notifications.length > 0) {
    merged.notifications = notifications;
  }
  if (reset.length > 0) {
    merged.reset = reset;
  }
  return merged;
}

export function sameSettings(left: UserSettings, right: UserSettings): boolean {
  const ui = (value: UiSettings): string =>
    JSON.stringify([
      value.theme,
      value.font_scale,
      value.ptt_enabled,
      value.ptt_key,
      value.ptt_release_ms,
      value.vad_threshold,
      value.accent_color ?? null,
      value.dm_privacy,
      value.friend_request_privacy,
      value.dnd_allow_close_friends !== false,
      value.receive_system_announcements !== false,
      value.onboarding_completed !== false,
      value.data_saver_mode === true,
      value.friend_online_alerts !== false,
      value.missed_digest !== false,
      value.streamer_mode ?? null,
      value.guild_folders ?? [],
      Object.entries(value.user_volumes ?? {}).sort(([left], [right]) => left.localeCompare(right)),
      value.avatar_motion ?? null,
      value.app_icon ?? null,
      value.typing_indicator ?? null,
    ]);
  return (
    ui(left.ui) === ui(right.ui) &&
    JSON.stringify(left.notifications) === JSON.stringify(right.notifications)
  );
}

export function muteEnd(choice: MuteChoice, now: number): number {
  return choice.seconds === null ? MUTED_FOREVER : Math.min(now + choice.seconds, MUTED_FOREVER);
}
