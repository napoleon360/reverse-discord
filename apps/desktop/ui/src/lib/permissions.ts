export type PermissionFlag = {
  bit: number;
  key: string;
  label: string;
  hint: string;
};

export const VIEW_CHANNEL = 1 << 0;
export const SEND_MESSAGES = 1 << 1;
export const MANAGE_MESSAGES = 1 << 2;
export const CONNECT = 1 << 3;
export const SPEAK = 1 << 4;
export const MUTE_MEMBERS = 1 << 5;
export const MOVE_MEMBERS = 1 << 6;
export const MANAGE_CHANNELS = 1 << 7;
export const MANAGE_GUILD = 1 << 8;
export const KICK_MEMBERS = 1 << 9;
export const BAN_MEMBERS = 1 << 10;
export const ADMINISTRATOR = 1 << 11;
export const ATTACH_FILES = 1 << 12;
export const ADD_REACTIONS = 1 << 13;
export const STREAM = 1 << 14;
export const MENTION_EVERYONE = 1 << 15;
export const DEAFEN_MEMBERS = 1 << 16;
export const MODERATE_MEMBERS = 1 << 17;
export const VIEW_AUDIT_LOG = 1 << 18;
export const PRIORITY_SPEAKER = 1 << 19;
export const MANAGE_WEBHOOKS = 1 << 20;
export const MANAGE_NICKNAMES = 1 << 21;
export const MANAGE_ROLES = 1 << 22;

export const ALL_PERMISSIONS = (1 << 23) - 1;

export const MODERATION_PERMISSIONS =
  MANAGE_MESSAGES | KICK_MEMBERS | BAN_MEMBERS | MODERATE_MEMBERS | ADMINISTRATOR;

export const AUDITED_PERMISSIONS =
  MANAGE_GUILD |
  MANAGE_CHANNELS |
  MANAGE_MESSAGES |
  KICK_MEMBERS |
  BAN_MEMBERS |
  MODERATE_MEMBERS |
  MUTE_MEMBERS |
  DEAFEN_MEMBERS |
  MOVE_MEMBERS |
  MANAGE_NICKNAMES |
  MANAGE_ROLES |
  ADMINISTRATOR;

export const CHANNEL_PERMISSIONS =
  VIEW_CHANNEL |
  SEND_MESSAGES |
  MANAGE_MESSAGES |
  CONNECT |
  SPEAK |
  MUTE_MEMBERS |
  DEAFEN_MEMBERS |
  MOVE_MEMBERS |
  ATTACH_FILES |
  ADD_REACTIONS |
  STREAM |
  MENTION_EVERYONE |
  PRIORITY_SPEAKER |
  MANAGE_ROLES;

export type OverwriteChoice = "inherit" | "allow" | "deny";

export const PERMISSION_FLAGS: readonly PermissionFlag[] = [
  {
    bit: ADMINISTRATOR,
    key: "ADMINISTRATOR",
    label: "Administrateur",
    hint: "Accorde toutes les permissions et ignore les réglages par salon.",
  },
  {
    bit: MANAGE_GUILD,
    key: "MANAGE_GUILD",
    label: "Gérer le serveur",
    hint: "Renommer le serveur, changer son icône, révoquer les invitations, gérer les rôles situés sous le sien.",
  },
  {
    bit: MANAGE_CHANNELS,
    key: "MANAGE_CHANNELS",
    label: "Gérer les salons",
    hint: "Créer, renommer, déplacer et supprimer les salons, régler leurs permissions.",
  },
  {
    bit: MANAGE_MESSAGES,
    key: "MANAGE_MESSAGES",
    label: "Gérer les messages",
    hint: "Épingler et supprimer les messages des autres membres.",
  },
  {
    bit: KICK_MEMBERS,
    key: "KICK_MEMBERS",
    label: "Expulser des membres",
    hint: "Retirer un membre du serveur.",
  },
  {
    bit: BAN_MEMBERS,
    key: "BAN_MEMBERS",
    label: "Bannir des membres",
    hint: "Interdire définitivement l'accès au serveur.",
  },
  {
    bit: MODERATE_MEMBERS,
    key: "MODERATE_MEMBERS",
    label: "Exclure temporairement",
    hint: "Empêcher un membre d'écrire, de réagir et de rejoindre le vocal pendant une durée choisie.",
  },
  {
    bit: VIEW_AUDIT_LOG,
    key: "VIEW_AUDIT_LOG",
    label: "Voir le journal d'audit",
    hint: "Consulter l'historique des actions de gestion et de modération du serveur.",
  },
  {
    bit: VIEW_CHANNEL,
    key: "VIEW_CHANNEL",
    label: "Voir les salons",
    hint: "Lire les salons textuels et voir les salons vocaux.",
  },
  {
    bit: SEND_MESSAGES,
    key: "SEND_MESSAGES",
    label: "Envoyer des messages",
    hint: "Écrire dans les salons textuels.",
  },
  {
    bit: ATTACH_FILES,
    key: "ATTACH_FILES",
    label: "Joindre des fichiers",
    hint: "Envoyer des pièces jointes.",
  },
  {
    bit: ADD_REACTIONS,
    key: "ADD_REACTIONS",
    label: "Ajouter des réactions",
    hint: "Réagir aux messages avec un emoji.",
  },
  {
    bit: MENTION_EVERYONE,
    key: "MENTION_EVERYONE",
    label: "Mentionner @everyone et @here",
    hint: "Notifier tous les membres d'un salon, ou ceux qui sont connectés.",
  },
  {
    bit: CONNECT,
    key: "CONNECT",
    label: "Se connecter en vocal",
    hint: "Rejoindre les salons vocaux.",
  },
  {
    bit: SPEAK,
    key: "SPEAK",
    label: "Parler",
    hint: "Prendre la parole dans les salons vocaux.",
  },
  {
    bit: STREAM,
    key: "STREAM",
    label: "Partager son écran",
    hint: "Diffuser son écran dans un salon vocal.",
  },
  {
    bit: MUTE_MEMBERS,
    key: "MUTE_MEMBERS",
    label: "Rendre muet",
    hint: "Couper le micro d'autres membres.",
  },
  {
    bit: DEAFEN_MEMBERS,
    key: "DEAFEN_MEMBERS",
    label: "Mettre en sourdine",
    hint: "Couper le son que reçoivent d'autres membres dans un salon vocal.",
  },
  {
    bit: MOVE_MEMBERS,
    key: "MOVE_MEMBERS",
    label: "Déplacer des membres",
    hint: "Changer un membre de salon vocal ou le déconnecter.",
  },
  {
    bit: PRIORITY_SPEAKER,
    key: "PRIORITY_SPEAKER",
    label: "Voix prioritaire",
    hint: "Baisser le volume des autres participants pendant sa prise de parole.",
  },
  {
    bit: MANAGE_WEBHOOKS,
    key: "MANAGE_WEBHOOKS",
    label: "Gérer les webhooks",
    hint: "Créer et supprimer les webhooks entrants du serveur.",
  },
  {
    bit: MANAGE_NICKNAMES,
    key: "MANAGE_NICKNAMES",
    label: "Gérer les pseudos",
    hint: "Changer le pseudo de serveur des membres situés sous son rôle le plus haut.",
  },
  {
    bit: MANAGE_ROLES,
    key: "MANAGE_ROLES",
    label: "Gérer les permissions",
    hint: "Modifier les permissions propres aux salons. L'accorder dans un salon est réservé aux administrateurs.",
  },
];

export const CHANNEL_PERMISSION_FLAGS: readonly PermissionFlag[] = PERMISSION_FLAGS.filter(
  (flag) => (CHANNEL_PERMISSIONS & flag.bit) !== 0,
);

export function overwriteChoice(allow: number, deny: number, bit: number): OverwriteChoice {
  if ((allow & bit) !== 0) {
    return "allow";
  }
  return (deny & bit) !== 0 ? "deny" : "inherit";
}

export function withChoice(
  masks: { allow: number; deny: number },
  bit: number,
  choice: OverwriteChoice,
): { allow: number; deny: number } {
  return {
    allow: withFlag(masks.allow, bit, choice === "allow"),
    deny: withFlag(masks.deny, bit, choice === "deny"),
  };
}

export function grants(mask: number, required: number): boolean {
  return (mask & ADMINISTRATOR) !== 0 || (mask & required) === required;
}

export function grantsAny(mask: number, candidates: number): boolean {
  return (mask & ADMINISTRATOR) !== 0 || (mask & candidates) !== 0;
}

export function withFlag(mask: number, bit: number, enabled: boolean): number {
  return enabled ? mask | bit : mask & ~bit;
}

export function colorToHex(color: number): string {
  const bounded = Math.min(Math.max(Math.trunc(color), 0), 0xffffff);
  return `#${bounded.toString(16).padStart(6, "0")}`;
}

export function hexToColor(hex: string): number {
  const parsed = Number.parseInt(hex.replace(/^#/, ""), 16);
  return Number.isFinite(parsed) ? Math.min(Math.max(parsed, 0), 0xffffff) : 0;
}

export function roleColor(color: number): string | null {
  return color > 0 ? colorToHex(color) : null;
}

export const ROLE_COLOR_DEFAULT = "#99aab5";

export const ROLE_SWATCHES: readonly number[] = [
  0x1abc9c, 0x2ecc71, 0x3498db, 0x9b59b6, 0xe91e63, 0xf1c40f, 0xe67e22, 0xe74c3c, 0x95a5a6, 0x607d8b,
  0x11806a, 0x1f8b4c, 0x206694, 0x71368a, 0xad1457, 0xc27c0e, 0xa84300, 0x992d22, 0x979c9f, 0x546e7a,
];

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
