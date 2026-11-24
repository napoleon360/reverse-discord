export const USER_VOLUMES_MAX = 500;
export const USER_VOLUME_MAX_PERCENT = 200;
export const USER_VOLUME_DEFAULT = 100;
export const VOLUME_SYNC_DELAY_MS = 800;

export type UserVolumes = Record<string, number>;

const SNOWFLAKE = /^\d{1,20}$/;

export function readUserVolumes(value: unknown): UserVolumes {
  if (typeof value !== "object" || value === null || Array.isArray(value)) {
    return {};
  }
  const volumes: UserVolumes = {};
  let kept = 0;
  for (const [userId, raw] of Object.entries(value as Record<string, unknown>)) {
    if (kept >= USER_VOLUMES_MAX) {
      break;
    }
    if (!SNOWFLAKE.test(userId) || typeof raw !== "number" || !Number.isFinite(raw)) {
      continue;
    }
    const percent = Math.min(Math.max(Math.round(raw), 0), USER_VOLUME_MAX_PERCENT);
    if (percent === USER_VOLUME_DEFAULT) {
      continue;
    }
    volumes[userId] = percent;
    kept += 1;
  }
  return volumes;
}

export function sameVolumes(left: UserVolumes, right: UserVolumes): boolean {
  const keys = Object.keys(left);
  return keys.length === Object.keys(right).length && keys.every((key) => left[key] === right[key]);
}

export function changedVolumeUsers(before: UserVolumes, after: UserVolumes): string[] {
  const users = new Set([...Object.keys(before), ...Object.keys(after)]);
  return [...users].filter((userId) => (before[userId] ?? USER_VOLUME_DEFAULT) !== (after[userId] ?? USER_VOLUME_DEFAULT));
}

export type VolumeOrigin = { userId: string; synced: boolean; owner: string | null };

export function volumesAtReady(
  local: UserVolumes,
  remote: UserVolumes,
  origin: VolumeOrigin,
): { volumes: UserVolumes; upload: boolean } {
  const first = !origin.synced && (origin.owner === null || origin.owner === origin.userId);
  if (first && Object.keys(remote).length === 0 && Object.keys(local).length > 0) {
    return { volumes: readUserVolumes(local), upload: true };
  }
  return { volumes: readUserVolumes(remote), upload: false };
}
