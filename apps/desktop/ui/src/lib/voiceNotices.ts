import { pushToast } from "./toasts";
import type { VoiceNotice } from "./voiceReturn";

export const VOICE_NOTICE_MS = 15_000;

const LOSSES: Record<string, string> = {
  speak: "Vous ne pouvez plus parler dans ce salon : votre micro est coupé pour les autres.",
  stream: "Vous ne pouvez plus partager votre écran ni votre caméra : votre diffusion est arrêtée.",
  priority: "Vous n'avez plus la voix prioritaire : elle est désactivée.",
  stage: "Vous n'êtes plus intervenant : vous écoutez la conférence depuis le public.",
};

export const UNGATED_TITLE = "Tout ce que capte votre micro ouvert est envoyé";
export const UNGATED_BODY =
  "Le filtre qui coupe les silences n'a pas pu se charger. Coupez votre micro quand vous ne parlez pas, ou réessayez.";

export function showUngated(): void {
  pushToast(
    {
      title: UNGATED_TITLE,
      body: UNGATED_BODY,
      tone: "warning",
      action: {
        label: "Réessayer",
        testid: "ungated-toast-retry",
        run: () => void import("./accountActions").then((actions) => actions.retryVoiceGate()).catch(() => undefined),
      },
    },
    VOICE_NOTICE_MS,
  );
}

export type VoiceNoticeText = { title: string; body: string };

export function voiceNoticeText(notice: VoiceNotice, lost: string[], detail: string): VoiceNoticeText {
  switch (notice) {
    case "back":
      return { title: "De retour dans le vocal", body: "Vos droits ont été vérifiés : le son est rétabli." };
    case "elsewhere":
      return { title: "Vocal repris ailleurs", body: "Votre compte est entré dans le vocal depuis un autre appareil." };
    case "tab":
      return {
        title: "Vocal repris dans un autre onglet",
        body: "Vous avez rejoint un vocal depuis un autre onglet de ce navigateur : le son continue là-bas, et cet onglet a quitté le sien.",
      };
    case "uncovered":
      return {
        title: "Ce salon n'est pas chiffré",
        body: "Vous avez été déplacé depuis un appel chiffré. Votre micro, votre partage et votre caméra sont coupés : réactivez-les si vous le voulez.",
      };
    case "refused":
      return { title: "Vous n'êtes plus dans le vocal", body: detail };
    case "reduced":
      return {
        title: "Vos droits dans le vocal ont changé",
        body: lost.flatMap((right) => LOSSES[right] ?? []).join(" "),
      };
    case "ended":
      return {
        title: "Vous n'êtes plus dans le vocal",
        body: lost.includes("connect")
          ? "Vous n'avez plus le droit d'être dans ce vocal. Votre micro, votre partage et votre caméra sont arrêtés."
          : "Votre place dans ce vocal est terminée : vous pouvez rejoindre le vocal de nouveau si vous y avez droit.",
      };
  }
}

export function showVoiceNotice(notice: VoiceNotice, lost: string[], detail: string): void {
  const { title, body } = voiceNoticeText(notice, lost, detail);
  if (notice === "reduced" && body === "") {
    return;
  }
  const tone = notice === "back" ? "info" : "warning";
  pushToast({ title, body, tone, action: null }, VOICE_NOTICE_MS);
}
