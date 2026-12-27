import { CARD_CSS, cardPart, cardShadow, pinAbove } from "./pinnedCard";

export const TRIAL_TAG = "rcord-theme-trial";

const PLACE: ReadonlyArray<[string, string]> = [
  ["inset", "auto 0 40px 0"],
  ["width", "fit-content"],
  ["max-width", "min(560px, calc(100vw - 16px))"],
  ["margin", "0 auto"],
];
const TRIAL_CSS = `:host{all:initial!important;display:block!important}
${CARD_CSS}
.card{max-height:calc(100dvh - 80px)}
.name{font-weight:600;unicode-bidi:isolate}
.text{overflow-wrap:anywhere}`;

export type TrialView = { name: string; hidden: boolean };
export type TrialActions = { keep: () => void; cancel: () => void };

export function trialNodes(): HTMLElement[] {
  return [...document.querySelectorAll<HTMLElement>('[data-rcord-protected="market-trial"]')];
}

export function showTrial(view: TrialView, on: TrialActions): { focused: () => boolean; close: () => void } {
  const frame = document.createElement("div");
  frame.setAttribute("data-rcord-protected", "market-trial");
  frame.setAttribute("data-testid", "market-trial");
  const host = document.createElement(TRIAL_TAG);
  host.tabIndex = 0;
  const card = cardPart("section", "card", "market-trial-card");
  card.setAttribute("aria-label", "Essai du thème");
  const text = cardPart("p", "text", "market-trial-text");
  const name = cardPart("bdi", "name", "market-trial-name");
  name.textContent = view.name;
  const effect = view.hidden
    ? "une conversation secrète est ouverte derrière les paramètres, quittez-la pour voir le thème."
    : "rien n'est enregistré tant que vous ne le gardez pas.";
  text.append("Essai de « ", name, ` » : ${effect}`);
  const row = cardPart("div", "actions", "market-trial-actions");
  const keep = cardPart("button", "main", "market-trial-keep");
  keep.type = "button";
  keep.textContent = "Garder ce thème";
  keep.addEventListener("click", on.keep);
  const cancel = cardPart("button", "", "market-trial-cancel");
  cancel.type = "button";
  cancel.textContent = "Annuler l'essai (Échap)";
  cancel.addEventListener("click", on.cancel);
  keep.addEventListener("keydown", (event) => {
    if (event.key === "Tab" && !event.shiftKey) {
      event.stopPropagation();
    }
  });
  row.append(keep, cancel);
  card.append(text, row);
  cardShadow(host, TRIAL_CSS, card, { delegatesFocus: true });
  frame.append(host);
  pinAbove(frame);
  for (const [property, value] of PLACE) {
    frame.style.setProperty(property, value, "important");
  }
  host.focus();
  return { focused: () => document.activeElement === host, close: () => frame.remove() };
}
