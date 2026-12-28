import type { RoleStyle } from "./api";
import { roleColor } from "./permissions";

export const ROLE_COLOR_DEFAULT = "#99aab5";

export const ROLE_SWATCHES: readonly number[] = [
  0x1abc9c, 0x2ecc71, 0x3498db, 0x9b59b6, 0xe91e63, 0xf1c40f, 0xe67e22, 0xe74c3c, 0x95a5a6, 0x607d8b,
  0x11806a, 0x1f8b4c, 0x206694, 0x71368a, 0xad1457, 0xc27c0e, 0xa84300, 0x992d22, 0x979c9f, 0x546e7a,
];

export const ROLE_STYLES: readonly { style: RoleStyle; label: string }[] = [
  { style: "solid", label: "Couleur unie" },
  { style: "gradient", label: "Dégradé" },
  { style: "holographic", label: "Holographique" },
];

export function secondaryOf(color: number): number {
  const index = ROLE_SWATCHES.indexOf(color);
  const next = ROLE_SWATCHES[(index + 3) % 10];
  return next === color ? ROLE_SWATCHES[0] : next;
}

export function hexToColor(hex: string): number {
  const parsed = Number.parseInt(hex.replace(/^#/, ""), 16);
  return Number.isFinite(parsed) ? Math.min(Math.max(parsed, 0), 0xffffff) : 0;
}

export function pickedRoleColor(hex: string): number {
  const trimmed = hex.trim();
  if (!/^#?[0-9a-f]{6}$/i.test(trimmed)) {
    return 0;
  }
  const value = hexToColor(trimmed);
  return value === 0 ? 1 : value;
}

export function roleColorHex(color: number): string {
  return roleColor(color) ?? ROLE_COLOR_DEFAULT;
}
