import { derived, writable, type Readable } from "svelte/store";

export type StreamerPrefs = {
  enabled: boolean;
  autoScreenShare: boolean;
  autoObs: boolean;
  hideInvites: boolean;
  hidePersonal: boolean;
  muteNotifications: boolean;
  muteSounds: boolean;
};

export type StreamerSignals = { screenSharing: boolean; obsRunning: boolean };

export type StreamerReason = "manual" | "screen" | "obs";

export type StreamerEffects = {
  active: boolean;
  reason: StreamerReason | null;
  hideInvites: boolean;
  hidePersonal: boolean;
  muteNotifications: boolean;
  muteSounds: boolean;
};

export const STREAMER_KEY = "rcord.streamer";
export const OBS_POLL_MS = 15_000;

export const DEFAULT_STREAMER: StreamerPrefs = {
  enabled: false,
  autoScreenShare: true,
  autoObs: true,
  hideInvites: true,
  hidePersonal: true,
  muteNotifications: true,
  muteSounds: true,
};

export const QUIET_EFFECTS: StreamerEffects = {
  active: false,
  reason: null,
  hideInvites: false,
  hidePersonal: false,
  muteNotifications: false,
  muteSounds: false,
};

export const STREAMER_REASONS: Readonly<Record<StreamerReason, string>> = {
  manual: "activé manuellement",
  screen: "partage d'écran en cours",
  obs: "logiciel de diffusion détecté",
};

export function normalizeStreamer(value: unknown): StreamerPrefs {
  const raw = typeof value === "object" && value !== null ? (value as Record<string, unknown>) : {};
  const pick = (key: keyof StreamerPrefs): boolean =>
    typeof raw[key] === "boolean" ? (raw[key] as boolean) : DEFAULT_STREAMER[key];
  return {
    enabled: pick("enabled"),
    autoScreenShare: pick("autoScreenShare"),
    autoObs: pick("autoObs"),
    hideInvites: pick("hideInvites"),
    hidePersonal: pick("hidePersonal"),
    muteNotifications: pick("muteNotifications"),
    muteSounds: pick("muteSounds"),
  };
}

export function readStreamer(stored: string | null): StreamerPrefs {
  if (stored === null) {
    return DEFAULT_STREAMER;
  }
  try {
    return normalizeStreamer(JSON.parse(stored));
  } catch {
    return DEFAULT_STREAMER;
  }
}

export function streamerReason(prefs: StreamerPrefs, signals: StreamerSignals): StreamerReason | null {
  if (prefs.enabled) {
    return "manual";
  }
  if (prefs.autoScreenShare && signals.screenSharing) {
    return "screen";
  }
  if (prefs.autoObs && signals.obsRunning) {
    return "obs";
  }
  return null;
}

export function streamerEffects(prefs: StreamerPrefs, signals: StreamerSignals): StreamerEffects {
  const reason = streamerReason(prefs, signals);
  if (reason === null) {
    return QUIET_EFFECTS;
  }
  return {
    active: true,
    reason,
    hideInvites: prefs.hideInvites,
    hidePersonal: prefs.hidePersonal,
    muteNotifications: prefs.muteNotifications,
    muteSounds: prefs.muteSounds,
  };
}

export function streamerMask(effects: StreamerEffects): string | null {
  const masks = [effects.hideInvites ? "invites" : "", effects.hidePersonal ? "personal" : ""].filter(
    (mask) => mask !== "",
  );
  return effects.active && masks.length > 0 ? masks.join(" ") : null;
}

function stored(): StreamerPrefs {
  try {
    return readStreamer(localStorage.getItem(STREAMER_KEY));
  } catch {
    return DEFAULT_STREAMER;
  }
}

const prefsState = writable<StreamerPrefs>(DEFAULT_STREAMER);
const signalState = writable<StreamerSignals>({ screenSharing: false, obsRunning: false });
let effectsNow: StreamerEffects = QUIET_EFFECTS;

export const streamerPrefs: Readable<StreamerPrefs> = { subscribe: prefsState.subscribe };
export const streamer: Readable<StreamerEffects> = derived([prefsState, signalState], ([prefs, signals]) =>
  streamerEffects(prefs, signals),
);

export function streamerQuiet(kind: "sounds" | "notifications"): boolean {
  return kind === "sounds" ? effectsNow.muteSounds : effectsNow.muteNotifications;
}

export function restoreStreamer(): void {
  prefsState.set(stored());
  streamer.subscribe((effects) => {
    effectsNow = effects;
    const mask = streamerMask(effects);
    const root = document.documentElement;
    if (mask === null) {
      root.removeAttribute("data-rcord-streamer");
    } else {
      root.setAttribute("data-rcord-streamer", mask);
    }
    if (effects.active) {
      root.setAttribute("data-rcord-streamer-active", effects.reason ?? "manual");
    } else {
      root.removeAttribute("data-rcord-streamer-active");
    }
  });
}

export function setStreamerPrefs(patch: Partial<StreamerPrefs>): void {
  prefsState.update((prefs) => {
    const next = normalizeStreamer({ ...prefs, ...patch });
    try {
      localStorage.setItem(STREAMER_KEY, JSON.stringify(next));
    } catch {
      return next;
    }
    return next;
  });
}

export function setStreamerSignal(name: keyof StreamerSignals, value: boolean): void {
  signalState.update((signals) => (signals[name] === value ? signals : { ...signals, [name]: value }));
}
