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
  { id: "gold", label: "Halo Solaire", colors: ["#fde68a", "#f59e0b", "#b45309", "#fff7d6"] },
  { id: "aurora", label: "Anneau Prismatique", colors: ["#5eead4", "#818cf8", "#f0abfc", "#ffffff"] },
  { id: "sakura", label: "Couronne Botanique", colors: ["#fbcfe8", "#f472b6", "#86efac", "#7c4a2d"] },
  { id: "frost", label: "Éclats de Cristal", colors: ["#e0f2fe", "#7dd3fc", "#c4b5fd", "#1e3a8a"] },
  { id: "neon", label: "Circuit Cyber", colors: ["#22d3ee", "#a3e635", "#f472b6", "#0b1020"] },
  { id: "stellar", label: "Orbite Stellaire", colors: ["#e0e7ff", "#a5b4fc", "#fef08a", "#312e81"] },
  { id: "ember", label: "Braises Douces", colors: ["#fdba74", "#f97316", "#dc2626", "#fef3c7"] },
  { id: "ocean", label: "Vague Océane", colors: ["#67e8f9", "#0ea5e9", "#1d4ed8", "#e0f2fe"] },
  { id: "wings", label: "Ailes Dorées", colors: ["#fef3c7", "#fbbf24", "#d97706", "#92400e"] },
  { id: "ivy", label: "Lierre d'Automne", colors: ["#65a30d", "#ea580c", "#78350f", "#bef264"] },
  { id: "nebula", label: "Nébuleuse", colors: ["#c084fc", "#6366f1", "#ec4899", "#1e1b4b"] },
  { id: "crest", label: "Écusson Royal", colors: ["#fde047", "#1e3a8a", "#b91c1c", "#fef9c3"] },
  { id: "dragon", label: "Dragon de Jade", colors: ["#6ee7b7", "#10b981", "#064e3b", "#fbbf24"] },
  { id: "seraph", label: "Ailes Séraphiques", colors: ["#ffffff", "#e0f2fe", "#bae6fd", "#fde68a"] },
  { id: "amethyst", label: "Géode d'Améthyste", colors: ["#e9d5ff", "#a855f7", "#4c1d95", "#ffffff"] },
  { id: "blaze", label: "Flammes Astrales", colors: ["#e0f2fe", "#38bdf8", "#7c3aed", "#ffffff"] },
  { id: "storm", label: "Orage Électrique", colors: ["#fefce8", "#facc15", "#22d3ee", "#1e293b"] },
  { id: "bloom", label: "Couronne de Roses", colors: ["#fbcfe8", "#e11d48", "#22c55e", "#fde047"] },
  { id: "kitsune", label: "Renard Malicieux", colors: ["#fb923c", "#c2410c", "#fff7ed", "#431407"] },
  { id: "arcade", label: "Borne Arcade", colors: ["#e879f9", "#22d3ee", "#8b5cf6", "#0f0a1f"] },
  { id: "orbit", label: "Orbite Planétaire", colors: ["#a5b4fc", "#f59e0b", "#38bdf8", "#e0e7ff"] },
  { id: "laurel", label: "Couronne de Laurier", colors: ["#84cc16", "#3f6212", "#dc2626", "#facc15"] },
  { id: "pixel", label: "Anneau Pixel", colors: ["#22d3ee", "#f472b6", "#facc15", "#111827"] },
  { id: "crystal", label: "Couronne de Quartz", colors: ["#e0f2fe", "#93c5fd", "#1e40af", "#ffffff"] },
  { id: "cat", label: "Oreilles de Chat", colors: ["#f5d0a9", "#f9a8d4", "#fb7185", "#3f2a1d"] },
  { id: "constellation", label: "Constellation", colors: ["#fef9c3", "#c7d2fe", "#818cf8", "#1e1b4b"] },
];

export const EFFECT_ITEMS: readonly CosmeticItem[] = [
  { id: "borealis", label: "Aurore boréale", colors: ["#34d399", "#22d3ee", "#a78bfa", "#ffffff"] },
  { id: "starfall", label: "Pluie d'étoiles filantes", colors: ["#ffffff", "#c7d2fe", "#fde68a"] },
  { id: "embers", label: "Braises ascendantes", colors: ["#fdba74", "#f97316", "#ef4444"] },
  { id: "crystals", label: "Cristaux flottants", colors: ["#bae6fd", "#a5b4fc", "#f5d0fe", "#ffffff"] },
  { id: "spectral", label: "Onde spectrale", colors: ["#f472b6", "#818cf8", "#2dd4bf"] },
  { id: "golden_mist", label: "Brume dorée", colors: ["#fef3c7", "#fcd34d", "#f59e0b"] },
  { id: "petals", label: "Pétales au vent", colors: ["#fce7f3", "#f9a8d4", "#db2777"] },
  { id: "bubbles", label: "Bulles irisées", colors: ["#67e8f9", "#c4b5fd", "#ffffff"] },
  { id: "fireflies", label: "Lucioles", colors: ["#bef264", "#fde047", "#f59e0b"] },
  { id: "drizzle", label: "Bruine", colors: ["#e0f2fe", "#93c5fd", "#3b82f6"] },
  { id: "confetti", label: "Confettis", colors: ["#f472b6", "#facc15", "#34d399", "#60a5fa"] },
  { id: "retro_grid", label: "Grille rétro", colors: ["#e879f9", "#fb923c", "#facc15", "#1e1b4b"] },
];

export const FRAME_ITEMS: readonly CosmeticItem[] = [
  { id: "gilded", label: "Dorure", colors: ["#fde68a", "#b45309"] },
  { id: "double", label: "Double filet", colors: ["#94a3b8", "#475569"] },
  { id: "ornate", label: "Ornements", colors: ["#c4b5fd", "#6d28d9"] },
  { id: "neon_line", label: "Trait lumineux", colors: ["#22d3ee", "#e879f9"] },
  { id: "dotted", label: "Pointillés", colors: ["#f9a8d4", "#be185d"] },
  { id: "engraved", label: "Gravure", colors: ["#d6d3d1", "#57534e"] },
];

export const TAG_BADGE_ITEMS: readonly { id: string; label: string }[] = [
  { id: "shield", label: "Bouclier" },
  { id: "flame", label: "Flamme" },
  { id: "bolt", label: "Éclair" },
  { id: "star", label: "Étoile" },
  { id: "gamepad", label: "Manette" },
  { id: "crown", label: "Couronne" },
  { id: "leaf", label: "Feuille" },
  { id: "code", label: "Code" },
  { id: "heart", label: "Cœur" },
  { id: "moon", label: "Lune" },
  { id: "sun", label: "Soleil" },
  { id: "diamond", label: "Diamant" },
  { id: "anchor", label: "Ancre" },
  { id: "rocket", label: "Fusée" },
  { id: "music", label: "Musique" },
  { id: "paw", label: "Patte" },
  { id: "flower", label: "Fleur" },
  { id: "wave", label: "Vague" },
  { id: "mountain", label: "Montagne" },
  { id: "hexagon", label: "Hexagone" },
];

export const NAME_FONT_ITEMS: readonly { id: "default" | "mono" | "serif" | "condensed" | "rounded"; label: string }[] = [
  { id: "default", label: "Défaut" },
  { id: "mono", label: "Mono" },
  { id: "serif", label: "Serif éditorial" },
  { id: "condensed", label: "Condensé" },
  { id: "rounded", label: "Arrondi" },
];

export const APP_ICON_ITEMS: readonly { id: string; label: string }[] = [
  { id: "classic", label: "Classique" },
  { id: "aurora", label: "Aurore" },
  { id: "ember", label: "Braise" },
  { id: "forest", label: "Forêt" },
  { id: "night", label: "Nuit" },
  { id: "petal", label: "Pétale" },
];

export const TYPING_ITEMS: readonly { id: string; label: string }[] = [
  { id: "dots", label: "Points" },
  { id: "wave", label: "Vague" },
  { id: "bar", label: "Barre" },
  { id: "keyboard", label: "Clavier" },
];

export const NAMEPLATE_ITEMS: readonly CosmeticItem[] = [
  { id: "dusk", label: "Crépuscule", colors: ["#f97316", "#db2777", "#7c3aed", "#1e1b4b"] },
  { id: "lagoon", label: "Lagon", colors: ["#06b6d4", "#0ea5e9", "#1e40af", "#ecfeff"] },
  { id: "forest", label: "Forêt", colors: ["#4ade80", "#16a34a", "#065f46", "#d1fae5"] },
  { id: "ember", label: "Braise", colors: ["#f59e0b", "#ea580c", "#dc2626", "#450a0a"] },
  { id: "aurora", label: "Aurore", colors: ["#22d3ee", "#a855f7", "#ec4899", "#0f172a", "#ffffff"] },
  { id: "sakura", label: "Sakura", colors: ["#fbcfe8", "#f9a8d4", "#f472b6", "#7c4a2d"] },
  { id: "cosmos", label: "Cosmos", colors: ["#312e81", "#6d28d9", "#c026d3", "#ffffff"] },
  { id: "slate", label: "Ardoise", colors: ["#94a3b8", "#64748b", "#334155", "#e2e8f0"] },
  { id: "circuit", label: "Circuit", colors: ["#0b1324", "#134e4a", "#22d3ee", "#e879f9"] },
  { id: "koi", label: "Bassin Koï", colors: ["#38bdf8", "#0ea5e9", "#0369a1", "#f97316", "#fff7ed"] },
  { id: "peaks", label: "Cimes", colors: ["#c7d2fe", "#818cf8", "#4338ca", "#f8fafc", "#1e1b4b"] },
  { id: "meadow", label: "Prairie", colors: ["#bae6fd", "#86efac", "#22c55e", "#15803d", "#fde047"] },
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

export function effectColors(id: string | null | undefined): Rgb[] {
  return rgbList(EFFECT_ITEMS.find((item) => item.id === id)?.colors ?? []);
}

export function rgbList(colors: readonly string[]): Rgb[] {
  return colors.map((hex) => {
    const value = Number.parseInt(hex.slice(1), 16);
    return [(value >> 16) & 0xff, (value >> 8) & 0xff, value & 0xff] as const;
  });
}
