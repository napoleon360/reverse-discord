import { writable } from "svelte/store";
import type { SealState } from "./mediaCipher";

export type SealPhase = "ready" | "suspect" | "switching" | "alone" | "pending" | "failed";

export type SealView = { phase: SealPhase; label: string; detail: string };

export const sealState = writable<SealState | null>(null);

export const verifyWanted = writable<"dock" | "stage" | null>(null);

export const SEAL_FAILURE =
  "La sécurisation de l'appel a échoué. Votre son et votre image ne sont pas envoyés. Nouvel essai en cours.";

export const SEAL_STUCK =
  "La sécurisation de l'appel a échoué. Votre son et votre image ne sont pas envoyés. Quittez l'appel, puis rejoignez-le.";

export const SEAL_RETURN = "L'appel est de nouveau sécurisé : votre son et votre image sont envoyés.";

export const SEAL_LIMITS =
  "Fonction expérimentale : l'identité des participants n'est pas vérifiée à votre place, et un serveur modifié pourrait encore ajouter quelqu'un à l'appel. Pendant l'appel, comparez le code, comptez les personnes qui détiennent les clés et comparez leurs empreintes.";

export const CLEAR_CALL = {
  label: "Appel non chiffré",
  detail:
    "Le son et l'image sont protégés jusqu'au serveur ou jusqu'à chaque participant, mais l'appel n'est pas chiffré de bout en bout.",
} as const;

const LABEL = "Chiffré (expérimental)";

export function sealView(seal: SealState | null): SealView {
  if (seal === null || (!seal.sending && !seal.failed && seal.reason !== "alone")) {
    return {
      phase: "pending",
      label: "Sécurisation de l'appel…",
      detail: "Votre son et votre image partiront dès que les appareils se seront mis d'accord sur une clé.",
    };
  }
  if (seal.failed) {
    return { phase: "failed", label: "Appel non sécurisé : rien n'est envoyé", detail: SEAL_FAILURE };
  }
  if (!seal.sending) {
    return { phase: "alone", label: LABEL, detail: `Personne d'autre n'est dans l'appel : rien n'est envoyé. ${SEAL_LIMITS}` };
  }
  if (seal.doubled.length > 0) {
    return {
      phase: "suspect",
      label: "Appel à vérifier : présence en double",
      detail:
        "Un compte détient deux fois les clés de l'appel, et rcord ne sait pas laquelle de ces présences est la bonne. Ne dites rien de confidentiel, quittez l'appel, puis rejoignez-le.",
    };
  }
  if (seal.proof === null) {
    return {
      phase: "switching",
      label: LABEL,
      detail: `Les appareils changent de clé : le son et l'image partent encore avec la clé précédente. ${SEAL_LIMITS}`,
    };
  }
  return {
    phase: "ready",
    label: LABEL,
    detail: `Le son et l'image sont chiffrés entre les participants, le serveur ne les lit pas. ${SEAL_LIMITS}`,
  };
}

export function listed(names: readonly string[]): string {
  return names.length < 2 ? (names[0] ?? "") : `${names.slice(0, -1).join(", ")} et ${names.at(-1) ?? ""}`;
}

export function outsideNote(names: readonly string[], removable: boolean): string | null {
  if (names.length === 0) {
    return null;
  }
  const many = names.length > 1;
  const who = listed(names);
  const remedy = removable
    ? `Si cela dure, déconnectez ${many ? "ces personnes" : "cette personne"} du vocal ou quittez l'appel.`
    : `Si cela dure, quittez l'appel ou demandez à un modérateur de déconnecter ${many ? "ces personnes" : "cette personne"}.`;
  const effect = many
    ? "Ces personnes n'entendent rien et ne sont pas entendues."
    : "Cette personne n'entend rien et n'est pas entendue.";
  return `Pas encore dans l'accord : ${who}. ${effect} ${remedy}`;
}

export function strangerNote(names: readonly string[]): string | null {
  if (names.length === 0) {
    return null;
  }
  const many = names.length > 1;
  return `${many ? "Ces comptes détiennent" : "Ce compte détient"} les clés de l'appel sans être dans le salon : ${listed(names)}. Votre son et votre image ne partent pas tant que cela dure. Quittez l'appel, puis rejoignez-le.`;
}

export function doubledNote(names: readonly string[]): string | null {
  return names.length === 0
    ? null
    : `Présence en double dans les clés de l'appel : ${listed(names)}. Ne dites rien de confidentiel, quittez l'appel, puis rejoignez-le.`;
}

export const SEAL_LEFT_OUT =
  "Cet appareil n'est pas encore dans l'accord. Si cela dure, quittez l'appel, puis rejoignez-le. Si rien ne change, un participant bloque peut-être l'accord : un modérateur peut déconnecter la dernière personne arrivée.";

export function robotNote(count: number): string | null {
  if (count === 0) {
    return null;
  }
  return count === 1
    ? "Un robot est dans le salon : il n'entend rien et ne peut pas être entendu, car l'appel est chiffré."
    : `${count} robots sont dans le salon : ils n'entendent rien et ne peuvent pas être entendus, car l'appel est chiffré.`;
}
