export const SCHEDULE_MIN_LEAD_SECS = 60;
export const SCHEDULE_MAX_LEAD_SECS = 30 * 86_400;

export type SchedulePresetKey = "hour" | "evening" | "morning" | "monday";

export type SchedulePreset = { key: SchedulePresetKey; label: string; at: number };

const EVENING_HOUR = 20;
const MORNING_HOUR = 9;
const MONDAY = 1;

function dayAt(nowMs: number, days: number, hour: number): number {
  const date = new Date(nowMs);
  date.setDate(date.getDate() + days);
  date.setHours(hour, 0, 0, 0);
  return Math.floor(date.getTime() / 1000);
}

export function schedulePresets(nowMs: number): SchedulePreset[] {
  const now = Math.floor(nowMs / 1000);
  const today = new Date(nowMs);
  const tonight = dayAt(nowMs, 0, EVENING_HOUR);
  const eveningSoon = tonight - now >= SCHEDULE_MIN_LEAD_SECS;
  const mondaySoon = dayAt(nowMs, 0, MORNING_HOUR) - now >= SCHEDULE_MIN_LEAD_SECS;
  const untilMonday = (MONDAY - today.getDay() + 7) % 7 || (mondaySoon ? 0 : 7);
  return [
    { key: "hour", label: "Dans 1 h", at: Math.ceil((now + 3_600) / 60) * 60 },
    {
      key: "evening",
      label: eveningSoon ? "Ce soir" : "Demain soir",
      at: eveningSoon ? tonight : dayAt(nowMs, 1, EVENING_HOUR),
    },
    { key: "morning", label: "Demain matin", at: dayAt(nowMs, 1, MORNING_HOUR) },
    { key: "monday", label: "Lundi matin", at: dayAt(nowMs, untilMonday, MORNING_HOUR) },
  ];
}

export type ScheduleDraftState = {
  ephemeral: boolean;
  command: boolean;
  uploading: boolean;
  overLimit: boolean;
  empty: boolean;
};

export function draftRefusal(draft: ScheduleDraftState): string | null {
  if (draft.ephemeral) {
    return "Un message éphémère ne peut pas être programmé : retirez la durée d'abord.";
  }
  if (draft.command) {
    return "Une commande ne peut pas être programmée.";
  }
  if (draft.uploading) {
    return "Attendez la fin de l'envoi des fichiers avant de programmer le message.";
  }
  if (draft.overLimit) {
    return "Le message dépasse la longueur maximale : raccourcissez-le avant de le programmer.";
  }
  if (draft.empty) {
    return "Écrivez un message ou joignez un fichier avant de programmer l'envoi.";
  }
  return null;
}

export function scheduleIssue(sendAt: number | null, nowSecs: number): string | null {
  if (sendAt === null || !Number.isFinite(sendAt)) {
    return "Indiquez une date et une heure valides.";
  }
  if (sendAt < nowSecs + SCHEDULE_MIN_LEAD_SECS) {
    return "Choisissez un moment au moins une minute dans le futur.";
  }
  if (sendAt > nowSecs + SCHEDULE_MAX_LEAD_SECS) {
    return "Un message se programme au plus 30 jours à l'avance.";
  }
  return null;
}

export function zoneLabel(nowMs: number, zone: string | undefined): string {
  const offset = -new Date(nowMs).getTimezoneOffset();
  const sign = offset < 0 ? "−" : "+";
  const hours = String(Math.floor(Math.abs(offset) / 60)).padStart(2, "0");
  const minutes = String(Math.abs(offset) % 60).padStart(2, "0");
  const utc = `UTC${sign}${hours}:${minutes}`;
  return zone === undefined || zone === "" ? utc : `${zone} (${utc})`;
}

export function localZone(): string | undefined {
  try {
    return Intl.DateTimeFormat().resolvedOptions().timeZone;
  } catch {
    return undefined;
  }
}

export function presetDetail(epochSecs: number): string {
  return new Date(epochSecs * 1000).toLocaleString("fr-FR", {
    weekday: "short",
    day: "numeric",
    month: "short",
    hour: "2-digit",
    minute: "2-digit",
  });
}

const FAILURES: Readonly<Record<string, string>> = {
  missed: "Échéance manquée : le serveur était arrêté à l'heure prévue.",
  interrupted: "Envoi interrompu par un redémarrage du serveur.",
  unavailable: "Le salon ou la conversation n'existe plus ou ne vous est plus accessible.",
  permission: "Vous n'aviez plus la permission d'écrire ou de joindre des fichiers ici.",
  timed_out: "Vous étiez exclu temporairement de ce serveur à l'heure prévue.",
  screening: "Le règlement du serveur devait être accepté avant d'écrire.",
  dm_refused: "Ce destinataire n'acceptait plus vos messages privés.",
  slowmode: "Le mode lent du salon a retardé l'envoi de plus de 15 minutes.",
  automod: "La modération automatique du serveur a bloqué le message.",
  secret: "La conversation est devenue chiffrée de bout en bout.",
  invalid: "Le message n'était plus valide : contenu, fichiers ou réponse.",
  internal: "Le serveur a rencontré une erreur au moment de l'envoi.",
  suspended: "Votre compte était suspendu par l'administration de l'instance à l'heure prévue.",
};

export function failureLabel(failure: string | undefined): string {
  return FAILURES[failure ?? ""] ?? FAILURES.internal;
}
