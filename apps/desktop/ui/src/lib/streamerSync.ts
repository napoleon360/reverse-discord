import type { StreamerPrefs } from "./streamerMode";

const SYNCED = {
  enabled: "enabled",
  hide_invites: "hideInvites",
  hide_personal: "hidePersonal",
  mute_notifications: "muteNotifications",
  mute_sounds: "muteSounds",
} as const;

const WIRE = Object.entries(SYNCED) as [keyof typeof SYNCED, keyof StreamerPrefs][];

export type StreamerSync = Record<keyof typeof SYNCED, boolean>;

export function streamerSync(prefs: StreamerPrefs): StreamerSync {
  return Object.fromEntries(WIRE.map(([key, local]) => [key, prefs[local]])) as StreamerSync;
}

export function readStreamerSync(value: unknown): StreamerSync | null {
  const raw = Object(value) as Record<string, unknown>;
  return WIRE.every(([key]) => typeof raw[key] === "boolean")
    ? (Object.fromEntries(WIRE.map(([key]) => [key, raw[key]])) as StreamerSync)
    : null;
}

export function syncedPrefs(synced: StreamerSync): Partial<StreamerPrefs> {
  return Object.fromEntries(WIRE.map(([key, local]) => [local, synced[key]]));
}
