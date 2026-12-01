import type { MotionState } from "./avatarMotion";

export type PictureMotion = { motion: MotionState; hovering?: boolean; always?: boolean };

export function animatedAvatarUrl(url: string | null): string | null {
  if (url === null) {
    return null;
  }
  const name = url.slice(url.lastIndexOf("/") + 1);
  return name.startsWith("a_") && url.includes("/api/v1/avatars/") ? `${url}_gif` : null;
}

export function pickPicture(still: string | null, options: PictureMotion): string | null {
  if (still === null || options.motion.reduced) {
    return still;
  }
  const moving = options.always === true || options.hovering === true || options.motion.pref === "always";
  return moving ? (animatedAvatarUrl(still) ?? still) : still;
}
