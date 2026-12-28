import type { Id } from "./api";
import type { IconName } from "./icons";

export type DiscoverCategory =
  | "gaming"
  | "music"
  | "entertainment"
  | "science_tech"
  | "education"
  | "student_hubs";

export type DiscoverTab = "home" | DiscoverCategory;

export type AppDiscoverCategory = "games" | "entertainment" | "moderation_tools" | "social" | "services";

export type AppDiscoverTab = "now" | AppDiscoverCategory;

export type DiscoverSection = "servers" | "applications";

export type DiscoverableGuild = {
  id: Id;
  name: string;
  description: string;
  category: DiscoverCategory | null;
  icon_url: string | null;
  banner_url: string | null;
  member_count: number;
  online_count: number;
  joined: boolean;
  verified: boolean;
  applications?: boolean;
};

export type DiscoverableApp = {
  id: Id;
  bot_id: Id;
  name: string;
  description: string;
  category: AppDiscoverCategory | null;
  tags: string[];
  icon_url: string | null;
  banner_url: string | null;
  guild_count: number;
  command_count: number;
  verified: boolean;
  can_install: boolean;
};

export type GuildDiscovery = {
  is_discoverable: boolean;
  category: DiscoverCategory | null;
  description: string;
  verified?: boolean;
};

export type ApplicationDiscovery = {
  is_discoverable: boolean;
  category: AppDiscoverCategory | null;
  tags: string[];
  verified: boolean;
};

export type DiscoverEntry<T> = { id: T; label: string; icon: IconName };

export const DISCOVER_DESCRIPTION_MAX = 300;
export const DISCOVER_QUERY_MAX = 100;
export const APP_TAGS_MAX = 3;
export const APP_TAG_MIN = 2;
export const APP_TAG_MAX = 24;
export const BANNER_TONES = 6;

export const DISCOVER_TABS: ReadonlyArray<DiscoverEntry<DiscoverTab>> = [
  { id: "home", label: "Accueil", icon: "home" },
  { id: "gaming", label: "Gaming", icon: "gamepad" },
  { id: "music", label: "Musique", icon: "music" },
  { id: "entertainment", label: "Divertissement", icon: "sparkle" },
  { id: "science_tech", label: "Science et technologie", icon: "activity" },
  { id: "education", label: "Éducation", icon: "notebook" },
  { id: "student_hubs", label: "Pôles étudiants", icon: "graduation" },
];

export const APP_DISCOVER_TABS: ReadonlyArray<DiscoverEntry<AppDiscoverTab>> = [
  { id: "now", label: "En ce moment", icon: "star" },
  { id: "games", label: "Jeux", icon: "gamepad" },
  { id: "entertainment", label: "Divertissements", icon: "play" },
  { id: "moderation_tools", label: "Modération et Outils", icon: "shield" },
  { id: "social", label: "Social", icon: "users" },
  { id: "services", label: "Services", icon: "server" },
];

export const DISCOVER_SECTIONS: ReadonlyArray<DiscoverEntry<DiscoverSection>> = [
  { id: "applications", label: "Applications", icon: "bot" },
  { id: "servers", label: "Serveurs", icon: "server" },
];

export const DISCOVER_HERO: Readonly<Record<DiscoverSection, { title: string; subtitle: string; search: string }>> = {
  servers: {
    title: "TROUVEZ VOTRE COMMUNAUTÉ SUR RCORD",
    subtitle: "Des jeux à la musique en passant par les études, il y a une place pour vous sur cette instance.",
    search: "Rechercher un serveur",
  },
  applications: {
    title: "TROUVEZ DES CHOSES À FAIRE ENSEMBLE",
    subtitle: "Jeux, modération, services : ajoutez en un clic les applications de l'instance à vos serveurs.",
    search: "Rechercher une application",
  },
};

export function categoryLabel(category: DiscoverCategory | null): string {
  return DISCOVER_TABS.find((tab) => tab.id === category)?.label ?? "Communauté";
}

export function appCategoryLabel(category: AppDiscoverCategory | null): string {
  return APP_DISCOVER_TABS.find((tab) => tab.id === category)?.label ?? "Application";
}

export function discoverQuery(tab: DiscoverTab | AppDiscoverTab, search: string): string {
  const params = new URLSearchParams();
  if (tab !== "home" && tab !== "now") {
    params.set("category", tab);
  }
  const text = search.trim().slice(0, DISCOVER_QUERY_MAX);
  if (text !== "") {
    params.set("q", text);
  }
  const query = params.toString();
  return query === "" ? "" : `?${query}`;
}

function safeCount(count: number): number {
  return Number.isFinite(count) && count > 0 ? Math.floor(count) : 0;
}

export function countLabel(count: number, word: string): string {
  const safe = safeCount(count);
  return `${safe.toLocaleString("fr-FR")} ${word}${safe > 1 ? "s" : ""}`;
}

export function onlineLabel(count: number): string {
  return `${safeCount(count).toLocaleString("fr-FR")} en ligne`;
}

export function searchKey(text: string): string {
  return text.trim().slice(0, DISCOVER_QUERY_MAX).toLowerCase();
}

export function matchesSearch(fields: readonly string[], search: string): boolean {
  const key = searchKey(search);
  return key === "" || fields.some((field) => field.toLowerCase().includes(key));
}

export function filterGuilds(guilds: readonly DiscoverableGuild[], tab: DiscoverTab, search: string): DiscoverableGuild[] {
  return guilds.filter(
    (guild) => (tab === "home" || guild.category === tab) && matchesSearch([guild.name, guild.description], search),
  );
}

export function filterApps(apps: readonly DiscoverableApp[], tab: AppDiscoverTab, search: string): DiscoverableApp[] {
  return apps.filter(
    (entry) =>
      (tab === "now" || entry.category === tab) &&
      matchesSearch([entry.name, entry.description, ...entry.tags], search),
  );
}

export function bannerTone(id: string): number {
  let hash = 0;
  for (const char of id) {
    hash = (hash * 31 + char.charCodeAt(0)) % 9973;
  }
  return hash % BANNER_TONES;
}

export function cleanTags(raw: readonly string[]): { tags: string[]; problem: string | null } {
  const tags: string[] = [];
  for (const entry of raw) {
    const tag = entry.split(/\s+/).filter((part) => part !== "").join(" ");
    if (tag === "") {
      continue;
    }
    const length = [...tag].length;
    if (length < APP_TAG_MIN || length > APP_TAG_MAX) {
      return { tags, problem: `Un tag contient de ${APP_TAG_MIN} à ${APP_TAG_MAX} caractères.` };
    }
    if (!tags.some((kept) => kept.toLowerCase() === tag.toLowerCase())) {
      tags.push(tag);
    }
  }
  if (tags.length > APP_TAGS_MAX) {
    return { tags: tags.slice(0, APP_TAGS_MAX), problem: `${APP_TAGS_MAX} tags au plus.` };
  }
  return { tags, problem: null };
}

function text(value: unknown): string {
  return typeof value === "string" ? value : "";
}

function optionalText(value: unknown): string | null {
  return typeof value === "string" && value !== "" ? value : null;
}

function count(value: unknown): number {
  return typeof value === "number" && Number.isFinite(value) ? value : 0;
}

function records(raw: unknown): Record<string, unknown>[] {
  if (!Array.isArray(raw)) {
    return [];
  }
  return raw.filter(
    (entry): entry is Record<string, unknown> =>
      typeof entry === "object" && entry !== null && typeof (entry as Record<string, unknown>).id === "string",
  );
}

export function readDiscoverable(raw: unknown): DiscoverableGuild[] {
  return records(raw)
    .filter((record) => typeof record.name === "string")
    .map((record) => ({
      id: record.id as string,
      name: record.name as string,
      description: text(record.description),
      category: DISCOVER_TABS.some((tab) => tab.id !== "home" && tab.id === record.category)
        ? (record.category as DiscoverCategory)
        : null,
      icon_url: optionalText(record.icon_url),
      banner_url: optionalText(record.banner_url),
      member_count: count(record.member_count),
      online_count: count(record.online_count),
      joined: record.joined === true,
      verified: record.verified === true,
      applications: record.applications === true,
    }));
}

export function readDiscoverableApps(raw: unknown): DiscoverableApp[] {
  return records(raw)
    .filter((record) => typeof record.name === "string" && typeof record.bot_id === "string")
    .map((record) => ({
      id: record.id as string,
      bot_id: record.bot_id as string,
      name: record.name as string,
      description: text(record.description),
      category: APP_DISCOVER_TABS.some((tab) => tab.id !== "now" && tab.id === record.category)
        ? (record.category as AppDiscoverCategory)
        : null,
      tags: Array.isArray(record.tags) ? record.tags.filter((tag): tag is string => typeof tag === "string") : [],
      icon_url: optionalText(record.icon_url),
      banner_url: optionalText(record.banner_url),
      guild_count: count(record.guild_count),
      command_count: count(record.command_count),
      verified: record.verified === true,
      can_install: record.can_install === true,
    }));
}
