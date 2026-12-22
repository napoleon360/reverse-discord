import { addTheme, removeTheme } from "../customTheme";
import type { UserTheme } from "../customTheme";
import { changeThemes, endTrial, loadStudio, newThemeId, startTrial } from "../themeStudio";
import { blockedFor, currentRegistry, revokedHash } from "./marketRegistry";
import { REVOKED_COPY } from "./marketText";
import { buildArchive, modSlug } from "./modFormat";
import type { VerifiedMod } from "./modFormat";

export const THEME_STYLE_PATH = "styles/theme.css";
export const REVOKED_TWIN = "Un mod révoqué par l'administration porte le même identifiant sur cet appareil : supprimez-le avant d'installer celui-ci.";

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
      sha256: mod.sha256,
    },
  };
}

export function themeModId(theme: UserTheme): string {
  if (theme.origin !== undefined) {
    return theme.origin.modId;
  }
  return `local.${modSlug(theme.name)}.${theme.id.slice(0, 8)}`.slice(0, 64).replace(/[.-]+$/, "");
}

export function themeArchive(theme: UserTheme, fallbackAuthor: string, version: string | null = null): Promise<Uint8Array> {
  return buildArchive(
    {
      id: themeModId(theme),
      name: theme.name,
      version: version ?? theme.origin?.version ?? "1.0.0",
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

function placedAt(list: UserTheme[], index: number): UserTheme[] {
  const next = [...list];
  const moved = next.pop();
  if (moved !== undefined) {
    next.splice(Math.max(0, index), 0, moved);
  }
  return next;
}

export async function installThemeMod(mod: VerifiedMod): Promise<{ ok: true; id: string } | { ok: false; error: string }> {
  if (revokedHash(mod.sha256)) {
    return { ok: false, error: REVOKED_COPY };
  }
  let id = newThemeId();
  const refusal = await changeThemes((themes) => {
    const previous = replacedTheme(themes, mod.manifest.id);
    if (previous === null) {
      return addTheme(themes, themeFromMod(mod, id, Date.now()));
    }
    if (blockedFor(currentRegistry(), "theme", previous.id) !== null) {
      return { ok: false, error: REVOKED_TWIN };
    }
    id = previous.id;
    const outcome = addTheme(removeTheme(themes, id), themeFromMod(mod, id, Date.now()));
    return outcome.ok ? placedAt(outcome.themes, themes.indexOf(previous)) : outcome;
  });
  if (refusal !== null) {
    return { ok: false, error: refusal };
  }
  return revokedHash(mod.sha256) ? { ok: false, error: REVOKED_COPY } : { ok: true, id };
}

export type TrialStart = ReturnType<typeof startTrial> | "left";

export function trialStand(): { begin: (fetch: () => Promise<VerifiedMod | null>) => Promise<TrialStart>; leave: () => void } {
  let open = true;
  return {
    begin: async (fetch) => {
      const mod = await fetch();
      if (open && mod !== null) {
        await loadStudio();
      }
      return open && mod !== null ? startTrial(mod) : "left";
    },
    leave: () => {
      open = false;
      endTrial();
    },
  };
}
