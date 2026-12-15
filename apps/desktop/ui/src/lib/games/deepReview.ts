import type { Progress, Report } from "./chessReviewView";

export const DEEP_REFUSALS: Readonly<Record<number, string>> = {
  40144: "Cette partie est trop longue ou ses coups n'ont pas été gardés : l'analyse approfondie est impossible.",
  40145: "File d'analyse pleine sur ce serveur : réessayez l'analyse approfondie dans quelques minutes.",
  40146: "Vous avez déjà 4 bilans en attente ou en cours : attendez qu'un de vos bilans se termine, puis relancez l'analyse approfondie.",
  40147: "Stockfish n'est pas installé sur ce serveur : l'analyse approfondie est indisponible.",
};

export const DEEP_OFFLINE = "Analyse approfondie indisponible hors ligne : reconnectez-vous puis réessayez.";
export const DEEP_BUSY = "Le serveur redémarre : relancez l'analyse approfondie dans un instant.";
export const DEEP_THROTTLED = "Trop de bilans demandés : attendez quelques minutes avant de relancer l'analyse approfondie.";
export const DEEP_JOINED = "Un bilan rapide de cette partie est déjà en cours : relancez l'analyse approfondie quand il sera prêt.";

export type DeepFailure = { code?: number; status?: number; offline?: boolean };

export function deepRefusal(failure: DeepFailure): string | null {
  if (failure.offline === true) {
    return DEEP_OFFLINE;
  }
  if (failure.code !== undefined && DEEP_REFUSALS[failure.code] !== undefined) {
    return DEEP_REFUSALS[failure.code] ?? null;
  }
  if (failure.status === 503) {
    return DEEP_BUSY;
  }
  if (failure.status === 429) {
    return DEEP_THROTTLED;
  }
  return null;
}

export function deepOffered(report: Report | null, progress: Progress | null): boolean {
  if (report === null || report.engine === null || report.analyzedPlies === 0) {
    return false;
  }
  if (progress !== null && progress.profile === "deep" && progress.status !== "failed") {
    return false;
  }
  return true;
}

export function deepRunning(progress: Progress | null): boolean {
  return progress !== null && progress.profile === "deep" && (progress.status === "queued" || progress.status === "running");
}

export function deepFailed(progress: Progress | null): boolean {
  return progress !== null && progress.profile === "deep" && progress.status === "failed";
}

export function cutNotice(report: Report): string | null {
  if (report.plies.length >= report.totalPlies) {
    return null;
  }
  return `Partie très longue : le bilan affiche les ${report.plies.length} premiers demi-coups sur ${report.totalPlies}, le reste n'a pas pu être gardé.`;
}
