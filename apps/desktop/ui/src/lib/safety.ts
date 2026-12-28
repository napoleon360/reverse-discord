export type SensitiveChoice = "show" | "flagged" | "strangers" | "all";

export type SafetySettings = {
  protected: boolean;
  age_confirmed: boolean;
  sensitive_media: SensitiveChoice;
  locked: boolean;
  linked_parents: number;
};

export function readSafety(raw: unknown): SafetySettings {
  return {
    protected: false,
    age_confirmed: false,
    sensitive_media: "flagged",
    locked: false,
    linked_parents: 0,
    ...(raw as Partial<SafetySettings> | null | undefined),
  };
}

export function gated(channel: { nsfw?: boolean } | null | undefined, safety: SafetySettings | null): boolean {
  return channel?.nsfw === true && safety?.age_confirmed !== true;
}
