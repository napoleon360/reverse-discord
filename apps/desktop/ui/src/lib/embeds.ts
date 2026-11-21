import type { Embed, EmbedThumbnail } from "./api";

export const MAX_LINK_CARDS = 4;

export type LinkSource = { url: string; host: string; path: string };

export type LinkCard = LinkSource & { embed: Embed | null };

const VIDEO_ID = /^[A-Za-z0-9_-]{11}$/;
const THEME_COLOR = /^#[0-9a-f]{6}$/i;
const THUMB_PATH = /^\/api\/v1\/embeds\/thumb\/[0-9a-f]{32}(?:_jpg)?\?sig=[0-9a-f]{32}$/;
const THUMB_EDGE_MAX = 4096;

function label(value: unknown): string | null {
  return typeof value === "string" && value.trim() !== "" ? value : null;
}

function webAddress(value: unknown): URL | null {
  if (typeof value !== "string") {
    return null;
  }
  try {
    const url = new URL(value);
    return url.protocol === "https:" ? url : null;
  } catch {
    return null;
  }
}

function edge(value: unknown): number | null {
  return typeof value === "number" && Number.isInteger(value) && value > 0 && value <= THUMB_EDGE_MAX
    ? value
    : null;
}

function readThumbnail(value: unknown): EmbedThumbnail | null {
  if (typeof value !== "object" || value === null) {
    return null;
  }
  const { url, width, height } = value as Record<string, unknown>;
  const [wide, tall] = [edge(width), edge(height)];
  if (typeof url !== "string" || !THUMB_PATH.test(url) || wide === null || tall === null) {
    return null;
  }
  return { url, width: wide, height: tall };
}

export function readEmbeds(value: unknown): Embed[] {
  const listed: Embed[] = [];
  if (!Array.isArray(value)) {
    return listed;
  }
  for (const entry of value) {
    if (typeof entry !== "object" || entry === null) {
      continue;
    }
    const payload = entry as Record<string, unknown>;
    const url = webAddress(payload.url);
    if (url === null || listed.some((known) => known.url === url.href)) {
      continue;
    }
    const color = label(payload.theme_color);
    const video = label(payload.video_id);
    listed.push({
      url: url.href,
      kind: payload.kind === "video" || payload.kind === "image" ? payload.kind : "link",
      provider: payload.provider === "youtube" ? "youtube" : "generic",
      site_name: label(payload.site_name),
      author_name: label(payload.author_name),
      title: label(payload.title),
      description: label(payload.description),
      theme_color: color !== null && THEME_COLOR.test(color) ? color.toLowerCase() : null,
      video_id: video !== null && VIDEO_ID.test(video) ? video : null,
      thumbnail: readThumbnail(payload.thumbnail),
    });
    if (listed.length === MAX_LINK_CARDS) {
      break;
    }
  }
  return listed;
}

function sourceOf(embed: Embed): LinkSource {
  const url = new URL(embed.url);
  const path = `${url.pathname}${url.search}`;
  return { url: embed.url, host: url.host, path: path === "/" ? "" : path };
}

export function linkCards(embeds: readonly Embed[], links: readonly LinkSource[]): LinkCard[] {
  const cards: LinkCard[] = embeds.map((embed) => ({ ...sourceOf(embed), embed }));
  for (const link of links) {
    if (cards.length >= MAX_LINK_CARDS) {
      break;
    }
    if (!cards.some((card) => card.url === link.url)) {
      cards.push({ ...link, embed: null });
    }
  }
  return cards;
}
