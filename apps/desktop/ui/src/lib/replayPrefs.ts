export type ReplayPrefs = { enabled: boolean; channels: Record<string, boolean>; renew?: true };

export const REPLAY_PREFS_KEY = "rcord.replay";
export const REPLAY_TERMS = 2;
export const DEFAULT_REPLAY_PREFS: ReplayPrefs = { enabled: false, channels: {} };

export function readReplayPrefs(stored: string | null): ReplayPrefs {
  if (stored === null) {
    return DEFAULT_REPLAY_PREFS;
  }
  try {
    const raw = JSON.parse(stored) as Record<string, unknown>;
    const current = raw.terms === REPLAY_TERMS;
    const channels: Record<string, boolean> = {};
    let lapsed = raw.renew === true || (!current && raw.enabled === true);
    if (typeof raw.channels === "object" && raw.channels !== null && !Array.isArray(raw.channels)) {
      for (const [channelId, value] of Object.entries(raw.channels as Record<string, unknown>)) {
        if (!/^\d{1,20}$/.test(channelId) || typeof value !== "boolean") {
          continue;
        }
        if (value && !current) {
          lapsed = true;
        } else {
          channels[channelId] = value;
        }
      }
    }
    const prefs: ReplayPrefs = { enabled: current && raw.enabled === true, channels };
    return lapsed ? { ...prefs, renew: true } : prefs;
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
  const next: ReplayPrefs = { enabled: patch.enabled ?? prefs.enabled, channels };
  const answered = patch.enabled !== undefined || patch.channel?.wanted === true;
  return prefs.renew === true && !answered ? { ...next, renew: true } : next;
}

export function writtenReplayPrefs(prefs: ReplayPrefs): Record<string, unknown> {
  return { ...prefs, terms: REPLAY_TERMS };
}
