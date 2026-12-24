import type { GlobalAction, Keybinds, LocalAction } from "./keybinds";

export const LOCAL_LABELS: Readonly<Record<LocalAction, string>> = {
  palette: "Ouvrir la palette de navigation",
  inbox: "Ouvrir la boîte de réception",
  search: "Rechercher dans les messages",
  help: "Afficher l'aide des raccourcis",
  "toggle-mute": "Couper ou rétablir le micro",
  "toggle-deafen": "Activer ou couper la sourdine",
  "toggle-priority": "Activer ou couper la voix prioritaire",
  "save-replay": "Sauvegarder les 30 dernières secondes du Replay vocal",
  "save-clip": "Enregistrer un clip vidéo",
};

export const GLOBAL_LABELS: Readonly<Record<GlobalAction, string>> = {
  "toggle-mute": "Couper ou rétablir le micro (dans tout Windows)",
  "toggle-deafen": "Activer ou couper la sourdine (dans tout Windows)",
};

export function conflicts(binds: Keybinds): Array<[string, string]> {
  const seen = new Map<string, string>();
  const clashes: Array<[string, string]> = [];
  for (const scope of ["local", "global"] as const) {
    const entries = Object.entries(binds[scope]) as Array<[string, string | null]>;
    for (const [action, binding] of entries) {
      if (binding === null) {
        continue;
      }
      const id = `${scope}:${action}`;
      const key = `${scope}:${binding}`;
      const other = seen.get(key);
      if (other === undefined) {
        seen.set(key, id);
      } else {
        clashes.push([other, id]);
      }
    }
  }
  return clashes;
}

export function withBinding(
  binds: Keybinds,
  scope: "local" | "global",
  action: LocalAction | GlobalAction,
  binding: string | null,
): Keybinds {
  if (scope === "local") {
    return { ...binds, local: { ...binds.local, [action as LocalAction]: binding } };
  }
  return { ...binds, global: { ...binds.global, [action as GlobalAction]: binding } };
}
