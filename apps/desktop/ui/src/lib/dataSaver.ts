export type MediaKind = "image" | "audio" | "video" | "file";

export const LIGHT_IMAGE_BYTES = 256 * 1024;

const MEGABYTE = 1024 * 1024;

export function heldBack(saver: boolean, kind: MediaKind, contentType: string | null, bytes: number): boolean {
  if (!saver) {
    return false;
  }
  if (contentType === "image/gif" || kind === "video") {
    return true;
  }
  return kind === "image" && bytes > LIGHT_IMAGE_BYTES;
}

export function megabytes(bytes: number): string {
  const safe = Number.isFinite(bytes) && bytes > 0 ? bytes : 0;
  const tenths = Math.round((safe / MEGABYTE) * 10);
  if (tenths < 1) {
    return "< 0,1 Mo";
  }
  const whole = Math.floor(tenths / 10);
  const fraction = tenths % 10;
  return `${whole},${fraction} Mo`;
}

export function loadLabel(bytes: number): string {
  return `Cliquer pour charger · ${megabytes(bytes)}`;
}

export function embedsHeld(saver: boolean, revealed: boolean): boolean {
  return saver && !revealed;
}
