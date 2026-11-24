export type ReplayPrefs = { enabled: boolean; channels: Record<string, boolean> };

export const REPLAY_PREFS_KEY = "rcord.replay";
export const DEFAULT_REPLAY_PREFS: ReplayPrefs = { enabled: false, channels: {} };

export function readReplayPrefs(stored: string | null): ReplayPrefs {
  if (stored === null) {
    return DEFAULT_REPLAY_PREFS;
  }
  try {
    const raw = JSON.parse(stored) as Record<string, unknown>;
    const channels: Record<string, boolean> = {};
    if (typeof raw.channels === "object" && raw.channels !== null && !Array.isArray(raw.channels)) {
      for (const [channelId, value] of Object.entries(raw.channels as Record<string, unknown>)) {
        if (/^\d{1,20}$/.test(channelId) && typeof value === "boolean") {
          channels[channelId] = value;
        }
      }
    }
    return { enabled: raw.enabled === true, channels };
  } catch {
    return DEFAULT_REPLAY_PREFS;
  }
}

export function replayWanted(prefs: ReplayPrefs, channelId: string | null): boolean {
  if (channelId === null) {
    return false;
  }
  return prefs.channels[channelId] ?? prefs.enabled;
}

export function patchReplayPrefs(prefs: ReplayPrefs, patch: { enabled?: boolean; channel?: { id: string; wanted: boolean | null } }): ReplayPrefs {
  const channels = { ...prefs.channels };
  if (patch.channel !== undefined) {
    if (patch.channel.wanted === null) {
      delete channels[patch.channel.id];
    } else {
      channels[patch.channel.id] = patch.channel.wanted;
    }
  }
  return { enabled: patch.enabled ?? prefs.enabled, channels };
}
