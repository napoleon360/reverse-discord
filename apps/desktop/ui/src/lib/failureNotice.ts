export type FailurePlace = "channel" | "dm" | "call";

export type FailureInput = {
  status: number;
  code: number | null;
  message: string;
  retryAfter: number | null;
  place: FailurePlace;
  blockedByMe: boolean;
  peerName: string | null;
  maxFileLabel: string | null;
  now: number;
  locale?: string;
};

export type FailureAction = "privacy" | "blocked";

export type FailureNotice = { title: string; body: string; action: FailureAction | null };

export const FAILURE_ACTION_LABELS: Readonly<Record<FailureAction, string>> = {
  privacy: "Ouvrir Confidentialité",
  blocked: "Voir les personnes bloquées",
};

function timeoutUntil(message: string): number | null {
  const matched = /until (\d{9,12})/.exec(message);
  return matched === null ? null : Number(matched[1]) * 1000;
}

function automodRule(message: string): string | null {
  return /"([^"]+)"/.exec(message)?.[1] ?? null;
}

function secondsLabel(seconds: number): string {
  const whole = Math.max(1, Math.ceil(seconds));
  return whole === 1 ? "1 seconde" : `${whole} secondes`;
}

export function failureNotice(failure: FailureInput): FailureNotice {
  const { status, code, message, retryAfter, place } = failure;
  if (code === 40055) {
    return {
      title: "Fil officiel en lecture seule",
      body: "Le compte officiel rcord n'accepte pas de réponse : ce fil ne sert qu'aux alertes et aux annonces de l'instance. Pour toute question, contactez un administrateur de l'instance.",
      action: null,
    };
  }
  if (code === 40054) {
    return { title: "Compte officiel protégé", body: "Le compte rcord ne peut être ni ajouté en ami, ni bloqué, ni invité, ni appelé.", action: null };
  }
  if (status === 429 && retryAfter !== null && (code === 40031 || code === null)) {
    return {
      title: "Mode lent actif",
      body: `Ce salon limite la cadence des messages. Vous pourrez écrire à nouveau dans ${secondsLabel(retryAfter)}.`,
      action: null,
    };
  }
  if (status === 429) {
    return {
      title: "Doucement !",
      body: retryAfter === null
        ? "Vous envoyez des messages trop vite. Patientez quelques secondes avant de réessayer."
        : `Vous envoyez des messages trop vite. Réessayez dans ${secondsLabel(retryAfter)}.`,
      action: null,
    };
  }
  if (code === 40034) {
    const rule = automodRule(message);
    return {
      title: "Message bloqué par AutoMod",
      body: `${rule === null ? "La modération automatique de ce serveur a refusé votre message." : `La règle « ${rule} » de la modération automatique a refusé votre message.`} Reformulez-le ou contactez un modérateur.`,
      action: null,
    };
  }
  if (code === 40035) {
    const until = timeoutUntil(message);
    return {
      title: "Exclusion temporaire active",
      body: `Un modérateur vous a exclu temporairement : vous ne pouvez ni écrire, ni réagir, ni rejoindre la voix.${until === null ? "" : ` Fin de l'exclusion : ${new Date(until).toLocaleString(failure.locale ?? "fr-FR")}.`}`,
      action: null,
    };
  }
  if (code === 40191) {
    return {
      title: "Message non publié",
      body: "Ce serveur fait lire les messages par une IA avant de les publier, et elle ne répond pas. Votre texte n'est pas perdu : réessayez dans un moment.",
      action: null,
    };
  }
  if (code === 40160) {
    return {
      title: "En attente d'une réponse",
      body: `${failure.peerName ?? "Cette personne"} a reçu vos trois premiers messages. Vous pourrez continuer dès que cette personne aura accepté la conversation ou répondu.`,
      action: null,
    };
  }
  if (code === 40161) {
    return {
      title: "Demande en attente",
      body: "Acceptez d'abord cette demande de message, ou répondez-y, pour appeler, réagir ou voter ici.",
      action: null,
    };
  }
  if (status === 413) {
    const limit = failure.maxFileLabel;
    return {
      title: "Pièce jointe trop lourde",
      body: `${limit === null ? "Ce fichier dépasse la taille autorisée par l'instance." : `Ce fichier dépasse la taille autorisée par l'instance (${limit} au plus).`} Compressez le fichier ou partagez un lien.`,
      action: null,
    };
  }
  if (status === 403 && (place === "call" || place === "dm")) {
    const peer = failure.peerName ?? "Cette personne";
    const verb = place === "call" ? "l'appeler" : "lui écrire";
    if (failure.blockedByMe) {
      return { title: "Vous avez bloqué cette personne", body: `Débloquez ${peer} pour ${verb} à nouveau.`, action: "blocked" };
    }
    return place === "call"
      ? {
          title: "Appel impossible",
          body: `${peer} n'accepte pas vos appels pour le moment : ses réglages de confidentialité ou un blocage l'empêchent.`,
          action: "privacy",
        }
      : {
          title: "Message privé impossible",
          body: `${peer} n'accepte pas vos messages privés pour le moment : ses réglages de confidentialité ou un blocage l'empêchent.`,
          action: "privacy",
        };
  }
  if (status === 403) {
    return {
      title: "Permission manquante",
      body: "Il vous manque une permission dans ce salon (écrire, joindre des fichiers ou réagir). Demandez à un administrateur du serveur de vérifier vos rôles.",
      action: null,
    };
  }
  if (status >= 500) {
    return { title: "Le serveur n'a pas pu traiter la demande", body: `Erreur ${status} : réessayez dans un instant.`, action: null };
  }
  if (status === 0) {
    return { title: "Serveur injoignable", body: "La demande n'a pas pu partir : vérifiez votre connexion puis réessayez.", action: null };
  }
  return { title: "Action refusée", body: `Le serveur a refusé cette action (erreur ${status}).`, action: null };
}
