import { asked } from "./admission";
import type { Outcome } from "./admission";
import { AccountChanged, ApiError, idSegment, request, sameAccount } from "./api";
import type { InstallPreview, PersonalApplication } from "./appTypes";

export const USER_APPLICATIONS_UPDATE = "USER_APPLICATIONS_UPDATE";
export const PERSONAL_APPS_MAX = 50;
export const PERSONAL_BADGE = "App personnelle";

export const RECEIVED: readonly string[] = [
  "Votre identifiant, vos noms et votre avatar",
  "Les identifiants du salon ou de la conversation et du serveur, sans leur nom",
  "Ce que vous écrivez ou choisissez dans la commande, et votre langue",
  "Par un clic droit : le texte du message choisi et son auteur, ou la personne choisie",
];

export const NEVER_RECEIVED =
  "Elle ne reçoit ni les autres messages, ni les membres, ni les salons, et ne marche jamais dans une conversation secrète.";

const REASONS: Readonly<Record<string, string>> = {
  automod: "AutoMod a bloqué cette réponse.",
  permissions: "Vous n'avez pas ici les permissions qu'il faut pour publier cette réponse.",
  timed_out: "Vous êtes exclu temporairement de ce serveur.",
  slowmode: "Le mode lent de ce salon n'est pas écoulé.",
  participation: "Ce serveur vous demande d'abord une étape avant d'écrire, ou retient les messages pour le moment.",
  conversation: "Cette conversation n'accepte pas de message de votre part.",
  files: "Cette réponse contenait un fichier : une réponse visible par vous seul ne peut pas en porter.",
};

export type InstallRefusal = { kind: "changed" | "account" | "gone" | "other"; text: string };

export function refusedAnswer(payload: Record<string, unknown>): { interactionId: string; text: string } | null {
  if (typeof payload.interaction_id !== "string") {
    return null;
  }
  const known = typeof payload.reason === "string" ? REASONS[payload.reason] : undefined;
  const rule = typeof payload.detail === "string" ? /"([^"]+)"/.exec(payload.detail)?.[1] : undefined;
  return {
    interactionId: payload.interaction_id,
    text: `${known ?? "Le serveur n'a pas accepté cette réponse."}${rule === undefined ? "" : ` Règle : « ${rule} ».`}`,
  };
}

export function installRefusal(failure: unknown): InstallRefusal {
  if (failure instanceof AccountChanged) {
    return { kind: "account", text: "Le compte a changé : relisez avant de répondre." };
  }
  if (failure instanceof ApiError) {
    if (failure.code === 40194) {
      return { kind: "account", text: "Le compte a changé : relisez avant de répondre." };
    }
    if (failure.code === 40183) {
      return { kind: "changed", text: "Cette application vient de changer : relisez avant de répondre." };
    }
    if (failure.code === 40197) {
      return { kind: "gone", text: "Cette application ne s'installe pas pour vous en ce moment." };
    }
    if (failure.code === 40198) {
      return {
        kind: "other",
        text: `Vous avez déjà installé ${PERSONAL_APPS_MAX} applications : retirez-en une dans Paramètres, Connexions & Applications autorisées.`,
      };
    }
    if (failure.status === 404) {
      return { kind: "gone", text: "Cette application n'existe pas ou n'existe plus." };
    }
    if (failure.status === 429) {
      return { kind: "other", text: "Trop de demandes : patientez un instant, puis réessayez." };
    }
    return { kind: "other", text: "L'installation n'a pas abouti. Réessayez." };
  }
  return { kind: "other", text: "rcord ne répond pas : vérifiez votre connexion, puis réessayez." };
}

export async function installForMe(preview: InstallPreview): Promise<PersonalApplication[]> {
  const personal = preview.personal;
  if (personal === undefined) {
    throw new ApiError(403, 40197, "personal install refused");
  }
  const same = sameAccount();
  const listed = await request<PersonalApplication[]>("POST", "/users/@me/applications", {
    application_id: preview.id,
    account_id: personal.account_id,
    shown: { name: preview.name, icon_url: preview.icon_url ?? null, verified: personal.verified },
  });
  same();
  return listed;
}

export function personalApps(): Promise<Outcome<PersonalApplication[]>> {
  return asked(() => request<PersonalApplication[]>("GET", "/users/@me/applications"));
}

export function removeForMe(applicationId: string): Promise<Outcome<PersonalApplication[]>> {
  return asked(() => request<PersonalApplication[]>("DELETE", `/users/@me/applications/${idSegment(applicationId)}`));
}
