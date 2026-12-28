export type ProfileTheme = { primary: number; accent: number };

export type ProfileBadge =
  | "system"
  | "official"
  | "bot"
  | "founder"
  | "instance_admin"
  | "guild_moderator"
  | "active_developer"
  | "pioneer"
  | "long_time_member"
  | "guild_supporter";

export type BadgeTier = "bronze" | "silver" | "gold" | "platinum";

export type RankedKind = "seniority" | "voice_hours" | "stream_hours" | "game_hours" | "game_wins";

export type RankedBadge = { kind: RankedKind; tier: BadgeTier; value: number };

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
  connections: unknown[];
  badges: ProfileBadge[];
  ranked_badges: RankedBadge[];
  hide_activity_badges: boolean | null;
  created_at: number;
  guild_joined_at: number | null;
  recent_activities: RecentActivity[];
  friend_nickname: string | null;
};

export type BioSegment =
  | { kind: "text" | "bold" | "italic" | "underline" | "code" | "strike"; text: string }
  | { kind: "link"; text: string; href: string }
  | { kind: "break" };

export const PRONOUNS_MAX = 40;
export const GAMES_MAX = 5;
export const GAME_MAX = 64;
export const PROFILE_URL_MAX = 512;
export const NICKNAME_MAX = 32;
export const NOTE_SAVE_DELAY_MS = 800;

export const BADGE_LABELS: Readonly<Record<ProfileBadge, string>> = {
  system: "Système",
  official: "Bot officiel de l’instance",
  bot: "Bot",
  founder: "Fondateur de l’instance",
  instance_admin: "Administrateur de l’instance",
  guild_moderator: "Modérateur du serveur",
  active_developer: "Développeur actif",
  pioneer: "Pionnier",
  long_time_member: "Membre de longue date",
  guild_supporter: "Soutient ce serveur",
};

export const BADGE_HINTS: Readonly<Record<ProfileBadge, string>> = {
  system: "Compte du système rcord : annonces et messages automatiques de l’instance.",
  official: "Bot officiel installé par l’administrateur de cette instance.",
  bot: "Application automatisée, pilotée par un programme.",
  founder: "Premier compte créé sur cette instance.",
  instance_admin: "Administre cette instance rcord.",
  guild_moderator: "Peut exclure, bannir, mettre en sourdine ou gérer les messages de ce serveur.",
  active_developer: "A créé au moins une application dans le Portail Développeur.",
  pioneer: "Compte créé dans les 90 premiers jours de l’instance.",
  long_time_member: "Compte créé il y a plus d’un an.",
  guild_supporter: "A placé un soutien sur ce serveur. Ce badge ne paraît qu’ici.",
};

export const TIER_LABELS: Readonly<Record<BadgeTier, string>> = {
  bronze: "Bronze",
  silver: "Argent",
  gold: "Or",
  platinum: "Platine",
};

export const RANKED_LABELS: Readonly<Record<RankedKind, string>> = {
  seniority: "Ancienneté",
  voice_hours: "Vocal",
  stream_hours: "Diffusion",
  game_hours: "Mini-jeux",
  game_wins: "Victoires",
};

export const RANKED_STEPS: Readonly<Record<RankedKind, readonly [number, number, number, number]>> = {
  seniority: [91, 182, 365, 730],
  voice_hours: [1, 10, 50, 200],
  stream_hours: [1, 10, 50, 200],
  game_hours: [1, 10, 50, 200],
  game_wins: [1, 10, 50, 200],
};

const TIERS: readonly BadgeTier[] = ["bronze", "silver", "gold", "platinum"];

function plural(value: number, one: string, many: string): string {
  return `${value.toLocaleString("fr-FR")} ${value > 1 ? many : one}`;
}

const SENIORITY_SPANS: readonly string[] = ["3 mois", "6 mois", "1 an", "2 ans"];

function amount(kind: Exclude<RankedKind, "seniority">, value: number): string {
  if (kind === "game_wins") {
    return plural(value, "victoire", "victoires");
  }
  return plural(value, "heure", "heures");
}

const RANKED_WHAT: Readonly<Record<Exclude<RankedKind, "seniority">, string>> = {
  voice_hours: "en vocal avec d’autres membres",
  stream_hours: "de diffusion devant d’autres membres",
  game_hours: "de mini-jeux en partie",
  game_wins: "en mini-jeux, sur les serveurs qui gardent leurs statistiques",
};

export function rankedName(badge: RankedBadge): string {
  return `${RANKED_LABELS[badge.kind]} · ${TIER_LABELS[badge.tier]}`;
}

export function rankedHint(badge: RankedBadge): string {
  const kind = badge.kind;
  const steps = RANKED_STEPS[kind];
  const at = TIERS.indexOf(badge.tier);
  const next = at + 1;
  const reached =
    kind === "seniority" ? `Compte créé il y a plus de ${SENIORITY_SPANS[at]}.` : `${amount(kind, badge.value)} ${RANKED_WHAT[kind]}.`;
  if (next >= steps.length) {
    return `${reached} Palier le plus haut atteint.`;
  }
  const goal = kind === "seniority" ? SENIORITY_SPANS[next] : amount(kind, steps[next]);
  return `${reached} Prochain palier, ${TIER_LABELS[TIERS[next]].toLowerCase()} : ${goal}.`;
}

export function shownBadges(badges: readonly ProfileBadge[], ranked: readonly RankedBadge[]): ProfileBadge[] {
  const senior = ranked.some((badge) => badge.kind === "seniority");
  return badges.filter((badge) => !(senior && badge === "long_time_member"));
}

const RANKED_KINDS = new Set<string>(Object.keys(RANKED_LABELS));

export const RECENT_LABELS: Readonly<Record<RecentKind, string>> = {
  playing: "A joué à",
  listening: "A écouté",
  watching: "A regardé",
  streaming: "A diffusé",
};

const BADGES = new Set<string>(Object.keys(BADGE_LABELS));
const RECENT_KINDS = new Set<string>(Object.keys(RECENT_LABELS));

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
  if (text === "" || [...text].length > PROFILE_URL_MAX || /[\s\\"<>\p{Cc}]/u.test(text)) {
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
    connections: list(entry.connections),
    badges: list(entry.badges).filter((badge): badge is ProfileBadge => typeof badge === "string" && BADGES.has(badge)),
    ranked_badges: list(entry.ranked_badges).flatMap((item) => {
      const badge = record(item);
      const kind = text(badge?.kind);
      const tier = text(badge?.tier);
      const value = count(badge?.value);
      if (kind === null || tier === null || value === null || !RANKED_KINDS.has(kind) || !TIERS.includes(tier as BadgeTier)) {
        return [];
      }
      return [{ kind: kind as RankedKind, tier: tier as BadgeTier, value }];
    }),
    hide_activity_badges: typeof entry.hide_activity_badges === "boolean" ? entry.hide_activity_badges : null,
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
    if (bold !== undefined) {
      segments.push({ kind: "bold", text: bold });
    } else if (under !== undefined) {
      segments.push({ kind: "underline", text: under });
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

export function clipBioSegments(segments: readonly BioSegment[], limit: number): { segments: BioSegment[]; clipped: boolean } {
  const kept: BioSegment[] = [];
  let left = limit;
  for (const segment of segments) {
    if (segment.kind === "break") {
      if (left <= 0) {
        return { segments: kept, clipped: true };
      }
      kept.push(segment);
      left -= 1;
      continue;
    }
    const chars = Array.from(segment.text);
    if (chars.length <= left) {
      kept.push(segment);
      left -= chars.length;
      continue;
    }
    const cut = `${chars.slice(0, Math.max(left - 1, 0)).join("").trimEnd()}…`;
    kept.push(segment.kind === "link" ? { kind: "text", text: cut } : { ...segment, text: cut });
    return { segments: kept, clipped: true };
  }
  return { segments: kept, clipped: false };
}

export const BIO_POPOUT_CHARS = 190;

export function clippedBio(bio: string, limit = BIO_POPOUT_CHARS): { text: string; segments: BioSegment[]; clipped: boolean } {
  const kept = clipBioSegments(bioSegments(bio.trim()), limit);
  const text = kept.segments.map((segment) => (segment.kind === "break" ? "\n" : segment.text)).join("");
  return { text, segments: kept.segments, clipped: kept.clipped };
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
