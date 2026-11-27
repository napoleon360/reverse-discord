export type ConnectionProvider =
  | "spotify"
  | "steam"
  | "github"
  | "twitch"
  | "playstation"
  | "xbox"
  | "youtube"
  | "riot";

export type LinkedAccount = {
  provider: ConnectionProvider;
  display_name: string;
  url: string | null;
  visible: boolean;
};

export type ProfileTheme = { primary: number; accent: number };

export type ProfileBadge = "system" | "companion" | "bot" | "active_developer" | "long_time_member";

export type RecentKind = "playing" | "listening" | "watching" | "streaming";

export type RecentActivity = {
  kind: RecentKind;
  name: string;
  details: string | null;
  started_at: number;
  ended_at: number;
};

export type ProfileDetails = {
  pronouns: string | null;
  theme: ProfileTheme | null;
  avatar_decoration: string | null;
  showcase_games: string[];
  connections: LinkedAccount[];
  badges: ProfileBadge[];
  created_at: number;
  guild_joined_at: number | null;
  recent_activities: RecentActivity[];
  friend_nickname: string | null;
};

export type ProviderInfo = { id: ConnectionProvider; label: string; color: string; glyph: string };

export type BioSegment =
  | { kind: "text" | "bold" | "italic" | "code" | "strike"; text: string }
  | { kind: "link"; text: string; href: string }
  | { kind: "break" };

export const PRONOUNS_MAX = 40;
export const GAMES_MAX = 5;
export const GAME_MAX = 64;
export const CONNECTION_NAME_MAX = 64;
export const CONNECTION_URL_MAX = 512;
export const NICKNAME_MAX = 32;
export const NOTE_SAVE_DELAY_MS = 800;

export const PROVIDERS: readonly ProviderInfo[] = [
  { id: "spotify", label: "Spotify", color: "#1db954", glyph: "M5 9c4-1.4 9-1 13 1.2M6 12.6c3.4-1 7.4-.7 10.6 1M7 16c2.6-.7 5.6-.5 8 .8" },
  { id: "steam", label: "Steam", color: "#1b2838", glyph: "M4 13l5 2.2M15.5 6.5a3 3 0 1 1 0 6 3 3 0 0 1 0-6zM9 15.2a2.4 2.4 0 1 0 4.4 1.6L12.5 13" },
  { id: "github", label: "GitHub", color: "#24292f", glyph: "M9 19c-4 1.3-4-2-6-2.5M15 21v-3.5c0-1 .1-1.4-.5-2 2.8-.3 5.5-1.4 5.5-6a4.6 4.6 0 0 0-1.3-3.2 4.2 4.2 0 0 0-.1-3.2s-1-.3-3.4 1.3a11.6 11.6 0 0 0-6.2 0C6.6 2.8 5.6 3.1 5.6 3.1a4.2 4.2 0 0 0-.1 3.2A4.6 4.6 0 0 0 4.2 9.5c0 4.6 2.7 5.7 5.5 6-.6.6-.6 1.2-.5 2V21" },
  { id: "twitch", label: "Twitch", color: "#9146ff", glyph: "M5 3h15v10l-4 4h-4l-3 3v-3H5zM11 7v4M15 7v4" },
  { id: "playstation", label: "PlayStation", color: "#00439c", glyph: "M9 4v15l3 1V7c0-1 1-1.4 1.6-.9.7.6.7 2.2 0 3.2M4 16l5 1.8M14 13l6 1.8-6 2.2" },
  { id: "xbox", label: "Xbox", color: "#107c10", glyph: "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM6 6c3 1 5.5 4 6 6 .5-2 3-5 6-6M5 18c2-4 5-6.5 7-6.5s5 2.5 7 6.5" },
  { id: "youtube", label: "YouTube", color: "#ff0000", glyph: "M3 8.5c0-2 1.5-3.5 3.5-3.5h11C19.5 5 21 6.5 21 8.5v7c0 2-1.5 3.5-3.5 3.5h-11C4.5 19 3 17.5 3 15.5zM10 9l5 3-5 3z" },
  { id: "riot", label: "Riot Games", color: "#d13639", glyph: "M4 6l13-3 3 14-6 1-1-4-2 4-4 1-1-6-2 1z" },
];

export const DECORATIONS: readonly { id: string; label: string }[] = [
  { id: "aurora", label: "Aurore" },
  { id: "ember", label: "Braise" },
  { id: "frost", label: "Givre" },
  { id: "neon", label: "Néon" },
  { id: "sakura", label: "Sakura" },
  { id: "gold", label: "Or" },
];

export const BADGE_LABELS: Readonly<Record<ProfileBadge, string>> = {
  system: "Système",
  companion: "Compagnon",
  bot: "Bot",
  active_developer: "Développeur actif",
  long_time_member: "Membre de longue date",
};

export const RECENT_LABELS: Readonly<Record<RecentKind, string>> = {
  playing: "A joué à",
  listening: "A écouté",
  watching: "A regardé",
  streaming: "A diffusé",
};

const PROVIDER_IDS = new Set<string>(PROVIDERS.map((provider) => provider.id));
const BADGES = new Set<string>(Object.keys(BADGE_LABELS));
const RECENT_KINDS = new Set<string>(Object.keys(RECENT_LABELS));

export function providerInfo(id: ConnectionProvider): ProviderInfo {
  return PROVIDERS.find((provider) => provider.id === id) ?? PROVIDERS[0];
}

export function hexColor(value: number): string {
  return `#${Math.min(Math.max(Math.trunc(value), 0), 0xffffff).toString(16).padStart(6, "0")}`;
}

export function colorValue(hex: string): number | null {
  const match = /^#?([0-9a-f]{6})$/i.exec(hex.trim());
  return match === null ? null : Number.parseInt(match[1], 16);
}

function channel(value: number): number {
  const ratio = value / 255;
  return ratio <= 0.03928 ? ratio / 12.92 : ((ratio + 0.055) / 1.055) ** 2.4;
}

export function luminance(value: number): number {
  const red = (value >> 16) & 0xff;
  const green = (value >> 8) & 0xff;
  const blue = value & 0xff;
  return 0.2126 * channel(red) + 0.7152 * channel(green) + 0.0722 * channel(blue);
}

export function readableText(value: number): string {
  const light = luminance(value);
  return (light + 0.05) / 0.05 >= 1.05 / (light + 0.05) ? "#111214" : "#ffffff";
}

export function themeGradient(theme: ProfileTheme | null): string | null {
  if (theme === null) {
    return null;
  }
  return `linear-gradient(180deg, ${hexColor(theme.primary)} 0%, ${hexColor(theme.accent)} 100%)`;
}

function publicHost(host: string): boolean {
  const labels = host.split(".");
  return (
    labels.length >= 2 &&
    labels.every((label) => /^[a-z0-9-]{1,63}$/i.test(label) && !label.startsWith("-") && !label.endsWith("-")) &&
    /[a-z]/i.test(labels[labels.length - 1])
  );
}

export function httpsUrl(raw: string): string | null {
  const text = raw.trim();
  if (text === "" || [...text].length > CONNECTION_URL_MAX || /[\s\\"<>\p{Cc}]/u.test(text)) {
    return null;
  }
  if (text.slice(0, 8).toLowerCase() !== "https://") {
    return null;
  }
  const rest = text.slice(8);
  const end = rest.search(/[/?#]/);
  const authority = end < 0 ? rest : rest.slice(0, end);
  if (authority.includes("@")) {
    return null;
  }
  const colon = authority.lastIndexOf(":");
  const host = colon < 0 ? authority : authority.slice(0, colon);
  const port = colon < 0 ? null : authority.slice(colon + 1);
  if ((port !== null && !/^\d+$/.test(port)) || !publicHost(host)) {
    return null;
  }
  return `https://${authority.toLowerCase()}${end < 0 ? "" : rest.slice(end)}`;
}

export function durationLabel(seconds: number): string {
  const total = Math.max(Math.round(seconds), 0);
  if (total < 60) {
    return `${total} s`;
  }
  const minutes = Math.floor(total / 60);
  if (minutes < 60) {
    return `${minutes} min`;
  }
  const hours = Math.floor(minutes / 60);
  if (hours < 24) {
    return `${hours} h ${String(minutes % 60).padStart(2, "0")}`;
  }
  return `${Math.floor(hours / 24)} j ${hours % 24} h`;
}

export function sinceLabel(endedAt: number, nowSecs: number): string {
  const elapsed = Math.max(nowSecs - endedAt, 0);
  return elapsed < 60 ? "à l'instant" : `il y a ${durationLabel(elapsed)}`;
}

export function cleanGames(games: readonly string[]): string[] {
  const kept: string[] = [];
  for (const raw of games) {
    const game = raw.trim();
    if (game !== "" && !kept.some((known) => known.toLowerCase() === game.toLowerCase())) {
      kept.push(game);
    }
  }
  return kept.slice(0, GAMES_MAX);
}

function text(value: unknown): string | null {
  return typeof value === "string" && value !== "" ? value : null;
}

function count(value: unknown): number | null {
  return typeof value === "number" && Number.isFinite(value) ? value : null;
}

function record(value: unknown): Record<string, unknown> | null {
  return typeof value === "object" && value !== null && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : null;
}

function list(value: unknown): unknown[] {
  return Array.isArray(value) ? value : [];
}

export function readConnection(raw: unknown): LinkedAccount | null {
  const entry = record(raw);
  const provider = text(entry?.provider);
  const name = text(entry?.display_name);
  if (entry === null || provider === null || name === null || !PROVIDER_IDS.has(provider)) {
    return null;
  }
  return {
    provider: provider as ConnectionProvider,
    display_name: name,
    url: text(entry.url),
    visible: entry.visible !== false,
  };
}

export function readDetails(raw: unknown): ProfileDetails | null {
  const entry = record(raw);
  if (entry === null) {
    return null;
  }
  const theme = record(entry.theme);
  const primary = count(theme?.primary);
  const accent = count(theme?.accent);
  return {
    pronouns: text(entry.pronouns),
    theme: primary === null || accent === null ? null : { primary, accent },
    avatar_decoration: text(entry.avatar_decoration),
    showcase_games: list(entry.showcase_games).filter((game): game is string => typeof game === "string"),
    connections: list(entry.connections).flatMap((item) => {
      const linked = readConnection(item);
      return linked === null ? [] : [linked];
    }),
    badges: list(entry.badges).filter((badge): badge is ProfileBadge => typeof badge === "string" && BADGES.has(badge)),
    created_at: count(entry.created_at) ?? 0,
    guild_joined_at: count(entry.guild_joined_at),
    recent_activities: list(entry.recent_activities).flatMap((item) => {
      const activity = record(item);
      const kind = text(activity?.kind);
      const name = text(activity?.name);
      const started = count(activity?.started_at);
      const ended = count(activity?.ended_at);
      if (kind === null || name === null || started === null || ended === null || !RECENT_KINDS.has(kind)) {
        return [];
      }
      return [{ kind: kind as RecentKind, name, details: text(activity?.details), started_at: started, ended_at: ended }];
    }),
    friend_nickname: text(entry.friend_nickname),
  };
}

const INLINE = /\*\*([^*\n]+)\*\*|__([^_\n]+)__|\*([^*\n]+)\*|_([^_\n]+)_|~~([^~\n]+)~~|`([^`\n]+)`|(https:\/\/[^\s<>"]+)/g;

function inline(line: string): BioSegment[] {
  const segments: BioSegment[] = [];
  let cursor = 0;
  for (const match of line.matchAll(INLINE)) {
    const start = match.index ?? 0;
    if (start > cursor) {
      segments.push({ kind: "text", text: line.slice(cursor, start) });
    }
    const [whole, bold, under, italic, soft, strike, code, link] = match;
    if (bold !== undefined || under !== undefined) {
      segments.push({ kind: "bold", text: bold ?? under ?? "" });
    } else if (italic !== undefined || soft !== undefined) {
      segments.push({ kind: "italic", text: italic ?? soft ?? "" });
    } else if (strike !== undefined) {
      segments.push({ kind: "strike", text: strike });
    } else if (code !== undefined) {
      segments.push({ kind: "code", text: code });
    } else if (link !== undefined) {
      const trimmed = link.replace(/[.,;:!?)]+$/, "");
      const href = httpsUrl(trimmed);
      segments.push(href === null ? { kind: "text", text: trimmed } : { kind: "link", text: trimmed, href });
      if (trimmed.length < link.length) {
        segments.push({ kind: "text", text: link.slice(trimmed.length) });
      }
    } else {
      segments.push({ kind: "text", text: whole });
    }
    cursor = start + whole.length;
  }
  if (cursor < line.length) {
    segments.push({ kind: "text", text: line.slice(cursor) });
  }
  return segments;
}

export function bioSegments(bio: string): BioSegment[] {
  const segments: BioSegment[] = [];
  bio.split("\n").forEach((line, index) => {
    if (index > 0) {
      segments.push({ kind: "break" });
    }
    segments.push(...inline(line));
  });
  return segments;
}
