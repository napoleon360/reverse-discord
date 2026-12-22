const SHOWN = ":not([hidden], [hidden] *)";
const FIELD_TAGS = ["input", "textarea"] as const;

export const ZONE_SELECTOR = "[data-rcord-protected]";
export const TRIAL_SELECTOR = '[data-rcord-protected="market-trial"]';
export const SHOWN_ZONE = `${ZONE_SELECTOR}${SHOWN}`;
export const SCREEN_ZONE = `${ZONE_SELECTOR}:not(${TRIAL_SELECTOR})${SHOWN}`;
export const SECRET_FIELD = `:is([type="password"], [autocomplete~="current-password" i], [autocomplete~="new-password" i], [autocomplete~="one-time-code" i])${SHOWN}`;

function secretFieldShown(): boolean {
  for (const tag of FIELD_TAGS) {
    for (const field of document.getElementsByTagName(tag)) {
      if (field.matches(SECRET_FIELD)) {
        return true;
      }
    }
  }
  return false;
}

export function sensitiveScreenShown(): boolean {
  return document.querySelector(SCREEN_ZONE) !== null || secretFieldShown();
}
