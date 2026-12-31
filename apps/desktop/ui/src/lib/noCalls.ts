import { DESKTOP } from "./platform";
import { pushToast } from "./toasts";

const NO_CALLS_TITLE = "Appel impossible ici";
const NO_CALLS_MS = 20_000;

export function noCallsText(desktop: boolean): string {
  return desktop
    ? "Le moteur web de cette application ne gère pas les appels. Ouvrez votre instance dans un navigateur pour rejoindre l'appel : le reste de rcord marche ici."
    : "Ce navigateur ne gère pas les appels. Ouvrez votre instance dans un navigateur récent pour rejoindre l'appel : le reste de rcord marche ici.";
}

export function tellNoCalls(server: string, desktop: boolean = DESKTOP): number {
  const open = (): void => {
    window.open(server, "_blank", "noopener,noreferrer");
  };
  return pushToast(
    {
      title: NO_CALLS_TITLE,
      body: noCallsText(desktop),
      tone: "warning",
      action: desktop && server !== "" ? { label: "Ouvrir dans un navigateur", testid: "no-calls-open", run: open } : null,
    },
    NO_CALLS_MS,
  );
}
