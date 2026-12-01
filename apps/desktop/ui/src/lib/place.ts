export type Place =
  | { kind: "guild"; guildId: string; channelId: string | null }
  | { kind: "dm"; dmId: string }
  | { kind: "home" };

export type PlaceSnapshot = {
  mode: "guild" | "home" | "discover";
  activeGuildId: string | null;
  activeChannelId: string | null;
  activeDmId: string | null;
};

const GUILD_PATH = /^\/channels\/(\d{1,20})(?:\/(\d{1,20}))?\/?$/;
const DM_PATH = /^\/channels\/@me\/(\d{1,20})\/?$/;
const HOME_PATH = /^\/channels\/@me\/?$/;
const SNOWFLAKE = /^\d{1,20}$/;
const PLACE_KEY = "rcord.place";

export function placeOfState(state: PlaceSnapshot): Place | null {
  if (state.mode === "guild" && state.activeGuildId !== null) {
    return { kind: "guild", guildId: state.activeGuildId, channelId: state.activeChannelId };
  }
  if (state.mode === "home") {
    return state.activeDmId === null ? { kind: "home" } : { kind: "dm", dmId: state.activeDmId };
  }
  return null;
}

export function placePath(place: Place): string {
  if (place.kind === "guild") {
    return place.channelId === null ? `/channels/${place.guildId}` : `/channels/${place.guildId}/${place.channelId}`;
  }
  return place.kind === "dm" ? `/channels/@me/${place.dmId}` : "/channels/@me";
}

export function placeOfPath(pathname: string): Place | null {
  const guild = GUILD_PATH.exec(pathname);
  if (guild !== null) {
    return { kind: "guild", guildId: guild[1], channelId: guild[2] ?? null };
  }
  const dm = DM_PATH.exec(pathname);
  if (dm !== null) {
    return { kind: "dm", dmId: dm[1] };
  }
  return HOME_PATH.test(pathname) ? { kind: "home" } : null;
}

export function samePlace(left: Place | null, right: Place | null): boolean {
  return left !== null && right !== null && placePath(left) === placePath(right);
}

export function placeStorageKey(userId: string): string {
  return `${PLACE_KEY}:${userId}`;
}

export function readStoredPlace(raw: string | null): Place | null {
  if (raw === null) {
    return null;
  }
  try {
    const value: unknown = JSON.parse(raw);
    if (typeof value !== "object" || value === null) {
      return null;
    }
    const entry = value as Record<string, unknown>;
    if (entry.kind === "home") {
      return { kind: "home" };
    }
    if (entry.kind === "dm" && typeof entry.dmId === "string" && SNOWFLAKE.test(entry.dmId)) {
      return { kind: "dm", dmId: entry.dmId };
    }
    if (entry.kind === "guild" && typeof entry.guildId === "string" && SNOWFLAKE.test(entry.guildId)) {
      const channelId =
        typeof entry.channelId === "string" && SNOWFLAKE.test(entry.channelId) ? entry.channelId : null;
      return { kind: "guild", guildId: entry.guildId, channelId };
    }
    return null;
  } catch {
    return null;
  }
}

export function preferredGuild(place: Place | null, joined: readonly string[]): string | null {
  return place !== null && place.kind === "guild" && joined.includes(place.guildId) ? place.guildId : null;
}

export function shouldWritePath(pathname: string): boolean {
  return pathname === "/" || pathname === "" || pathname.startsWith("/channels/");
}
