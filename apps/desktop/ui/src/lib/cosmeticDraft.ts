import type { CosmeticTheme, Cosmetics } from "./cosmeticIds";

export type CosmeticDraft = {
  theme: CosmeticTheme | null;
  avatar_decoration: string | null;
  profile_effect: string | null;
  nameplate: string | null;
};

export function draftOf(cosmetics: Cosmetics | null | undefined): CosmeticDraft {
  return {
    theme: cosmetics?.theme ?? null,
    avatar_decoration: cosmetics?.avatar_decoration ?? null,
    profile_effect: cosmetics?.profile_effect ?? null,
    nameplate: cosmetics?.nameplate ?? null,
  };
}

export function cosmeticsOf(draft: CosmeticDraft): Cosmetics {
  const shaped: Cosmetics = {};
  if (draft.theme !== null) {
    shaped.theme = draft.theme;
  }
  if (draft.avatar_decoration !== null) {
    shaped.avatar_decoration = draft.avatar_decoration;
  }
  if (draft.profile_effect !== null) {
    shaped.profile_effect = draft.profile_effect;
  }
  if (draft.nameplate !== null) {
    shaped.nameplate = draft.nameplate;
  }
  return shaped;
}
