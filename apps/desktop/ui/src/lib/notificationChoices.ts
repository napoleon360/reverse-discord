import type { Id, NotificationLevel, NotificationScope, UserSettings } from "./api";
import { DEFAULT_LEVEL, findSetting } from "./notifyRule";
import { MUTED_FOREVER } from "./preferences";
import type { Inherited, MuteChoice } from "./preferences";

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

export function muteEnd(choice: MuteChoice, now: number): number {
  return choice.seconds === null ? MUTED_FOREVER : Math.min(now + choice.seconds, MUTED_FOREVER);
}
