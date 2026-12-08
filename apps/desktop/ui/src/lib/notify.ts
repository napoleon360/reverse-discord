import { DESKTOP } from "./platform";
import { alertSound } from "./notifyRule";
import type { NotifyDecision } from "./notifyRule";
import type { SoundId } from "./audio/soundManifest";
import { streamerQuiet } from "./streamerMode";

export type NotificationPermissionState = "unsupported" | "default" | "granted" | "denied";

export type NotificationPreferences = { desktop: boolean; sound: boolean };

export type AlertChannels = { sound: boolean; desktop: boolean };

export type AlertOutcome = { sound: SoundId | null; shown: boolean };

export type SystemNotification = {
  title: string;
  body: string;
  tag: string;
  onActivate?: () => void;
};

const PREFERENCES_KEY = "rcord.notifications";
const BODY_MAX_CHARS = 180;
const DESKTOP_PENDING_MAX = 50;

const desktopPending = new Map<string, () => void>();

function notificationApi(): typeof Notification | null {
  return typeof Notification === "undefined" ? null : Notification;
}

export function notificationPermission(): NotificationPermissionState {
  if (DESKTOP) {
    return "granted";
  }
  const supported = notificationApi();
  return supported === null ? "unsupported" : supported.permission;
}

export async function requestNotificationPermission(): Promise<NotificationPermissionState> {
  if (DESKTOP) {
    return "granted";
  }
  const supported = notificationApi();
  if (supported === null) {
    return "unsupported";
  }
  if (supported.permission !== "default") {
    return supported.permission;
  }
  try {
    return await supported.requestPermission();
  } catch {
    return supported.permission;
  }
}

export function loadPreferences(): NotificationPreferences {
  const fallback: NotificationPreferences = { desktop: true, sound: true };
  try {
    const stored = localStorage.getItem(PREFERENCES_KEY);
    if (stored === null) {
      return fallback;
    }
    const parsed: unknown = JSON.parse(stored);
    if (typeof parsed !== "object" || parsed === null) {
      return fallback;
    }
    const values = parsed as Record<string, unknown>;
    return {
      desktop: values.desktop !== false,
      sound: values.sound !== false,
    };
  } catch {
    return fallback;
  }
}

export function savePreferences(preferences: NotificationPreferences): void {
  try {
    localStorage.setItem(PREFERENCES_KEY, JSON.stringify(preferences));
  } catch {
    return;
  }
}

export function windowIsActive(): boolean {
  if (typeof document === "undefined") {
    return false;
  }
  return document.visibilityState === "visible" && document.hasFocus();
}

function clipped(text: string): string {
  const characters = Array.from(text);
  return characters.length > BODY_MAX_CHARS
    ? `${characters.slice(0, BODY_MAX_CHARS).join("")}…`
    : text;
}

function showDesktopNotification(notification: SystemNotification): boolean {
  desktopPending.delete(notification.tag);
  if (notification.onActivate !== undefined) {
    desktopPending.set(notification.tag, notification.onActivate);
    while (desktopPending.size > DESKTOP_PENDING_MAX) {
      const oldest = desktopPending.keys().next();
      if (oldest.done === true) {
        break;
      }
      desktopPending.delete(oldest.value);
    }
  }
  void import("./desktopBridge")
    .then((bridge) => bridge.notify(notification.title, clipped(notification.body), notification.tag))
    .catch(() => undefined);
  return true;
}

export function activateNotification(tag: string): void {
  const activate = desktopPending.get(tag);
  desktopPending.delete(tag);
  activate?.();
}

export function showSystemNotification(notification: SystemNotification): boolean {
  if (streamerQuiet("notifications")) {
    return false;
  }
  if (DESKTOP) {
    return showDesktopNotification(notification);
  }
  const supported = notificationApi();
  if (supported === null || supported.permission !== "granted") {
    return false;
  }
  const body = clipped(notification.body);
  try {
    const shown = new supported(notification.title, { body, tag: notification.tag });
    shown.onclick = () => {
      window.focus();
      shown.close();
      notification.onActivate?.();
    };
    return true;
  } catch {
    return false;
  }
}

export function deliverAlert(
  decision: NotifyDecision,
  channels: AlertChannels,
  play: (event: SoundId) => void,
  notification: SystemNotification,
  mentioned = false,
): AlertOutcome {
  const sound = channels.sound ? alertSound(decision, mentioned) : null;
  if (sound !== null) {
    play(sound);
  }
  const shown =
    decision !== "silent" && channels.desktop && !windowIsActive() && showSystemNotification(notification);
  return { sound, shown };
}
