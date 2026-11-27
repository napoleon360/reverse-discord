import type { Id } from "./api";
import type { IconName } from "./icons";

export type DiscoverCategory = "gaming" | "music" | "entertainment" | "science_tech" | "education";

export type DiscoverTab = "home" | DiscoverCategory;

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
};

export type GuildDiscovery = {
  is_discoverable: boolean;
  category: DiscoverCategory | null;
  description: string;
};

export const DISCOVER_DESCRIPTION_MAX = 300;
export const DISCOVER_QUERY_MAX = 100;

export const DISCOVER_TABS: ReadonlyArray<{ id: DiscoverTab; label: string; icon: IconName }> = [
  { id: "home", label: "Accueil", icon: "home" },
  { id: "gaming", label: "Gaming", icon: "gamepad" },
  { id: "music", label: "Musique", icon: "music" },
  { id: "entertainment", label: "Divertissement", icon: "sparkle" },
  { id: "science_tech", label: "Science et technologie", icon: "activity" },
  { id: "education", label: "Éducation", icon: "notebook" },
];

export function categoryLabel(category: DiscoverCategory | null): string {
  return DISCOVER_TABS.find((tab) => tab.id === category)?.label ?? "Communauté";
}

export function discoverQuery(tab: DiscoverTab, search: string): string {
  const params = new URLSearchParams();
  if (tab !== "home") {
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

export function readDiscoverable(raw: unknown): DiscoverableGuild[] {
  if (!Array.isArray(raw)) {
    return [];
  }
  return raw.flatMap((entry): DiscoverableGuild[] => {
    if (typeof entry !== "object" || entry === null) {
      return [];
    }
    const record = entry as Record<string, unknown>;
    if (typeof record.id !== "string" || typeof record.name !== "string") {
      return [];
    }
    const category = DISCOVER_TABS.some((tab) => tab.id !== "home" && tab.id === record.category)
      ? (record.category as DiscoverCategory)
      : null;
    return [
      {
        id: record.id,
        name: record.name,
        description: typeof record.description === "string" ? record.description : "",
        category,
        icon_url: typeof record.icon_url === "string" ? record.icon_url : null,
        banner_url: typeof record.banner_url === "string" ? record.banner_url : null,
        member_count: typeof record.member_count === "number" ? record.member_count : 0,
        online_count: typeof record.online_count === "number" ? record.online_count : 0,
        joined: record.joined === true,
      },
    ];
  });
}
