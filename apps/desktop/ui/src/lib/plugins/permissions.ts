import { LOOKALIKES } from "./lookalikes";

export type PermissionLevel = "declarative" | "code";

export type PermissionInfo = { title: string; detail: string; level: PermissionLevel };

export const LEVEL_TEXT: Readonly<Record<PermissionLevel, string>> = {
  declarative: "Déclaratif, sûr",
  code: "Code JavaScript isolé",
};

export const PERMISSION_INFO: Readonly<Record<string, PermissionInfo>> = {
  "sounds:override": {
    title: "Remplacer des sons",
    detail: "Remplace des sons de rcord par les sons embarqués dans le plugin, jamais par un son téléchargé.",
    level: "declarative",
  },
  "theme:css": {
    title: "Ajouter du CSS",
    detail: "Ajoute une feuille de style filtrée comme un thème : aucune ressource externe, zones protégées inaccessibles, 256 Ko au total.",
    level: "declarative",
  },
  "ui:toolbar-button": {
    title: "Bouton dans la barre du salon",
    detail: "Affiche un bouton à son nom en haut des salons et des conversations privées.",
    level: "declarative",
  },
  "ui:sidebar-panel": {
    title: "Panneau dans la colonne des salons",
    detail: "Affiche un panneau à son nom sous la liste des salons, composé de textes, boutons et barres de progression.",
    level: "declarative",
  },
  "ui:status-badge": {
    title: "Pastille dans votre barre d'utilisateur",
    detail: "Affiche un court texte à son nom à côté de votre pseudo.",
    level: "declarative",
  },
  "commands:register": {
    title: "Commandes locales",
    detail: "Ajoute des commandes /mod-… ou /…-mod dont la réponse n'est visible que par vous et n'est jamais envoyée.",
    level: "code",
  },
  "events:voice": {
    title: "État de votre vocal",
    detail: "Sait si vous êtes en vocal, micro ou casque coupé. Jamais le son, ni le nom du salon ou des participants.",
    level: "code",
  },
  "events:presence": {
    title: "Votre présence",
    detail: "Sait si vous êtes en ligne, absent, en Ne pas déranger ou invisible. Jamais la présence des autres.",
    level: "code",
  },
  "events:activity": {
    title: "Votre activité",
    detail: "Connaît le nom du jeu ou de l'activité que vous affichez. Jamais celle des autres.",
    level: "code",
  },
  "events:ui": {
    title: "État de l'interface",
    detail: "Sait si la fenêtre est visible et si le thème est clair ou sombre. Jamais vos frappes ni le contenu affiché.",
    level: "code",
  },
  "storage:local": {
    title: "Mémoire locale",
    detail: "Garde jusqu'à 64 Ko de réglages sur cet appareil et pour ce compte, séparés des autres plugins et de rcord.",
    level: "code",
  },
  "notifications:toast": {
    title: "Notifications dans rcord",
    detail: "Affiche de courtes notifications en texte brut à son nom, trois au plus toutes les dix secondes.",
    level: "declarative",
  },
};

export function permissionInfo(permission: string): PermissionInfo {
  return PERMISSION_INFO[permission] ?? { title: permission, detail: "Permission inconnue de cette version de rcord.", level: "code" };
}

export function addedPermissions(previous: readonly string[], next: readonly string[]): string[] {
  return next.filter((permission) => !previous.includes(permission));
}

export function keptGrants(granted: readonly string[], declared: readonly string[]): string[] {
  return granted.filter((permission) => declared.includes(permission));
}

export type PluginStatus = "active" | "paused" | "quarantined";

export type GrantState = { permissions: string[]; granted: string[]; pending: string[]; status: PluginStatus; reason: string | null };

export const PAUSED_FOR_CONSENT = "Nouvelle permission à accepter.";

export function freshGrant(declared: readonly string[]): GrantState {
  return { permissions: [...declared], granted: [...declared], pending: [], status: "active", reason: null };
}

export function planUpdate(previous: GrantState, declared: readonly string[]): GrantState {
  const added = addedPermissions(previous.permissions, declared);
  const granted = keptGrants(previous.granted, declared);
  const pending = [...new Set([...keptGrants(previous.pending, declared), ...added])];
  if (pending.length > 0) {
    return { permissions: [...declared], granted, pending, status: previous.status === "quarantined" ? "quarantined" : "paused", reason: previous.status === "quarantined" ? previous.reason : PAUSED_FOR_CONSENT };
  }
  return { permissions: [...declared], granted, pending: [], status: previous.status, reason: previous.reason };
}

export function acceptPending(state: GrantState, shown: readonly string[]): GrantState {
  const granted = keptGrants([...new Set([...state.granted, ...keptGrants(state.pending, shown)])], state.permissions);
  const pending = addedPermissions(shown, state.pending);
  if (pending.length > 0 || state.status === "quarantined") {
    return { ...state, granted, pending };
  }
  return { ...state, granted, pending, status: "active", reason: null };
}

export function switchGrant(state: GrantState, permission: string, on: boolean): string[] {
  const others = state.granted.filter((entry) => entry !== permission);
  return on ? keptGrants([...others, permission], state.permissions) : others;
}

const BLANK = "\\p{C}\\p{Z}\\p{White_Space}\\p{Default_Ignorable_Code_Point}\\u2800";
const INKLESS = new RegExp(`[\\p{M}${BLANK}]`, "gu");
const WIDE_GAP = new RegExp(`(?:(?! )[${BLANK}] *){2,}`, "u");
const LEFTWARD = "\\u0590-\\u08ff\\ufb1d-\\ufdff\\ufe70-\\ufefc\\u{10800}-\\u{10fff}\\u{1e800}-\\u{1efff}";
const RUNS = new RegExp(`[${LEFTWARD}](?:[^${LEFTWARD}\\p{L}]*[${LEFTWARD}])*|[^${LEFTWARD}]+`, "gu");
const TURNED = new RegExp(`^[${LEFTWARD}]`, "u");

function glyphs(text: string): string {
  return Array.from(text, (char) => LOOKALIKES.get(char) ?? char).join("");
}

function bare(text: string): string {
  return text.normalize("NFKD").replace(INKLESS, "");
}

function skeleton(text: string): string {
  return glyphs(bare(glyphs(text))).toLocaleLowerCase("fr").replace(/i/g, "l").replace(/rn/g, "m").replace(/vv/g, "w");
}

function drawnOrders(name: string): string[] {
  const runs = (bare(name).match(RUNS) ?? []).map((run) => (TURNED.test(run) ? (run.match(/\p{N}+|./gsu) ?? []).reverse().join("") : run));
  return [runs.join(""), runs.reverse().join("")];
}

function nameKeys(name: string): string[] {
  const head = name.split(WIDE_GAP).find((part) => bare(part) !== "") ?? name;
  return [name, head, ...drawnOrders(name)].flatMap((shape) => [skeleton(shape.toLocaleLowerCase("fr")), skeleton(shape)]);
}

const USUAL = /^[ -~\u00a0\u00ab\u00bb\u00c0-\u00cf\u00d1-\u00d6\u00d9-\u00dc\u00df-\u00ef\u00f1-\u00f6\u00f9-\u00fc\u00ff\u0152\u0153\u0178\u2013\u2014\u2019\u2026\u{1f300}-\u{1faff}]*$/u;

export function unusualName(mod: { name: string }): boolean {
  return !USUAL.test(mod.name.normalize("NFC"));
}

export function homonymOf(installed: readonly { id: string; name: string }[], id: string, name: string): string | null {
  const keys = nameKeys(name);
  return installed.find((plugin) => plugin.id !== id && nameKeys(plugin.name).some((key) => keys.includes(key)))?.id ?? null;
}
