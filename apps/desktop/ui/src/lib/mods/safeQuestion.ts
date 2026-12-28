import { enterSafeMode } from "../safeMode";
import { BOTTOM_CARD_CSS, cardPart, cardShadow, pinAtBottom } from "./pinnedCard";

export const QUESTION_TAG = "rcord-safe-question";

export function askSafeMode(resume: () => void, entered: () => void): void {
  const host = document.createElement(QUESTION_TAG);
  host.setAttribute("data-testid", "safe-question");
  const card = cardPart("section", "card", "safe-question-card");
  card.setAttribute("role", "alertdialog");
  card.setAttribute("aria-label", "Mode sans échec proposé par un lien");
  const text = cardPart("p", "text", "safe-question-text");
  text.textContent =
    "L'adresse ouverte demande le mode sans échec, qui coupe vos thèmes, votre CSS, vos packs de sons et vos plugins sur cet appareil. Ils attendent votre réponse. Un doute sur l'origine du lien ? Gardez-les.";
  const row = cardPart("div", "actions", "safe-question-actions");
  const keep = cardPart("button", "main", "safe-question-keep");
  keep.type = "button";
  keep.textContent = "Garder mes thèmes et mes mods";
  keep.addEventListener("click", () => {
    host.remove();
    resume();
  });
  const enter = cardPart("button", "", "safe-question-enter");
  enter.type = "button";
  enter.textContent = "Passer en mode sans échec";
  enter.addEventListener("click", () => {
    host.remove();
    entered();
    enterSafeMode("link");
  });
  row.append(keep, enter);
  card.append(text, row);
  cardShadow(host, BOTTOM_CARD_CSS, card);
  pinAtBottom(host);
}
