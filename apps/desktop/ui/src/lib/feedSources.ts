export type GithubFeed = "releases" | "commits";

export type FeedSource =
  | { kind: "github"; url: string; repository: string }
  | { kind: "rss"; url: string }
  | { kind: "invalid"; reason: string };

const SEGMENT = /^[A-Za-z0-9._-]{1,100}$/;
export const FEEDS_PER_GUILD = 10;

export function feedSource(raw: string, mode: GithubFeed): FeedSource {
  const trimmed = raw.trim();
  if (trimmed === "") {
    return { kind: "invalid", reason: "Collez l'adresse d'un dépôt GitHub ou d'un flux RSS/Atom." };
  }
  let url: URL;
  try {
    url = new URL(trimmed);
  } catch {
    return { kind: "invalid", reason: "Cette adresse n'est pas valide." };
  }
  if (url.protocol !== "https:") {
    return { kind: "invalid", reason: "Seules les adresses https:// sont acceptées." };
  }
  if (url.username !== "" || url.password !== "") {
    return { kind: "invalid", reason: "L'adresse ne doit pas contenir d'identifiants." };
  }
  const host = url.hostname.toLowerCase();
  if ((host === "github.com" || host === "www.github.com") && !url.pathname.endsWith(".atom")) {
    const [owner = "", rawRepo = ""] = url.pathname.split("/").filter((part) => part !== "");
    const repo = rawRepo.replace(/\.git$/, "");
    if (!SEGMENT.test(owner) || !SEGMENT.test(repo) || owner === ".." || repo === "..") {
      return { kind: "invalid", reason: "Indiquez un dépôt de la forme github.com/propriétaire/dépôt." };
    }
    return {
      kind: "github",
      url: `https://github.com/${owner}/${repo}/${mode}.atom`,
      repository: `${owner}/${repo}`,
    };
  }
  url.hash = "";
  return { kind: "rss", url: url.toString() };
}

export function feedStatus(feed: { disabled: boolean; error_count: number; last_error?: string | null }): string {
  if (feed.disabled) {
    return feed.last_error ? `Désactivé : ${feed.last_error}` : "Désactivé";
  }
  if (feed.error_count > 0) {
    return `${feed.error_count} échec${feed.error_count > 1 ? "s" : ""} récent${feed.error_count > 1 ? "s" : ""}`;
  }
  return "Actif";
}
