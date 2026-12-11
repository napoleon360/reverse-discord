import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { ActivityReport, ShortcutReport } from "./desktopState";
import type { MediaFilter, WatchedGame } from "./activityPrefs";
import type { OverlayParticipant } from "./overlayModel";
import type { NoticeKind, OverlayNotifications, OverlayWidgets, VoiceWidget } from "../overlay/view";


export type ShortcutName = "push-to-talk" | "toggle-mute" | "toggle-deafen";

export type ShortcutSignal = { name: ShortcutName; pressed: boolean };

export type ShortcutPlan = { pushToTalk: string | null; toggleMute: string | null; toggleDeafen: string | null };

export type TrayState = { inVoice: boolean; muted: boolean; deafened: boolean };

export type TrayAction = "toggle-mute" | "toggle-deafen";

export type OverlayPrefs = {
  enabled: boolean;
  locked: boolean;
  lock_shortcut?: string | null;
  clickable_when_locked?: boolean;
  widgets?: OverlayWidgets;
  voice?: VoiceWidget;
  notifications?: OverlayNotifications;
  shortcut_problem?: string | null;
};

export type OverlayPrefsPatch = {
  lock_shortcut?: string;
  clickable_when_locked?: boolean;
  widgets?: OverlayWidgets;
  voice?: VoiceWidget;
  notifications?: OverlayNotifications;
};

export type OverlayState = {
  participants: OverlayParticipant[];
  channel: string | null;
  self_muted: boolean;
  self_deafened: boolean;
  activity: string | null;
};

export type OverlayNoticeInput = { kind: NoticeKind; title: string; body: string; avatar: string | null };

type Unlisten = () => void;

export function notify(title: string, body: string, tag: string): Promise<void> {
  return invoke("notify", { title, body, tag });
}

export function planShortcuts(plan: ShortcutPlan): Promise<ShortcutReport> {
  return invoke("plan_shortcuts", { plan });
}

export type CustomShortcut = { id: string; combo: string };

export type CustomShortcutSignal = { id: string; pressed: boolean };

export function planCustomShortcuts(binds: CustomShortcut[]): Promise<Record<string, string>> {
  return invoke("plan_custom_shortcuts", { binds });
}

export function onCustomShortcut(handler: (signal: CustomShortcutSignal) => void): Promise<Unlisten> {
  return listen<CustomShortcutSignal>("rcord:custom-shortcut", (event) => handler(event.payload));
}

export type DesktopPrefs = { closeToTray: boolean; appIcon?: string };

export function desktopPrefs(): Promise<DesktopPrefs> {
  return invoke("desktop_prefs");
}

export function setCloseToTray(enabled: boolean): Promise<DesktopPrefs> {
  return invoke("set_close_to_tray", { enabled });
}

export function setAppIcon(icon: string): Promise<DesktopPrefs> {
  return invoke("set_app_icon", { icon });
}

export function streamingAppRunning(): Promise<boolean> {
  return invoke("streaming_app_running");
}

export function showTrayState(state: TrayState): Promise<void> {
  return invoke("tray_state", { state });
}

export function overlaySettings(): Promise<OverlayPrefs> {
  return invoke("overlay_settings");
}

export function setOverlayEnabled(enabled: boolean): Promise<OverlayPrefs> {
  return invoke("set_overlay_enabled", { enabled });
}

export function setOverlayLocked(locked: boolean): Promise<OverlayPrefs> {
  return invoke("set_overlay_locked", { locked });
}

export function setOverlayPrefs(patch: OverlayPrefsPatch): Promise<OverlayPrefs> {
  return invoke("set_overlay_prefs", { patch });
}

export function resetOverlayLayout(): Promise<OverlayPrefs> {
  return invoke("reset_overlay_layout");
}

export function updateOverlayState(state: OverlayState): Promise<void> {
  return invoke("update_overlay_state", { state });
}

export function overlayNotify(notice: OverlayNoticeInput): Promise<boolean> {
  return invoke("overlay_notify", { notice });
}

export function onOverlayAction(handler: (action: TrayAction) => void): Promise<Unlisten> {
  return listen<TrayAction>("rcord:overlay-action", (event) => handler(event.payload));
}

export function autostartEnabled(): Promise<boolean> {
  return invoke("autostart_enabled");
}

export function setAutostart(enabled: boolean): Promise<boolean> {
  return invoke("set_autostart", { enabled });
}

export function onShortcut(handler: (signal: ShortcutSignal) => void): Promise<Unlisten> {
  return listen<ShortcutSignal>("rcord:shortcut", (event) => handler(event.payload));
}

export function onShortcutReport(handler: (report: ShortcutReport) => void): Promise<Unlisten> {
  return listen<ShortcutReport>("rcord:shortcut-report", (event) => handler(event.payload));
}

export function onTray(handler: (action: TrayAction) => void): Promise<Unlisten> {
  return listen<TrayAction>("rcord:tray", (event) => handler(event.payload));
}

export function onNotificationOpen(handler: (tag: string) => void): Promise<Unlisten> {
  return listen<string>("rcord:notification", (event) => handler(event.payload));
}

export function takePendingInvite(): Promise<string | null> {
  return invoke("pending_invite");
}

export function onInvite(handler: () => void): Promise<Unlisten> {
  return listen("rcord:invite", () => handler());
}

export type RunningApp = { name: string; executable: string; path: string | null };

export type SessionSignal = { phase: "start" | "end"; game: string | null };

export type WatcherConfig = {
  enabledGames: boolean;
  enabledMedia: boolean;
  registeredGames: WatchedGame[];
  mediaFilter: MediaFilter;
  gameSession: boolean;
  shareActivity: boolean;
  invisible: boolean;
};

export function listRunningApps(): Promise<RunningApp[]> {
  return invoke("list_running_apps");
}

export function setActivityWatcherConfig(config: WatcherConfig): Promise<ActivityReport> {
  return invoke("set_activity_watcher_config", config);
}

export function activityReport(): Promise<ActivityReport> {
  return invoke("activity_report");
}

export function onActivity(handler: (report: ActivityReport) => void): Promise<Unlisten> {
  return listen<ActivityReport>("rcord:activity", (event) => handler(event.payload));
}

export function onGameSession(handler: (signal: SessionSignal) => void): Promise<Unlisten> {
  return listen<SessionSignal>("rcord:game-session", (event) => handler(event.payload));
}
