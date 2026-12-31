export const STEADY_MS = 1_000;
export const STEADY_REASON = "Ce bouton s'active après une seconde d'affichage, pour éviter un clic par erreur.";

export function whenSteady(settle: (steady: boolean) => void): () => void {
  let timer: ReturnType<typeof setTimeout> | null = null;
  let steady = false;

  function wait(watched: boolean): void {
    if (timer !== null) {
      clearTimeout(timer);
      timer = null;
    }
    steady = false;
    settle(false);
    if (watched && document.visibilityState === "visible") {
      timer = setTimeout(() => {
        timer = null;
        steady = true;
        settle(true);
      }, STEADY_MS);
    }
  }

  const look = (): void => wait(document.hasFocus());
  const press = (): void => {
    if (!steady) {
      wait(true);
    }
  };

  window.addEventListener("focus", look);
  window.addEventListener("blur", look);
  window.addEventListener("pointerdown", press, true);
  document.addEventListener("visibilitychange", look);
  look();
  return () => {
    if (timer !== null) {
      clearTimeout(timer);
    }
    window.removeEventListener("focus", look);
    window.removeEventListener("blur", look);
    window.removeEventListener("pointerdown", press, true);
    document.removeEventListener("visibilitychange", look);
  };
}
