import type { Rgb } from "./contrast";

export type CosmeticItem = { id: string; label: string; colors: readonly string[] };

export type ThemePreset = { id: string; label: string; primary: number; accent: number };

export type ThemeSurface = {
  sidebar: string;
  hover: string;
  text: string;
  strong: string;
  muted: string;
  faint: string;
};

export const DECORATION_ITEMS: readonly CosmeticItem[] = [
  { id: "gold", label: "Halo Solaire", colors: ["#fde68a", "#f59e0b", "#b45309"] },
  { id: "aurora", label: "Anneau Prismatique", colors: ["#5eead4", "#818cf8", "#f0abfc"] },
  { id: "sakura", label: "Couronne Botanique", colors: ["#fbcfe8", "#f472b6", "#86efac"] },
  { id: "frost", label: "Éclats de Cristal", colors: ["#e0f2fe", "#7dd3fc", "#c4b5fd"] },
  { id: "neon", label: "Circuit Cyber", colors: ["#22d3ee", "#a3e635", "#f472b6"] },
  { id: "stellar", label: "Orbite Stellaire", colors: ["#e0e7ff", "#a5b4fc", "#fef08a"] },
  { id: "ember", label: "Braises Douces", colors: ["#fdba74", "#f97316", "#dc2626"] },
  { id: "ocean", label: "Vague Océane", colors: ["#67e8f9", "#0ea5e9", "#1d4ed8"] },
  { id: "wings", label: "Ailes Dorées", colors: ["#fef3c7", "#fbbf24", "#d97706"] },
  { id: "ivy", label: "Lierre d'Automne", colors: ["#bef264", "#ea580c", "#92400e"] },
  { id: "nebula", label: "Nébuleuse", colors: ["#c084fc", "#6366f1", "#ec4899"] },
  { id: "crest", label: "Écusson Royal", colors: ["#fde047", "#1e3a8a", "#b91c1c"] },
];

export const EFFECT_ITEMS: readonly CosmeticItem[] = [
  { id: "borealis", label: "Aurore boréale", colors: ["#34d399", "#22d3ee", "#a78bfa"] },
  { id: "starfall", label: "Pluie d'étoiles fines", colors: ["#ffffff", "#c7d2fe", "#fde68a"] },
  { id: "embers", label: "Braises ascendantes", colors: ["#fdba74", "#f97316", "#ef4444"] },
  { id: "crystals", label: "Cristaux flottants", colors: ["#bae6fd", "#a5b4fc", "#f5d0fe"] },
  { id: "spectral", label: "Onde spectrale", colors: ["#f472b6", "#818cf8", "#2dd4bf"] },
  { id: "golden_mist", label: "Brume dorée", colors: ["#fef3c7", "#fcd34d", "#f59e0b"] },
];

export const NAMEPLATE_ITEMS: readonly CosmeticItem[] = [
  { id: "dusk", label: "Crépuscule", colors: ["#f97316", "#db2777", "#7c3aed"] },
  { id: "lagoon", label: "Lagon", colors: ["#06b6d4", "#0ea5e9", "#3b82f6"] },
  { id: "forest", label: "Forêt", colors: ["#4ade80", "#16a34a", "#065f46"] },
  { id: "ember", label: "Braise", colors: ["#f59e0b", "#ea580c", "#dc2626"] },
  { id: "aurora", label: "Aurore", colors: ["#22d3ee", "#a855f7", "#ec4899"] },
  { id: "sakura", label: "Sakura", colors: ["#fbcfe8", "#f9a8d4", "#f472b6"] },
  { id: "cosmos", label: "Cosmos", colors: ["#312e81", "#6d28d9", "#c026d3"] },
  { id: "slate", label: "Ardoise", colors: ["#94a3b8", "#64748b", "#334155"] },
];

export const THEME_PRESETS: readonly ThemePreset[] = [
  { id: "twilight", label: "Crépuscule", primary: 0x1e2a44, accent: 0xf2c14e },
  { id: "lagoon", label: "Lagon", primary: 0x0e7490, accent: 0x1e3a8a },
  { id: "orchard", label: "Verger", primary: 0x14532d, accent: 0x84cc16 },
  { id: "rose", label: "Rose poudré", primary: 0xfbcfe8, accent: 0xf9a8d4 },
  { id: "ember", label: "Braise", primary: 0x7f1d1d, accent: 0xf97316 },
  { id: "mist", label: "Brume", primary: 0xe2e8f0, accent: 0x94a3b8 },
  { id: "violet", label: "Améthyste", primary: 0x4c1d95, accent: 0xc084fc },
  { id: "sand", label: "Dune", primary: 0xfde68a, accent: 0xd97706 },
  { id: "night", label: "Nuit", primary: 0x0f172a, accent: 0x334155 },
  { id: "mint", label: "Menthe", primary: 0xccfbf1, accent: 0x2dd4bf },
];

const DARK_TEXT = { text: "#e2e5ea", strong: "#f3f4f6", muted: "#b6bcc8", faint: "#9ca3af" };

export const THEME_SURFACES: Readonly<Record<string, ThemeSurface>> = {
  dark: { sidebar: "#171a21", hover: "#252a36", ...DARK_TEXT },
  light: {
    sidebar: "#eef1f6",
    hover: "#ffffff",
    text: "#1f2937",
    strong: "#111827",
    muted: "#465061",
    faint: "#565e6c",
  },
  midnight_obsidian: { sidebar: "#0d0d13", hover: "#1a1a24", ...DARK_TEXT },
  abyssal_cyan: { sidebar: "#06161f", hover: "#0f2733", ...DARK_TEXT },
  crimson_eclipse: { sidebar: "#180b10", hover: "#29151d", ...DARK_TEXT },
  emerald_forest: { sidebar: "#0a1711", hover: "#13291f", ...DARK_TEXT },
};

function labelOf(items: readonly CosmeticItem[], id: string | null | undefined): string | null {
  return items.find((item) => item.id === id)?.label ?? null;
}

export function decorationLabel(id: string | null | undefined): string | null {
  return labelOf(DECORATION_ITEMS, id);
}

export function effectLabel(id: string | null | undefined): string | null {
  return labelOf(EFFECT_ITEMS, id);
}

export function nameplateLabel(id: string | null | undefined): string | null {
  return labelOf(NAMEPLATE_ITEMS, id);
}

export function rgbList(colors: readonly string[]): Rgb[] {
  return colors.map((hex) => {
    const value = Number.parseInt(hex.slice(1), 16);
    return [(value >> 16) & 0xff, (value >> 8) & 0xff, value & 0xff] as const;
  });
}
