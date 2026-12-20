import type { UserTheme } from "../customTheme";
import { buildArchive, modSlug } from "./modFormat";
import type { VerifiedMod } from "./modFormat";

export const THEME_STYLE_PATH = "styles/theme.css";

export function themeFromMod(mod: VerifiedMod, id: string, now: number): UserTheme {
  return {
    id,
    name: mod.manifest.name,
    enabled: true,
    css: mod.styles.map((style) => style.css).join("\n"),
    updatedAt: now,
    origin: {
      modId: mod.manifest.id,
      version: mod.manifest.version,
      author: mod.manifest.author,
      description: mod.manifest.description,
    },
  };
}

export function themeModId(theme: UserTheme): string {
  if (theme.origin !== undefined) {
    return theme.origin.modId;
  }
  return `local.${modSlug(theme.name)}.${theme.id.slice(0, 8)}`.slice(0, 64).replace(/[.-]+$/, "");
}

export function themeArchive(theme: UserTheme, fallbackAuthor: string): Promise<Uint8Array> {
  return buildArchive(
    {
      id: themeModId(theme),
      name: theme.name,
      version: theme.origin?.version ?? "1.0.0",
      author: theme.origin?.author ?? (fallbackAuthor.trim() === "" ? "Anonyme" : fallbackAuthor.trim().slice(0, 64)),
      description: theme.origin?.description ?? "",
      class: "theme",
      styles: [THEME_STYLE_PATH],
    },
    [{ path: THEME_STYLE_PATH, bytes: new TextEncoder().encode(theme.css) }],
  );
}

export function replacedTheme(themes: readonly UserTheme[], modId: string): UserTheme | null {
  return themes.find((theme) => themeModId(theme) === modId) ?? null;
}
