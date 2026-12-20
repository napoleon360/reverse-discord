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
    detail: "Garde jusqu'à 64 Ko de réglages sur cet appareil, séparés des autres plugins et de rcord.",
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

export function acceptPending(state: GrantState): GrantState {
  return {
    ...state,
    granted: [...new Set([...state.granted, ...state.pending])].filter((permission) => state.permissions.includes(permission)),
    pending: [],
    status: state.status === "quarantined" ? "quarantined" : "active",
    reason: state.status === "quarantined" ? state.reason : null,
  };
}

const LOOKALIKES: ReadonlyMap<string, string> = new Map(Object.entries({
  "\u0430": "a", "\u0435": "e", "\u043e": "o", "\u0440": "p", "\u0441": "c", "\u0443": "y", "\u0445": "x", "\u0456": "i", "\u0458": "j",
  "\u0455": "s", "\u0501": "d", "\u04bb": "h", "\u04cf": "l", "\u051b": "q", "\u051d": "w", "\u04af": "y", "\u043a": "k", "\u0410": "A",
  "\u0412": "B", "\u0415": "E", "\u041a": "K", "\u041c": "M", "\u041d": "H", "\u041e": "O", "\u0420": "P", "\u0421": "C", "\u0422": "T",
  "\u0425": "X", "\u0423": "Y", "\u0406": "l", "\u0408": "J", "\u0405": "S", "\u04c0": "l", "\u0391": "A", "\u0392": "B", "\u0395": "E",
  "\u0396": "Z", "\u0397": "H", "\u0399": "l", "\u039a": "K", "\u039c": "M", "\u039d": "N", "\u039f": "O", "\u03a1": "P", "\u03a4": "T",
  "\u03a5": "Y", "\u03a7": "X", "\u03bf": "o", "\u03b1": "a", "\u03bd": "v", "\u03b9": "i", "\u03ba": "k", "\u03c1": "p", "\u03c5": "u",
  "\u03c7": "x", "\u03f2": "c", "\u03f3": "j", "\u0585": "o", "\u0578": "n", "\u057d": "u", "\u0570": "h", "\u0566": "q", "\u0581": "g",
  "\u0131": "i", "\u0269": "i", "\u0261": "g", "\u01c0": "l", "\u0251": "a", "I": "l", "|": "l", "1": "l", "0": "o"
}));

function skeleton(text: string): string {
  const latin = Array.from(text, (char) => LOOKALIKES.get(char) ?? char).join("");
  return latin.toLocaleLowerCase("fr").replace(/rn/g, "m").replace(/vv/g, "w").replace(/\s+/g, " ").trim();
}

function nameKeys(name: string): [string, string] {
  const bare = name.normalize("NFKD").replace(/[\p{M}\p{Cf}]/gu, "");
  return [skeleton(bare.toLocaleLowerCase("fr")), skeleton(bare)];
}

export function homonymOf(installed: readonly { id: string; name: string }[], id: string, name: string): string | null {
  const [folded, shaped] = nameKeys(name);
  const twin = installed.find((plugin) => {
    const [otherFolded, otherShaped] = nameKeys(plugin.name);
    return plugin.id !== id && (otherFolded === folded || otherShaped === shaped);
  });
  return twin?.id ?? null;
}
