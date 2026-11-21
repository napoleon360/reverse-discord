import type { Embed } from "./api";

export const PLAYER_ORIGIN = "https://www.youtube-nocookie.com";
export const PLAYER_ALLOW =
  "accelerometer; autoplay; clipboard-write; encrypted-media; picture-in-picture; fullscreen";
export const PLAYER_REFERRER = "strict-origin-when-cross-origin";
export const PLAYER_SANDBOX =
  "allow-scripts allow-same-origin allow-presentation allow-popups allow-popups-to-escape-sandbox";
export const CARD_IMAGE_MAX_WIDTH = 400;
export const CARD_IMAGE_MAX_HEIGHT = 300;

const VIDEO_ID = /^[A-Za-z0-9_-]{11}$/;
const THEME_COLOR = /^#[0-9a-f]{6}$/i;

export function playerUrl(embed: Embed | null): string | null {
  if (embed === null || embed.provider !== "youtube" || embed.video_id === null) {
    return null;
  }
  return VIDEO_ID.test(embed.video_id)
    ? `${PLAYER_ORIGIN}/embed/${embed.video_id}?autoplay=1&rel=0`
    : null;
}

export function accentOf(embed: Embed | null): string | null {
  const color = embed?.theme_color ?? null;
  return color !== null && THEME_COLOR.test(color) ? color : null;
}

export function imageBox(width: number, height: number): { width: number; height: number } {
  const scale = Math.min(CARD_IMAGE_MAX_WIDTH / width, CARD_IMAGE_MAX_HEIGHT / height, 1);
  return {
    width: Math.max(Math.round(width * scale), 1),
    height: Math.max(Math.round(height * scale), 1),
  };
}
