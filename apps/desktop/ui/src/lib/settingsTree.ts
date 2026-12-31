import type { IconName } from "./icons";

export type SettingsLocale = "fr" | "en";

export type UserSection =
  | "account"
  | "profiles"
  | "privacy"
  | "family"
  | "devices"
  | "encryption"
  | "connections"
  | "data"
  | "appearance"
  | "custom-css"
  | "accessibility"
  | "voice"
  | "chat"
  | "notifications"
  | "keybinds"
  | "language"
  | "streamer"
  | "desktop"
  | "server"
  | "advanced"
  | "activity-privacy"
  | "games"
  | "game-overlay"
  | "clips"
  | "developer";

export type GroupId = "user" | "app" | "activity" | "developers";

export type TreeOption = { label: string; anchor?: string };

export type TreeEntry = {
  id: UserSection;
  group: GroupId;
  icon: IconName;
  label: Readonly<Record<SettingsLocale, string>>;
  options: readonly TreeOption[];
  requires?: "desktop" | "custom-server";
};

export type TreeContext = { desktop: boolean; customServer: boolean };

export const GROUP_TITLES: Readonly<Record<GroupId, Readonly<Record<SettingsLocale, string>>>> = {
  user: { fr: "Paramètres utilisateur", en: "User settings" },
  app: { fr: "Paramètres de l'application", en: "App settings" },
  activity: { fr: "Jeux & Applications", en: "Activity settings" },
  developers: { fr: "Développeurs", en: "Developers" },
};

export const SHELL_LABELS: Readonly<Record<SettingsLocale, Record<string, string>>> = {
  fr: {
    search: "Rechercher",
    searchLabel: "Rechercher dans les paramètres",
    empty: "Aucun paramètre ne correspond.",
    admin: "Administration",
    openAdmin: "Administration de l'instance",
    logout: "Déconnexion",
    editProfile: "Modifier les profils",
    title: "Paramètres utilisateur",
    loading: "Chargement…",
    failed: "Cette section n'a pas pu être chargée.",
  },
  en: {
    search: "Search",
    searchLabel: "Search settings",
    empty: "No setting matches.",
    admin: "Administration",
    openAdmin: "Instance administration",
    logout: "Log out",
    editProfile: "Edit profiles",
    title: "User settings",
    loading: "Loading…",
    failed: "This section could not be loaded.",
  },
};

export const SETTINGS_TREE: readonly TreeEntry[] = [
  {
    id: "account",
    group: "user",
    icon: "user",
    label: { fr: "Mon compte", en: "My account" },
    options: [
      { label: "Nom d'utilisateur", anchor: "username" },
      { label: "Adresse e-mail", anchor: "email" },
      { label: "Passkeys", anchor: "passkeys" },
      { label: "Mot de passe", anchor: "password" },
      { label: "Double authentification (TOTP)", anchor: "totp" },
      { label: "Codes de secours", anchor: "totp" },
      { label: "Stockage et taille des fichiers", anchor: "storage" },
      { label: "Supprimer le compte", anchor: "delete" },
    ],
  },
  {
    id: "profiles",
    group: "user",
    icon: "pencil",
    label: { fr: "Profils", en: "Profiles" },
    options: [
      { label: "Nom d'affichage", anchor: "profile-global" },
      { label: "Biographie et statut personnalisé", anchor: "profile-global" },
      { label: "Avatar", anchor: "avatar" },
      { label: "Bannière", anchor: "banner" },
      { label: "Pronoms et profil complet", anchor: "profile-details" },
      { label: "Thème de profil bicolore", anchor: "profile-details" },
      { label: "Décoration de l'avatar", anchor: "profile-details" },
      { label: "Jeux préférés", anchor: "profile-details" },
      { label: "Cadre de profil, style du pseudo et plaque", anchor: "profile-details" },
      { label: "Tag de serveur affiché", anchor: "profile-details" },
      { label: "Badges", anchor: "badges" },
      { label: "Ordre et visibilité des badges", anchor: "badges" },
      { label: "Masquer les badges d'activité", anchor: "badges" },
      { label: "Son d'entrée vocal", anchor: "entrance" },
      { label: "Animation des avatars et bannières", anchor: "avatar-motion" },
      { label: "Profil par serveur", anchor: "profile-guild" },
    ],
  },
  {
    id: "privacy",
    group: "user",
    icon: "lock",
    label: { fr: "Confidentialité & Messagerie", en: "Privacy & messaging" },
    options: [
      { label: "Qui peut m'envoyer un message privé" },
      { label: "Qui peut m'envoyer une demande d'ami" },
      { label: "Médias sensibles", anchor: "sensitive-media" },
      { label: "Compte protégé", anchor: "protected-account" },
      { label: "Salons 18+ et confirmation d'âge", anchor: "age" },
    ],
  },
  {
    id: "family",
    group: "user",
    icon: "users",
    label: { fr: "Espace Famille", en: "Family space" },
    options: [
      { label: "Lier un parent et un adolescent" },
      { label: "Résumé d'activité partagé" },
      { label: "Verrouiller la protection du compte" },
      { label: "Rompre un lien famille" },
    ],
  },
  {
    id: "devices",
    group: "user",
    icon: "screen",
    label: { fr: "Appareils", en: "Devices" },
    options: [
      { label: "Connecter un appareil par QR Code", anchor: "qr-login" },
      { label: "Sessions actives" },
      { label: "Déconnecter un appareil à distance" },
    ],
  },
  {
    id: "encryption",
    group: "user",
    icon: "key",
    label: { fr: "Chiffrement de bout en bout", en: "End-to-end encryption" },
    options: [
      { label: "Sauvegarder mes clés de chiffrement" },
      { label: "Restaurer mes clés sur un nouvel appareil" },
      { label: "Codes de sécurité vérifiés" },
    ],
  },
  {
    id: "connections",
    group: "user",
    icon: "link",
    label: { fr: "Connexions & Applications autorisées", en: "Connections & authorised apps" },
    options: [
      { label: "Serveur rcord connecté" },
      { label: "Connexions vérifiées (GitHub, Spotify, Twitch, Steam, Riot Games)", anchor: "linked-accounts" },
      { label: "Vérifier un domaine", anchor: "linked-accounts" },
      { label: "Appareils mémorisés" },
      { label: "Autorisations du navigateur" },
      { label: "Applications autorisées", anchor: "authorized-apps" },
      { label: "Révoquer l'accès d'un site", anchor: "authorized-apps" },
      { label: "Applications personnelles", anchor: "personal-apps" },
      { label: "Désinstaller une application personnelle", anchor: "personal-apps" },
    ],
  },
  {
    id: "data",
    group: "user",
    icon: "shield-check",
    label: { fr: "Données & Confidentialité", en: "Data & privacy" },
    options: [
      { label: "Export de mes données" },
      { label: "Politique de confidentialité" },
      { label: "Données gardées sur cet appareil" },
    ],
  },
  {
    id: "appearance",
    group: "app",
    icon: "sparkle",
    label: { fr: "Apparence & Thèmes", en: "Appearance & themes" },
    options: [
      { label: "Thème", anchor: "theme" },
      { label: "Couleur d'accentuation", anchor: "accent" },
      { label: "Icône de l'application", anchor: "app-icon" },
      { label: "Indicateur de saisie", anchor: "typing" },
      { label: "Effacer ma personnalisation de cet appareil", anchor: "look-erase" },
    ],
  },
  {
    id: "custom-css",
    group: "app",
    icon: "layout",
    label: { fr: "Personnalisation CSS & Modding local", en: "Custom CSS & local modding" },
    options: [
      { label: "Couleurs de fond", anchor: "guided" },
      { label: "Police locale", anchor: "guided" },
      { label: "Rayon des coins", anchor: "guided" },
      { label: "Densité de l'interface", anchor: "guided" },
      { label: "Opacité et flou des cartes", anchor: "guided" },
      { label: "Image de fond", anchor: "wallpaper" },
      { label: "Importer un thème CSS", anchor: "themes" },
      { label: "Éditeur CSS", anchor: "themes" },
      { label: "Importer ou exporter un thème .rcordmod", anchor: "themes" },
      { label: "Packs de sons", anchor: "sound-packs" },
      { label: "Importer un pack de sons .rcordmod", anchor: "sound-packs" },
      { label: "Ordre des packs de sons", anchor: "sound-packs" },
      { label: "Créer un pack de sons", anchor: "pack-creator" },
      { label: "Plugins JavaScript (isolés)", anchor: "plugins" },
      { label: "Importer un plugin .rcordmod ou .js", anchor: "plugins" },
      { label: "Permissions et quarantaine des plugins", anchor: "plugins" },
      { label: "Marketplace des mods", anchor: "marketplace" },
      { label: "Installer un thème, un pack ou un plugin du Marketplace", anchor: "marketplace" },
      { label: "Noter ou signaler un mod", anchor: "marketplace" },
      { label: "Mes créations", anchor: "my-creations" },
      { label: "Publier sur le Marketplace", anchor: "my-creations" },
      { label: "Mode sans échec", anchor: "safe-mode" },
      { label: "Redémarrer en mode sans échec", anchor: "safe-mode" },
    ],
  },
  {
    id: "accessibility",
    group: "app",
    icon: "eye",
    label: { fr: "Accessibilité", en: "Accessibility" },
    options: [
      { label: "Contraste élevé" },
      { label: "Réduire les animations" },
      { label: "Taille de police" },
      { label: "Saturation des couleurs" },
      { label: "Lecture vocale des messages" },
    ],
  },
  {
    id: "voice",
    group: "app",
    icon: "mic",
    label: { fr: "Voix & Vidéo", en: "Voice & video" },
    options: [
      { label: "Micro", anchor: "voice" },
      { label: "Haut-parleur", anchor: "voice" },
      { label: "Volume du micro", anchor: "voice" },
      { label: "Test du micro", anchor: "voice" },
      { label: "Profil d'entrée audio", anchor: "voice" },
      { label: "Appuyer-pour-parler", anchor: "voice" },
      { label: "Suppression de bruit", anchor: "voice" },
      { label: "Annulation d'écho", anchor: "voice" },
      { label: "Caméra et aperçu vidéo", anchor: "camera" },
      { label: "Qualité de partage d'écran", anchor: "streaming" },
      { label: "Volume des sons", anchor: "sounds" },
      { label: "Sons d'appel et de chat", anchor: "sounds" },
      { label: "Sons des mini-jeux", anchor: "sounds" },
    ],
  },
  {
    id: "chat",
    group: "app",
    icon: "message",
    label: { fr: "Chat", en: "Chat" },
    options: [
      { label: "Mode d'affichage Confort ou Compact" },
      { label: "Horodatage" },
      { label: "Spoilers" },
      { label: "Aperçus de liens et lecteurs intégrés" },
      { label: "Emojis et réactions" },
      { label: "Blocs de code" },
    ],
  },
  {
    id: "notifications",
    group: "app",
    icon: "bell",
    label: { fr: "Notifications", en: "Notifications" },
    options: [
      { label: "Niveau de notification" },
      { label: "Mettre en sourdine" },
      { label: "Mentions de tout le monde" },
      { label: "Amis proches (Ne pas déranger)" },
      { label: "Alertes de connexion des amis" },
      { label: "Ce que vous avez manqué" },
    ],
  },
  {
    id: "keybinds",
    group: "app",
    icon: "keyboard",
    label: { fr: "Raccourcis clavier", en: "Keybinds" },
    options: [
      { label: "Raccourcis locaux" },
      { label: "Raccourcis globaux" },
      { label: "Mode sans échec Ctrl+Maj+F12" },
    ],
  },
  {
    id: "language",
    group: "app",
    icon: "message",
    label: { fr: "Langue", en: "Language" },
    options: [{ label: "Français" }, { label: "English" }],
  },
  {
    id: "streamer",
    group: "app",
    icon: "radio",
    label: { fr: "Mode Streamer", en: "Streamer mode" },
    options: [
      { label: "Activer le mode streamer" },
      { label: "Détection d'OBS et du partage d'écran" },
      { label: "Masquer les invitations" },
      { label: "Masquer les informations personnelles" },
      { label: "Couper notifications et sons" },
    ],
  },
  {
    id: "desktop",
    group: "app",
    icon: "server",
    requires: "desktop",
    label: { fr: "Bureau", en: "Desktop" },
    options: [
      { label: "Démarrage avec Windows" },
      { label: "Sessions et coffre de Windows" },
      { label: "Zone de notification" },
      { label: "Raccourcis globaux" },
      { label: "Mini-overlay vocal" },
    ],
  },
  {
    id: "server",
    group: "app",
    icon: "server",
    requires: "custom-server",
    label: { fr: "Serveur", en: "Server" },
    options: [{ label: "Adresse du serveur" }, { label: "Changer de serveur" }],
  },
  {
    id: "advanced",
    group: "app",
    icon: "settings",
    label: { fr: "Avancé", en: "Advanced" },
    options: [
      { label: "Mode développeur" },
      { label: "Copier l'identifiant" },
      { label: "Diagnostic du client" },
      { label: "Réinitialiser le cache local" },
      { label: "Redémarrer en mode sans échec", anchor: "safe-restart" },
    ],
  },
  {
    id: "activity-privacy",
    group: "activity",
    icon: "activity",
    label: { fr: "Confidentialité de l'activité", en: "Activity privacy" },
    options: [
      { label: "Partager mon activité" },
      { label: "Activité sur les serveurs" },
      { label: "Détecter les jeux" },
      { label: "Musique et Spotify" },
    ],
  },
  {
    id: "games",
    group: "activity",
    icon: "gamepad",
    label: { fr: "Jeux enregistrés", en: "Registered games" },
    options: [
      { label: "Ajouter un jeu" },
      { label: "Jeux courants" },
      { label: "Applications en cours" },
      { label: "Session de jeu" },
    ],
  },
  {
    id: "game-overlay",
    group: "activity",
    icon: "screen",
    label: { fr: "Overlay en jeu", en: "In-game overlay" },
    options: [
      { label: "Mini-overlay vocal" },
      { label: "Position et verrouillage" },
      { label: "Raccourci de verrouillage" },
      { label: "Zones cliquables" },
      { label: "Widgets de l'overlay" },
      { label: "Widget vocal" },
      { label: "Notifications de l'overlay" },
    ],
  },
  {
    id: "clips",
    group: "activity",
    icon: "waveform",
    label: { fr: "Clips & Replay vocal", en: "Clips & voice replay" },
    options: [
      { label: "Durée des clips" },
      { label: "Qualité" },
      { label: "Autoriser les clips de mon partage" },
      { label: "Auto-Clips" },
      { label: "Clips récents" },
      { label: "Replay vocal" },
    ],
  },
  {
    id: "developer",
    group: "developers",
    icon: "external",
    label: { fr: "Portail Développeur", en: "Developer portal" },
    options: [
      { label: "Points d'accès de l'API" },
      { label: "Documentation du protocole" },
      { label: "Applications et robots" },
      { label: "Jeton du robot" },
      { label: "Intents" },
      { label: "Lien d'installation" },
    ],
  },
];

export const GROUP_ORDER: readonly GroupId[] = ["user", "app", "activity", "developers"];

export function visibleEntries(context: TreeContext): TreeEntry[] {
  return SETTINGS_TREE.filter(
    (entry) =>
      entry.requires === undefined ||
      (entry.requires === "desktop" && context.desktop) ||
      (entry.requires === "custom-server" && context.customServer),
  );
}

export function groupedEntries(context: TreeContext): Array<{ id: GroupId; entries: TreeEntry[] }> {
  const visible = visibleEntries(context);
  return GROUP_ORDER.map((id) => ({ id, entries: visible.filter((entry) => entry.group === id) })).filter(
    (group) => group.entries.length > 0,
  );
}

export function entryOf(id: string): TreeEntry | undefined {
  return SETTINGS_TREE.find((entry) => entry.id === id);
}

export const LEGACY_SECTIONS: Readonly<Record<string, UserSection>> = {
  security: "account",
  shortcuts: "keybinds",
};

export function sectionFor(value: string, context: TreeContext): UserSection {
  const mapped = LEGACY_SECTIONS[value] ?? value;
  const visible = visibleEntries(context);
  return visible.some((entry) => entry.id === mapped) ? (mapped as UserSection) : "account";
}

export type GuildSection =
  | "overview"
  | "roles"
  | "emojis"
  | "stickers"
  | "soundboard"
  | "identity"
  | "safety"
  | "audit"
  | "bans"
  | "reports"
  | "members"
  | "invites"
  | "rules"
  | "onboarding"
  | "access"
  | "applications"
  | "guide"
  | "boosts"
  | "public-web"
  | "insights"
  | "integrations"
  | "automations"
  | "activities"
  | "export"
  | "profile"
  | "delete";

export type GuildGrants = {
  manage: boolean;
  ban: boolean;
  kick?: boolean;
  audit: boolean;
  moderate: boolean;
  webhooks: boolean;
  follows: boolean;
};

export type GuildNavEntry = { id: GuildSection; label: string; icon: IconName };

export type GuildNavGroup = { title: string; entries: GuildNavEntry[] };

export function guildGroups(guildName: string, grants: GuildGrants): GuildNavGroup[] {
  const moderation: GuildNavEntry[] = [];
  if (grants.manage || grants.moderate) {
    moderation.push({ id: "safety", label: "Sécurité & AutoMod", icon: "shield-check" });
  }
  if (grants.audit) {
    moderation.push({ id: "audit", label: "Journal d'audit", icon: "clock" });
  }
  if (grants.ban) {
    moderation.push({ id: "bans", label: "Bannissements", icon: "ban" });
  }
  if (grants.moderate) {
    moderation.push({ id: "reports", label: "Signalements", icon: "flag" });
  }
  const server: GuildNavEntry[] = [{ id: "overview", label: "Vue d'ensemble", icon: "settings" }];
  if (grants.manage) {
    server.push(
      { id: "roles", label: "Rôles", icon: "shield" },
      { id: "emojis", label: "Emojis", icon: "smile" },
      { id: "stickers", label: "Autocollants", icon: "sparkle" },
      { id: "soundboard", label: "Soundboard", icon: "music" },
      { id: "identity", label: "Identité / Tag", icon: "tag" },
    );
  }
  server.push({ id: "boosts", label: "Soutiens", icon: "rocket" });
  if (grants.manage || grants.audit) {
    server.push({ id: "insights", label: "Statistiques", icon: "chart" });
  }
  const groups: GuildNavGroup[] = [{ title: guildName === "" ? "Serveur" : guildName, entries: server }];
  if (moderation.length > 0) {
    groups.push({ title: "Modération", entries: moderation });
  }
  const integrations: GuildNavEntry[] = [];
  if (grants.manage || grants.webhooks) {
    integrations.push({ id: "integrations", label: "Webhooks & Bots", icon: "link" });
  }
  if (grants.manage) {
    integrations.push(
      { id: "automations", label: "Automatisations", icon: "refresh" },
      { id: "activities", label: "Activités", icon: "gamepad" },
    );
  }
  const access: GuildNavEntry[] = [
    { id: "members", label: "Membres", icon: "users" },
    { id: "invites", label: "Invitations", icon: "user-plus" },
  ];
  if (grants.manage) {
    access.push({ id: "access", label: "Accès", icon: "lock" });
  }
  if (grants.manage || grants.kick === true) {
    access.push({ id: "applications", label: "Candidatures", icon: "notebook" });
  }
  if (grants.manage) {
    access.push(
      { id: "rules", label: "Règlement", icon: "shield-check" },
      { id: "onboarding", label: "Accueil", icon: "sparkle" },
      { id: "guide", label: "Guide du serveur", icon: "graduation" },
      { id: "public-web", label: "Pages publiques", icon: "globe" },
    );
  }
  groups.push({ title: "Membres & Accès", entries: access });
  if (integrations.length > 0) {
    groups.push({ title: "Intégrations", entries: integrations });
  }
  groups.push(
    { title: "Outils", entries: [{ id: "export", label: "Export d'archives", icon: "download" }] },
    { title: "Vous", entries: [{ id: "profile", label: "Mon profil de serveur", icon: "user" }] },
  );
  return groups;
}
