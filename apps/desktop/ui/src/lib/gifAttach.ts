export type GifChoice = "send" | "attach" | "unsupported" | "full";

export type TileKey = { key: string; shift: boolean };

export const GIF_REFUSALS: Readonly<Record<"unsupported" | "full", string>> = {
  unsupported: "Ce GIF ne peut pas être ajouté à un message ici : cliquez pour l'envoyer.",
  full: "Ce message porte déjà le nombre maximal de pièces jointes.",
};

export function gifChoice(attach: boolean, canAttachHere: boolean, canQueue: boolean): GifChoice {
  if (!attach) {
    return "send";
  }
  if (!canAttachHere) {
    return "unsupported";
  }
  return canQueue ? "attach" : "full";
}

export function tileKeyAction(press: TileKey): "attach" | "menu" | null {
  if (press.key === "Enter" && press.shift) {
    return "attach";
  }
  if (press.key === "ContextMenu" || (press.key === "F10" && press.shift)) {
    return "menu";
  }
  return null;
}

export function gifTileTitle(title: string, canAttachHere: boolean, touch: boolean): string {
  if (!canAttachHere) {
    return title;
  }
  return touch
    ? `${title} — toucher pour envoyer, appui long pour l'ajouter au message`
    : `${title} — clic pour envoyer, Maj+clic pour l'ajouter au message`;
}
