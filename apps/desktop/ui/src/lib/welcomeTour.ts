export type TourAction = "open-official" | "voice" | "appearance" | "keybinds";

export type TourField = { label: string; value: string; command: boolean };

export type TourCard = {
  id: "rcord" | "official" | "natives" | "settings";
  title: string;
  body: string;
  fields: readonly TourField[];
  actions: readonly { kind: TourAction; label: string }[];
};

function field(label: string, value: string, command = false): TourField {
  return { label, value, command };
}

export const RCORD_CARD: TourCard = {
  id: "rcord",
  title: "Bienvenue sur rcord",
  body: "Votre messagerie hébergée par votre instance : serveurs et salons, messages privés, voix et vidéo, sans publicité ni pistage.",
  fields: [
    field("Serveurs", "Salons texte, vocaux, forums et fils"),
    field("Messages privés", "Amis, groupes et conversations secrètes chiffrées"),
    field("Voix et vidéo", "Appels, caméra et partage d'écran"),
  ],
  actions: [],
};

export const NATIVES_CARD: TourCard = {
  id: "natives",
  title: "Les commandes intégrées",
  body: "Tapez / dans le compositeur : ces commandes marchent partout, sans robot, et rien ne part sans votre accord.",
  fields: [
    field("/status", "Statut personnalisé ou présence", true),
    field("/note", "Une note dans Messages enregistrés", true),
    field("/password", "Mot de passe généré sur cet appareil", true),
    field("/diagnostics", "Fiche technique à copier", true),
  ],
  actions: [],
};

export const SETTINGS_CARD: TourCard = {
  id: "settings",
  title: "Réglez rcord à votre main",
  body: "Micro, thème et raccourcis se règlent dans Paramètres utilisateur, à tout moment.",
  fields: [
    field("Voix et vidéo", "Micro, casque et réduction du bruit"),
    field("Apparence", "Six thèmes et le Studio CSS"),
    field("Ctrl+K", "Aller vers un salon ou une personne"),
  ],
  actions: [
    { kind: "voice", label: "Voix et vidéo" },
    { kind: "appearance", label: "Apparence" },
    { kind: "keybinds", label: "Raccourcis" },
  ],
};

export function officialCard(name: string): TourCard {
  return {
    id: "official",
    title: `${name}, le bot officiel de l'instance`,
    body: `${name} répond dans les salons et dans sa conversation privée. Son badge OFFICIEL le distingue des robots ajoutés par les serveurs.`,
    fields: [
      field("/help", `Toutes les commandes de ${name}`, true),
      field("/config voir", `Régler ${name} sur un serveur que vous gérez`, true),
      field("/timer, /calc, /convert", "Minuteurs, calculs et conversions", true),
    ],
    actions: [{ kind: "open-official", label: `Écrire à ${name}` }],
  };
}

export function tourCards(officialName: string | null): readonly TourCard[] {
  return [RCORD_CARD, officialName === null ? NATIVES_CARD : officialCard(officialName), SETTINGS_CARD];
}

export function tourAfter(index: number, choice: "next" | "skip", length: number): number | null {
  if (choice === "skip") {
    return null;
  }
  const next = index + 1;
  return next < length ? next : null;
}
