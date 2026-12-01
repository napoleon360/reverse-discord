export type ImageSlot = "avatar" | "banner" | "icon" | "guild-banner" | "group-icon";

export const ANIMATION_TOO_LARGE_CODE = 40098;
export const IMAGE_TOO_LARGE_CODE = 40099;
export const IMAGE_UNREADABLE_CODE = 40100;
export const BAD_REQUEST_CODE = 40000;

const MIB = 1024 * 1024;

function wide(slot: ImageSlot): boolean {
  return slot === "banner" || slot === "guild-banner";
}

function sizeLabel(bytes: number): string {
  return `${Math.round(bytes / MIB)} Mio`;
}

export function imageRefusal(slot: ImageSlot, code: number | null, status: number, ceilingBytes: number): string | null {
  if (code === ANIMATION_TOO_LARGE_CODE) {
    return wide(slot)
      ? "GIF trop long pour une bannière : 460 images au plus en 960 × 540 (environ 30 s à 15 images/s). Raccourcissez l'animation ou réduisez ses dimensions."
      : "GIF trop long : 2 000 images et 400 millions de pixels cumulés (largeur × hauteur × images) au plus. Raccourcissez l'animation ou réduisez ses dimensions.";
  }
  if (code === IMAGE_TOO_LARGE_CODE) {
    return "Image trop grande : 16 384 pixels de côté et 40 millions de pixels au plus. Réduisez ses dimensions.";
  }
  if (code === IMAGE_UNREADABLE_CODE) {
    return "Image illisible : le fichier est tronqué ou abîmé. Réenregistrez-le en PNG, JPEG, GIF ou WebP.";
  }
  if (status === 413) {
    return `Image trop volumineuse : ${sizeLabel(ceilingBytes)} au plus.`;
  }
  if (status === 400 && (code === null || code === BAD_REQUEST_CODE)) {
    return "Format refusé : envoyez une image PNG, JPEG, GIF ou WebP.";
  }
  return null;
}
