import type { InputProfile } from "./audioPrefs";
import type { SessionPrefs } from "./activityPrefs";

export type SessionStatus = "online" | "idle" | "dnd" | "offline";

export type SessionKnobs = {
  status: SessionStatus;
  dndAllowCloseFriends: boolean;
  overlayEnabled: boolean | null;
  soundVolume: number;
  inputProfile: InputProfile | null;
  pttEnabled: boolean;
  pushToTalk: boolean;
};

export type SessionChanges = Partial<Omit<SessionKnobs, "pushToTalk">>;

export type SavedSession = {
  userId: string;
  game: string;
  startedAt: number;
  before: SessionChanges;
  applied: SessionChanges;
};

export const GAME_SESSION_KEY = "rcord.gameSession";

const STATUSES: readonly SessionStatus[] = ["online", "idle", "dnd", "offline"];
const PROFILES: readonly InputProfile[] = ["isolation", "studio", "custom"];

export function planSession(current: SessionKnobs, prefs: SessionPrefs): SessionChanges {
  const changes: SessionChanges = {};
  if (prefs.dnd && current.status !== "offline") {
    if (current.status !== "dnd") {
      changes.status = "dnd";
    }
    if (!current.dndAllowCloseFriends) {
      changes.dndAllowCloseFriends = true;
    }
  }
  if (prefs.overlay && current.overlayEnabled === false) {
    changes.overlayEnabled = true;
  }
  if (prefs.lowerSounds && current.soundVolume > prefs.soundVolume) {
    changes.soundVolume = prefs.soundVolume;
  }
  if (prefs.pushToTalk && !current.pushToTalk) {
    if (current.inputProfile !== "custom") {
      changes.inputProfile = "custom";
    }
    if (!current.pttEnabled) {
      changes.pttEnabled = true;
    }
  }
  return changes;
}

export function savedBefore(current: SessionKnobs, changes: SessionChanges): SessionChanges {
  const before: SessionChanges = {};
  if (changes.status !== undefined) {
    before.status = current.status;
  }
  if (changes.dndAllowCloseFriends !== undefined) {
    before.dndAllowCloseFriends = current.dndAllowCloseFriends;
  }
  if (changes.overlayEnabled !== undefined) {
    before.overlayEnabled = current.overlayEnabled;
  }
  if (changes.soundVolume !== undefined) {
    before.soundVolume = current.soundVolume;
  }
  if (changes.inputProfile !== undefined) {
    before.inputProfile = current.inputProfile;
  }
  if (changes.pttEnabled !== undefined) {
    before.pttEnabled = current.pttEnabled;
  }
  return before;
}

export function beginSession(
  current: SessionKnobs,
  prefs: SessionPrefs,
  game: string,
  now: number,
  userId: string,
): { apply: SessionChanges; saved: SavedSession } {
  const apply = planSession(current, prefs);
  return { apply, saved: { userId, game, startedAt: now, before: savedBefore(current, apply), applied: apply } };
}

export function restorePlan(session: SavedSession, current: SessionKnobs): SessionChanges {
  const untouched = savedBefore(current, session.applied);
  const restore: SessionChanges = {};
  const keys = Object.keys(session.before) as (keyof SessionChanges)[];
  for (const key of keys) {
    if (untouched[key] === session.applied[key]) {
      Object.assign(restore, { [key]: session.before[key] });
    }
  }
  return restore;
}

function readChanges(value: unknown): SessionChanges {
  const raw = (typeof value === "object" && value !== null ? value : {}) as Record<string, unknown>;
  const kept: SessionChanges = {};
  if (STATUSES.includes(raw.status as SessionStatus)) {
    kept.status = raw.status as SessionStatus;
  }
  if (typeof raw.dndAllowCloseFriends === "boolean") {
    kept.dndAllowCloseFriends = raw.dndAllowCloseFriends;
  }
  if (typeof raw.overlayEnabled === "boolean") {
    kept.overlayEnabled = raw.overlayEnabled;
  }
  if (typeof raw.soundVolume === "number" && raw.soundVolume >= 0 && raw.soundVolume <= 100) {
    kept.soundVolume = raw.soundVolume;
  }
  if ("inputProfile" in raw && (raw.inputProfile === null || PROFILES.includes(raw.inputProfile as InputProfile))) {
    kept.inputProfile = raw.inputProfile as InputProfile | null;
  }
  if (typeof raw.pttEnabled === "boolean") {
    kept.pttEnabled = raw.pttEnabled;
  }
  return kept;
}

export function readSavedSession(stored: string | null): SavedSession | null {
  if (stored === null) {
    return null;
  }
  try {
    const raw = JSON.parse(stored) as Record<string, unknown>;
    if (typeof raw.userId !== "string" || typeof raw.game !== "string" || typeof raw.startedAt !== "number") {
      return null;
    }
    return {
      userId: raw.userId,
      game: raw.game,
      startedAt: raw.startedAt,
      before: readChanges(raw.before),
      applied: readChanges(raw.applied),
    };
  } catch {
    return null;
  }
}

export function sessionSummary(changes: SessionChanges): string[] {
  const lines: string[] = [];
  if (changes.status === "dnd") {
    lines.push("Ne pas déranger");
  }
  if (changes.overlayEnabled === true) {
    lines.push("Mini-overlay vocal");
  }
  if (changes.soundVolume !== undefined) {
    lines.push(`Effets sonores à ${changes.soundVolume} %`);
  }
  if (changes.pttEnabled === true || changes.inputProfile === "custom") {
    lines.push("Appuyer-pour-parler");
  }
  return lines;
}
