import type { Id } from "./api";

export type OnboardingOption = {
  id: string;
  label: string;
  description?: string;
  role_ids: Id[];
  channel_ids: Id[];
  hidden_channels?: number;
};

export type OnboardingPrompt = {
  id: string;
  title: string;
  single_select?: boolean;
  required?: boolean;
  options: OnboardingOption[];
};

export type GuildOnboarding = {
  guild_id: Id;
  enabled: boolean;
  prompts: OnboardingPrompt[];
  default_channel_ids: Id[];
  hidden_default_channels?: number;
  updated_at?: number;
};

export type OnboardingDraft = Omit<GuildOnboarding, "guild_id"> & {
  hidden_default_channels: number;
  updated_at: number;
};

export type MemberOnboarding = {
  guild_id: Id;
  onboarding: GuildOnboarding;
  option_ids: string[];
  granted_role_ids: Id[];
  completed_at?: number;
  pending: boolean;
};

export const PROMPTS_MAX = 5;
export const OPTIONS_MAX = 12;
export const OPTION_ROLES_MAX = 5;
export const OPTION_CHANNELS_MAX = 5;
export const DEFAULT_CHANNELS_MAX = 10;
export const TITLE_MAX_CHARS = 100;
export const LABEL_MAX_CHARS = 50;
export const DESCRIPTION_MAX_CHARS = 120;

const SELF_ASSIGNABLE = (1 << 0) | (1 << 1) | (1 << 3) | (1 << 4) | (1 << 12) | (1 << 13) | (1 << 14);

export function selfAssignable(permissions: number): boolean {
  return (permissions & ~SELF_ASSIGNABLE) === 0;
}

export function freshId(prefix: string, taken: ReadonlySet<string>): string {
  for (let index = 1; index < 10_000; index += 1) {
    const candidate = `${prefix}${index}`;
    if (!taken.has(candidate)) {
      return candidate;
    }
  }
  return `${prefix}${taken.size + 1}`;
}

export function usedIds(prompts: readonly OnboardingPrompt[]): Set<string> {
  const ids = new Set<string>();
  for (const prompt of prompts) {
    ids.add(prompt.id);
    for (const option of prompt.options) {
      ids.add(option.id);
    }
  }
  return ids;
}

export function veiledOption(option: OnboardingOption): boolean {
  return (option.hidden_channels ?? 0) > 0 && option.role_ids.length === 0 && option.label === "";
}

function length(text: string): number {
  return Array.from(text.trim()).length;
}

export function draftIssue(enabled: boolean, prompts: readonly OnboardingPrompt[], defaults: readonly Id[], hiddenDefaults = 0): string | null {
  if (prompts.length > PROMPTS_MAX) {
    return `L'accueil pose au plus ${PROMPTS_MAX} questions.`;
  }
  if (defaults.length + hiddenDefaults > DEFAULT_CHANNELS_MAX) {
    return `Recommandez au plus ${DEFAULT_CHANNELS_MAX} salons.`;
  }
  for (const prompt of prompts) {
    if (length(prompt.title) === 0 || length(prompt.title) > TITLE_MAX_CHARS) {
      return `Chaque question compte 1 à ${TITLE_MAX_CHARS} caractères.`;
    }
    if (prompt.options.length === 0 || prompt.options.length > OPTIONS_MAX) {
      return `Chaque question propose 1 à ${OPTIONS_MAX} réponses.`;
    }
    for (const option of prompt.options) {
      const hidden = option.hidden_channels ?? 0;
      if (veiledOption(option)) {
        continue;
      }
      if (length(option.label) === 0 || length(option.label) > LABEL_MAX_CHARS) {
        return `Chaque réponse compte 1 à ${LABEL_MAX_CHARS} caractères.`;
      }
      if (length(option.description ?? "") > DESCRIPTION_MAX_CHARS) {
        return `Une description compte au plus ${DESCRIPTION_MAX_CHARS} caractères.`;
      }
      if (option.role_ids.length > OPTION_ROLES_MAX || option.channel_ids.length + hidden > OPTION_CHANNELS_MAX) {
        return `Une réponse donne au plus ${OPTION_ROLES_MAX} rôles et ${OPTION_CHANNELS_MAX} salons.`;
      }
      if (option.role_ids.length === 0 && option.channel_ids.length + hidden === 0) {
        return `La réponse « ${option.label.trim() || "sans nom"} » doit donner un rôle ou un salon.`;
      }
    }
  }
  if (enabled && prompts.length === 0 && defaults.length + hiddenDefaults === 0) {
    return "Un accueil actif pose une question ou recommande un salon.";
  }
  return null;
}

export function toggleAnswer(prompts: readonly OnboardingPrompt[], chosen: readonly string[], optionId: string): string[] {
  const prompt = prompts.find((entry) => entry.options.some((option) => option.id === optionId));
  if (prompt === undefined) {
    return [...chosen];
  }
  if (chosen.includes(optionId)) {
    return chosen.filter((id) => id !== optionId);
  }
  if (prompt.single_select === true) {
    const siblings = new Set(prompt.options.map((option) => option.id));
    return [...chosen.filter((id) => !siblings.has(id)), optionId];
  }
  return [...chosen, optionId];
}

export function unanswered(prompts: readonly OnboardingPrompt[], chosen: readonly string[]): OnboardingPrompt | null {
  return (
    prompts.find(
      (prompt) => prompt.required === true && !prompt.options.some((option) => chosen.includes(option.id)),
    ) ?? null
  );
}

export function channelsOf(onboarding: GuildOnboarding, chosen: readonly string[]): Id[] {
  const ids: Id[] = [...onboarding.default_channel_ids];
  for (const prompt of onboarding.prompts) {
    for (const option of prompt.options) {
      if (chosen.includes(option.id)) {
        for (const channel of option.channel_ids) {
          if (!ids.includes(channel)) {
            ids.push(channel);
          }
        }
      }
    }
  }
  return ids;
}
