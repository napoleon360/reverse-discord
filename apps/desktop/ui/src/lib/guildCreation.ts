import type { GuildTemplate } from "./api";
import type { IconName } from "./icons";

export type CreationScreen = "start" | "create" | "join";

export type TemplateCard = {
  id: GuildTemplate;
  label: string;
  hint: string;
  icon: IconName;
  channels: readonly string[];
};

export const GUILD_NAME_MAX = 64;
export const ICON_MAX_BYTES = 8 * 1024 * 1024;
export const ICON_TYPES = "image/png,image/jpeg,image/gif,image/webp";

export const TEMPLATE_CARDS: readonly TemplateCard[] = [
  {
    id: "gaming",
    label: "Gaming",
    hint: "Clips, recherche de joueurs et salons vocaux de jeu",
    icon: "gamepad",
    channels: ["bienvenue", "annonces", "général", "clips-et-captures", "recherche-de-joueurs", "Salon de jeu", "Stream"],
  },
  {
    id: "friends",
    label: "Amis",
    hint: "Un coin tranquille pour discuter, partager des photos et jouer",
    icon: "users",
    channels: ["général", "memes", "photos", "Salon", "Soirée jeux"],
  },
  {
    id: "study_group",
    label: "Groupe d'étude",
    hint: "Devoirs, ressources et sessions de travail en vocal",
    icon: "notebook",
    channels: ["bienvenue-et-règles", "annonces", "devoirs", "ressources", "questions", "Salle d'étude", "Session concentrée"],
  },
  {
    id: "school_club",
    label: "Club scolaire",
    hint: "Annonces, événements, idées et réunions du club",
    icon: "megaphone",
    channels: ["bienvenue", "annonces", "événements", "général", "idées", "projets", "Réunion", "Détente"],
  },
];

export function templateCard(id: GuildTemplate | null): TemplateCard | null {
  return TEMPLATE_CARDS.find((card) => card.id === id) ?? null;
}

export function defaultGuildName(username: string, template: GuildTemplate | null): string {
  const card = templateCard(template);
  const base = card === null ? `Serveur de ${username}` : `${card.label} de ${username}`;
  return base.slice(0, GUILD_NAME_MAX);
}

export function guildNameIssue(raw: string): string | null {
  const name = raw.trim();
  if (name === "") {
    return "Donnez un nom à votre serveur";
  }
  if ([...name].length > GUILD_NAME_MAX) {
    return `${GUILD_NAME_MAX} caractères au maximum`;
  }
  return null;
}

export function iconIssue(file: { size: number; type: string }): string | null {
  if (!ICON_TYPES.split(",").includes(file.type)) {
    return "Choisissez une image PNG, JPEG, WebP ou GIF";
  }
  if (file.size > ICON_MAX_BYTES) {
    return "Image trop lourde (8 Mio au maximum)";
  }
  return null;
}
