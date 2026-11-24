export type NormalizePrefs = { all: boolean; users: string[] };

export const NORMALIZE_KEY = "rcord.normalize";
export const NORMALIZED_USERS_MAX = 500;
export const DEFAULT_NORMALIZE: NormalizePrefs = { all: false, users: [] };

export function readNormalizePrefs(stored: string | null): NormalizePrefs {
  if (stored === null) {
    return DEFAULT_NORMALIZE;
  }
  try {
    const raw = JSON.parse(stored) as Record<string, unknown>;
    const users = Array.isArray(raw.users)
      ? [...new Set(raw.users.filter((entry): entry is string => typeof entry === "string" && /^\d{1,20}$/.test(entry)))]
      : [];
    return { all: raw.all === true, users: users.slice(0, NORMALIZED_USERS_MAX) };
  } catch {
    return DEFAULT_NORMALIZE;
  }
}

export function normalizedFor(prefs: NormalizePrefs, userId: string): boolean {
  return prefs.all || prefs.users.includes(userId);
}

export function toggleNormalized(prefs: NormalizePrefs, userId: string): NormalizePrefs {
  const users = prefs.users.includes(userId)
    ? prefs.users.filter((entry) => entry !== userId)
    : [...prefs.users, userId].slice(-NORMALIZED_USERS_MAX);
  return { all: prefs.all, users };
}
