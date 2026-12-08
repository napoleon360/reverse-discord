import type {
  Id,
  NotificationLevel,
  NotificationScope,
  NotificationSetting,
  NotificationTarget,
  UserSettings,
} from "./api";
import type { SoundId } from "./audio/soundManifest";

export type PresenceChoice = "online" | "idle" | "dnd" | "offline";

export type NotifyContext =
  | { kind: "dm"; dmId?: Id; silent?: boolean }
  | {
      kind: "channel";
      guildId: Id | null;
      channelId: Id;
      personal: boolean;
      role: boolean;
      everyone: boolean;
      silent?: boolean;
    };

export type NotifyDecision = "silent" | "normal" | "vip";

export const DEFAULT_LEVEL: NotificationLevel = "mentions";

export function sameTarget(left: NotificationTarget, right: NotificationTarget): boolean {
  return left.scope === right.scope && (left.scope_id ?? null) === (right.scope_id ?? null);
}

export function findSetting(
  settings: UserSettings,
  scope: NotificationScope,
  scopeId: Id | null,
): NotificationSetting | null {
  const target: NotificationTarget = { scope, scope_id: scope === "global" ? null : scopeId };
  return settings.notifications.find((entry) => sameTarget(entry, target)) ?? null;
}

export function isMuted(setting: NotificationSetting | null, now: number): boolean {
  return setting !== null && setting.muted_until !== null && setting.muted_until > now;
}

function passesSettings(settings: UserSettings, context: NotifyContext, now: number): boolean {
  const global = findSetting(settings, "global", null);
  if (isMuted(global, now)) {
    return false;
  }
  if (context.kind === "dm") {
    return (
      !isMuted(findSetting(settings, "dm", context.dmId ?? null), now) &&
      (global === null || global.level !== "nothing")
    );
  }
  const guild = context.guildId === null ? null : findSetting(settings, "guild", context.guildId);
  const channel = findSetting(settings, "channel", context.channelId);
  if (isMuted(guild, now) || isMuted(channel, now)) {
    return false;
  }
  const decisive = channel ?? guild ?? global;
  const level = decisive?.level ?? DEFAULT_LEVEL;
  const suppress = decisive?.suppress_everyone ?? false;
  if (level === "nothing") {
    return false;
  }
  if (level === "all") {
    return true;
  }
  return context.personal || context.role || (context.everyone && !suppress);
}

export function closeFriendsBypass(settings: UserSettings): boolean {
  return settings.ui.dnd_allow_close_friends !== false;
}

export function directlyAddressed(context: NotifyContext): boolean {
  return context.kind === "dm" || context.personal;
}

export function notificationDecision(
  settings: UserSettings,
  status: PresenceChoice,
  context: NotifyContext,
  now: number,
  closeFriend: boolean,
): NotifyDecision {
  if (context.silent === true) {
    return "silent";
  }
  if (status === "dnd") {
    if (!closeFriend || !closeFriendsBypass(settings) || !directlyAddressed(context)) {
      return "silent";
    }
    return passesSettings(settings, context, now) ? "vip" : "silent";
  }
  return passesSettings(settings, context, now) ? "normal" : "silent";
}

export function reminderDecision(
  settings: UserSettings,
  status: PresenceChoice,
  now: number,
): NotifyDecision {
  if (status === "dnd" || isMuted(findSetting(settings, "global", null), now)) {
    return "silent";
  }
  return "normal";
}

export function alertSound(decision: NotifyDecision, mentioned = false): SoundId | null {
  if (decision === "vip") {
    return "chat.vip";
  }
  if (decision !== "normal") {
    return null;
  }
  return mentioned ? "chat.mention" : "chat.message";
}
