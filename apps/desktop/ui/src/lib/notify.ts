export type NotificationPermissionState = "unsupported" | "default" | "granted" | "denied";

export type NotificationPreferences = { desktop: boolean; sound: boolean };

export type SystemNotification = {
  title: string;
  body: string;
  tag: string;
  onActivate?: () => void;
};

type ChimeNote = { frequency: number; start: number; duration: number };

const PREFERENCES_KEY = "rcord.notifications";
const CHIME_NOTES: readonly ChimeNote[] = [
  { frequency: 880, start: 0, duration: 0.14 },
  { frequency: 1174.66, start: 0.12, duration: 0.22 },
];
const CHIME_PEAK = 0.07;
const CHIME_ATTACK = 0.012;
const CHIME_FLOOR = 0.0001;
const CHIME_MIN_GAP_MS = 1500;
const BODY_MAX_CHARS = 180;
const UNLOCK_EVENTS: readonly string[] = ["pointerdown", "keydown"];

let audio: AudioContext | null = null;
let unlockInstalled = false;
let lastChime = 0;

function notificationApi(): typeof Notification | null {
  return typeof Notification === "undefined" ? null : Notification;
}

export function notificationPermission(): NotificationPermissionState {
  const supported = notificationApi();
  return supported === null ? "unsupported" : supported.permission;
}

export async function requestNotificationPermission(): Promise<NotificationPermissionState> {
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
  const origin = context.currentTime + 0.01;
  for (const note of CHIME_NOTES) {
    const oscillator = context.createOscillator();
    const gain = context.createGain();
    const start = origin + note.start;
    const end = start + note.duration;
    oscillator.type = "sine";
    oscillator.frequency.setValueAtTime(note.frequency, start);
    gain.gain.setValueAtTime(CHIME_FLOOR, start);
    gain.gain.linearRampToValueAtTime(CHIME_PEAK, start + CHIME_ATTACK);
    gain.gain.exponentialRampToValueAtTime(CHIME_FLOOR, end);
    oscillator.connect(gain);
    gain.connect(context.destination);
    oscillator.start(start);
    oscillator.stop(end + 0.02);
  }
  return true;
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

export function showSystemNotification(notification: SystemNotification): boolean {
  const supported = notificationApi();
  if (supported === null || supported.permission !== "granted") {
    return false;
  }
  const characters = Array.from(notification.body);
  const body =
    characters.length > BODY_MAX_CHARS
      ? `${characters.slice(0, BODY_MAX_CHARS).join("")}…`
      : notification.body;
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
