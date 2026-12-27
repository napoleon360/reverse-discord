import { ApiError, UPLOAD_ABORTED } from "./api";
import { formatBytes } from "./format";
import type { Transfer } from "./transfers";

export const LIMITS_CODE: Record<number, string> = {
  40148: "Vous avez déjà 10 envois en cours : terminez-en ou annulez-en un.",
  40149: "Un morceau du fichier a changé pendant l'envoi : recommencez l'envoi.",
  40150: "Le fichier reçu ne correspond pas à l'original : l'envoi a été abandonné.",
  40151: "Des morceaux du fichier manquent encore.",
  40063: "Espace de stockage insuffisant pour ce fichier.",
  40037: "Ce fichier ne peut pas être envoyé dans cette conversation.",
};

export function describeTransferFailure(failure: unknown): string {
  if (failure instanceof ApiError) {
    if (failure.code !== null && LIMITS_CODE[failure.code] !== undefined) {
      return LIMITS_CODE[failure.code];
    }
    if (failure.status === 413) {
      return "Fichier trop volumineux pour cette instance ou espace de stockage épuisé.";
    }
    if (failure.status === 404) {
      return "Cet envoi a expiré ou n'existe plus sur le serveur.";
    }
    if (failure.status === 403) {
      return "Vous n'avez pas la permission de joindre des fichiers ici.";
    }
    if (failure.status === 429) {
      return "Trop d'envois, réessayez dans un instant.";
    }
    if (failure.status === UPLOAD_ABORTED) {
      return "Envoi annulé";
    }
    if (failure.status === 0) {
      return "Serveur injoignable : vérifiez votre connexion.";
    }
    return "Envoi refusé par le serveur.";
  }
  if (failure instanceof TypeError) {
    return "Serveur injoignable : vérifiez votre connexion.";
  }
  if (failure instanceof Error && failure.message !== "") {
    return failure.message;
  }
  return "Envoi impossible";
}

export function remainingSeconds(entry: Transfer): number | null {
  if (entry.rate <= 0 || entry.state !== "sending") {
    return null;
  }
  return Math.max(0, Math.round((entry.size - entry.sent) / entry.rate));
}

export function spokenDuration(seconds: number): string {
  if (seconds < 60) {
    return `${Math.max(1, seconds)} s`;
  }
  const minutes = Math.round(seconds / 60);
  if (minutes < 60) {
    return `${minutes} min`;
  }
  const hours = Math.floor(minutes / 60);
  return minutes % 60 === 0 ? `${hours} h` : `${hours} h ${minutes % 60} min`;
}

export function percentOf(entry: Transfer): number {
  return entry.size <= 0 ? 0 : Math.min(100, Math.floor((entry.sent / entry.size) * 100));
}

export function transferStatus(entry: Transfer): string {
  const percent = `${percentOf(entry)} %`;
  switch (entry.state) {
    case "queued":
      return "En file d'attente";
    case "hashing":
      return `Préparation… ${Math.floor(entry.hashed * 100)} %`;
    case "sending": {
      const left = remainingSeconds(entry);
      const speed = entry.rate > 0 ? ` · ${formatBytes(entry.rate)}/s` : "";
      return `${percent}${speed}${left === null ? "" : ` · ${spokenDuration(left)} restantes`}`;
    }
    case "paused":
      return `En pause · ${percent}`;
    case "offline":
      return `Connexion perdue · reprise automatique à ${percent}`;
    case "completing":
      return "Vérification et finalisation…";
    case "interrupted":
      return entry.error ?? `Interrompu à ${percent} · choisissez le fichier`;
    case "failed":
      return entry.error ?? "Envoi impossible";
    case "done":
      return `${formatBytes(entry.size)} · prêt`;
  }
}

export function pausable(entry: Transfer): boolean {
  return entry.state === "queued" || entry.state === "sending" || entry.state === "offline";
}
