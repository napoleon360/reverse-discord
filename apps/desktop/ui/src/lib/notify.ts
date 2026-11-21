import { DESKTOP } from "./platform";

export type NotificationPermissionState = "unsupported" | "default" | "granted" | "denied";

export type NotificationPreferences = { desktop: boolean; sound: boolean };

export type SystemNotification = {
  title: string;
  body: string;
  tag: string;
  onActivate?: () => void;
};

export type ChimeNote = { frequency: number; start: number; duration: number };

const PREFERENCES_KEY = "rcord.notifications";
const CHIME_NOTES: readonly ChimeNote[] = [
  { frequency: 880, start: 0, duration: 0.14 },
  { frequency: 1174.66, start: 0.12, duration: 0.22 },
];
const CHIME_PEAK = 0.07;
const CHIME_ATTACK = 0.012;
const CHIME_FLOOR = 0.0001;
const CHIME_MIN_GAP_MS = 1500;
const RING_NOTES: readonly ChimeNote[] = [
  { frequency: 659.25, start: 0, duration: 0.36 },
  { frequency: 783.99, start: 0.42, duration: 0.36 },
  { frequency: 659.25, start: 0.84, duration: 0.6 },
];
const RING_PEAK = 0.045;
const RING_ATTACK = 0.04;
const RING_PERIOD_MS = 3200;
const BODY_MAX_CHARS = 180;
const UNLOCK_EVENTS: readonly string[] = ["pointerdown", "keydown"];
const DESKTOP_PENDING_MAX = 50;

const desktopPending = new Map<string, () => void>();
let audio: AudioContext | null = null;
let unlockInstalled = false;
let lastChime = 0;
let ringTimer: ReturnType<typeof setInterval> | null = null;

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

function audioContext(): AudioContext | null {
  if (audio !== null) {
    return audio;
  }
  if (typeof AudioContext === "undefined") {
    return null;
  }
  try {
    audio = new AudioContext();
  } catch {
    audio = null;
  }
  return audio;
}

export function primeAudio(): void {
  const context = audioContext();
  if (context !== null && context.state === "suspended") {
    void context.resume().catch(() => undefined);
  }
}

export function installAudioUnlock(): void {
  if (unlockInstalled || typeof window === "undefined") {
    return;
  }
  unlockInstalled = true;
  const unlock = (): void => {
    primeAudio();
    if (audio !== null && audio.state === "running") {
      for (const name of UNLOCK_EVENTS) {
        window.removeEventListener(name, unlock);
      }
    }
  };
  for (const name of UNLOCK_EVENTS) {
    window.addEventListener(name, unlock, { passive: true });
  }
}

export function playChime(): boolean {
  const context = audioContext();
  const now = Date.now();
  if (context === null || context.state !== "running" || now - lastChime < CHIME_MIN_GAP_MS) {
    return false;
  }
  lastChime = now;
  playNotes(context, CHIME_NOTES, CHIME_PEAK, CHIME_ATTACK);
  return true;
}

function playNotes(
  context: AudioContext,
  notes: readonly ChimeNote[],
  peak: number,
  attack: number,
): void {
  const origin = context.currentTime + 0.01;
  for (const note of notes) {
    const oscillator = context.createOscillator();
    const gain = context.createGain();
    const start = origin + note.start;
    const end = start + note.duration;
    oscillator.type = "sine";
    oscillator.frequency.setValueAtTime(note.frequency, start);
    gain.gain.setValueAtTime(CHIME_FLOOR, start);
    gain.gain.linearRampToValueAtTime(peak, start + attack);
    gain.gain.exponentialRampToValueAtTime(CHIME_FLOOR, end);
    oscillator.connect(gain);
    gain.connect(context.destination);
    oscillator.start(start);
    oscillator.stop(end + 0.02);
  }
}

export function playCue(notes: readonly ChimeNote[], peak: number): boolean {
  const context = audioContext();
  if (context === null) {
    return false;
  }
  if (context.state === "running") {
    playNotes(context, notes, peak, CHIME_ATTACK);
    return true;
  }
  void context
    .resume()
    .then(() => {
      if (context.state === "running") {
        playNotes(context, notes, peak, CHIME_ATTACK);
      }
    })
    .catch(() => undefined);
  return false;
}

function ringOnce(): void {
  const context = audioContext();
  if (context === null) {
    return;
  }
  if (context.state === "suspended") {
    void context.resume().catch(() => undefined);
  }
  if (context.state === "running") {
    playNotes(context, RING_NOTES, RING_PEAK, RING_ATTACK);
  }
}

export function startRingtone(): void {
  if (ringTimer !== null) {
    return;
  }
  ringOnce();
  ringTimer = setInterval(ringOnce, RING_PERIOD_MS);
}

export function stopRingtone(): void {
  if (ringTimer !== null) {
    clearInterval(ringTimer);
    ringTimer = null;
  }
}

export async function previewChime(): Promise<boolean> {
  const context = audioContext();
  if (context === null) {
    return false;
  }
  if (context.state === "suspended") {
    try {
      await context.resume();
    } catch {
      return false;
    }
  }
  lastChime = 0;
  return playChime();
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
