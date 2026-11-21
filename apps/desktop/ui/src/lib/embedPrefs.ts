export const EMBEDS_KEY = "rcord.embeds";
export const EMBEDS_OFF = "off";
export const EMBEDS_ON = "on";

export function embedsWanted(stored: string | null): boolean {
  return stored !== EMBEDS_OFF;
}
