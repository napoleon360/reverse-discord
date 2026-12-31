export type PermissionFlag = {
  bit: number;
  key: string;
  label: string;
  hint: string;
};

export const PERMISSION_FLAGS: readonly PermissionFlag[] = [
  {
    bit: 1 << 11,
    key: "ADMINISTRATOR",
    label: "Administrateur",
    hint: "Accorde toutes les permissions et ignore les réglages par salon.",
  },
  {
    bit: 1 << 8,
    key: "MANAGE_GUILD",
    label: "Gérer le serveur",
    hint: "Renommer le serveur, changer son icône, révoquer les invitations, gérer les rôles situés sous le sien.",
  },
  {
    bit: 1 << 7,
    key: "MANAGE_CHANNELS",
    label: "Gérer les salons",
    hint: "Créer, renommer, déplacer et supprimer les salons, régler leurs permissions.",
  },
  {
    bit: 1 << 2,
    key: "MANAGE_MESSAGES",
    label: "Gérer les messages",
    hint: "Épingler et supprimer les messages des autres membres.",
  },
  {
    bit: 1 << 9,
    key: "KICK_MEMBERS",
    label: "Expulser des membres",
    hint: "Retirer un membre du serveur.",
  },
  {
    bit: 1 << 10,
    key: "BAN_MEMBERS",
    label: "Bannir des membres",
    hint: "Interdire définitivement l'accès au serveur.",
  },
  {
    bit: 1 << 17,
    key: "MODERATE_MEMBERS",
    label: "Exclure temporairement",
    hint: "Empêcher un membre d'écrire, de réagir et de rejoindre le vocal pendant une durée choisie.",
  },
  {
    bit: 1 << 18,
    key: "VIEW_AUDIT_LOG",
    label: "Voir le journal d'audit",
    hint: "Consulter l'historique des actions de gestion et de modération du serveur.",
  },
  {
    bit: 1 << 0,
    key: "VIEW_CHANNEL",
    label: "Voir les salons",
    hint: "Lire les salons textuels et voir les salons vocaux.",
  },
  {
    bit: 1 << 1,
    key: "SEND_MESSAGES",
    label: "Envoyer des messages",
    hint: "Écrire dans les salons textuels.",
  },
  {
    bit: 1 << 12,
    key: "ATTACH_FILES",
    label: "Joindre des fichiers",
    hint: "Envoyer des pièces jointes.",
  },
  {
    bit: 1 << 13,
    key: "ADD_REACTIONS",
    label: "Ajouter des réactions",
    hint: "Réagir aux messages avec un emoji.",
  },
  {
    bit: 1 << 15,
    key: "MENTION_EVERYONE",
    label: "Mentionner @everyone et @here",
    hint: "Notifier tous les membres d'un salon, ou ceux qui sont connectés.",
  },
  {
    bit: 1 << 3,
    key: "CONNECT",
    label: "Se connecter en vocal",
    hint: "Rejoindre les salons vocaux.",
  },
  {
    bit: 1 << 4,
    key: "SPEAK",
    label: "Parler",
    hint: "Prendre la parole dans les salons vocaux.",
  },
  {
    bit: 1 << 14,
    key: "STREAM",
    label: "Partager son écran",
    hint: "Diffuser son écran dans un salon vocal.",
  },
  {
    bit: 1 << 23,
    key: "USE_SOUNDBOARD",
    label: "Utiliser le soundboard",
    hint: "Jouer les sons du soundboard et faire retentir son son d'entrée dans les salons vocaux.",
  },
  {
    bit: 1 << 24,
    key: "USE_EXTERNAL_APPS",
    label: "Utiliser des applications externes",
    hint: "Montrer à tous les réponses de ses applications personnelles. Sans cette permission, leurs réponses restent visibles par la personne seule.",
  },
  {
    bit: 1 << 5,
    key: "MUTE_MEMBERS",
    label: "Rendre muet",
    hint: "Couper le micro d'autres membres.",
  },
  {
    bit: 1 << 16,
    key: "DEAFEN_MEMBERS",
    label: "Mettre en sourdine",
    hint: "Couper le son que reçoivent d'autres membres dans un salon vocal.",
  },
  {
    bit: 1 << 6,
    key: "MOVE_MEMBERS",
    label: "Déplacer des membres",
    hint: "Changer un membre de salon vocal ou le déconnecter.",
  },
  {
    bit: 1 << 19,
    key: "PRIORITY_SPEAKER",
    label: "Voix prioritaire",
    hint: "Baisser le volume des autres participants pendant sa prise de parole.",
  },
  {
    bit: 1 << 20,
    key: "MANAGE_WEBHOOKS",
    label: "Gérer les webhooks",
    hint: "Créer et supprimer les webhooks entrants du serveur.",
  },
  {
    bit: 1 << 21,
    key: "MANAGE_NICKNAMES",
    label: "Gérer les pseudos",
    hint: "Changer le pseudo de serveur des membres situés sous son rôle le plus haut.",
  },
  {
    bit: 1 << 22,
    key: "MANAGE_ROLES",
    label: "Gérer les permissions",
    hint: "Modifier les permissions propres aux salons. L'accorder dans un salon est réservé aux administrateurs.",
  },
];

const CHANNEL_KEYS: ReadonlySet<string> = new Set([
  "VIEW_CHANNEL",
  "SEND_MESSAGES",
  "MANAGE_MESSAGES",
  "CONNECT",
  "SPEAK",
  "MUTE_MEMBERS",
  "DEAFEN_MEMBERS",
  "MOVE_MEMBERS",
  "ATTACH_FILES",
  "ADD_REACTIONS",
  "STREAM",
  "MENTION_EVERYONE",
  "PRIORITY_SPEAKER",
  "MANAGE_ROLES",
  "USE_SOUNDBOARD",
  "USE_EXTERNAL_APPS",
]);

export const CHANNEL_PERMISSION_FLAGS: readonly PermissionFlag[] = PERMISSION_FLAGS.filter((flag) => CHANNEL_KEYS.has(flag.key));
