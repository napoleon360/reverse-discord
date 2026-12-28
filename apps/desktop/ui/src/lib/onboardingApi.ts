import { ApiError, idSegment, request } from "./api";
import type { Id } from "./api";
import type { GuildOnboarding, MemberOnboarding, OnboardingDraft } from "./onboarding";

export type Outcome<T> = { ok: true; value: T } | { ok: false; error: string };

export const ONBOARDING_CHANGED =
  "Quelqu'un d'autre a modifié l'accueil depuis que vous l'avez ouvert. Rien n'a été enregistré : relisez-le, puis refaites votre modification.";

const REFUSALS: Readonly<Record<number, string>> = {
  40035: "Vous êtes exclu temporairement : vos choix seront possibles à la fin de l'exclusion.",
  40079: "Acceptez d'abord le règlement du serveur.",
  40097: "Un rôle géré par un robot ne peut pas être proposé à l'accueil.",
  40102: "Protection anti-raid : les nouveaux arrivants patientent quelques minutes avant de choisir.",
  40103: "Un rôle d'accueil ne peut donner que l'accès à des salons, sans permission de modération ni d'administration.",
  40183: ONBOARDING_CHANGED,
};

function failed<T>(error: unknown): Outcome<T> {
  if (error instanceof ApiError) {
    const known = REFUSALS[error.code ?? 0];
    if (known !== undefined) {
      return { ok: false, error: known };
    }
    if (error.status === 403) {
      return { ok: false, error: "Vous ne pouvez pas proposer un rôle placé au-dessus du vôtre." };
    }
    if (error.status === 429) {
      return { ok: false, error: "Trop de modifications rapprochées : patientez une minute." };
    }
    return { ok: false, error: error.message };
  }
  return { ok: false, error: "Serveur injoignable." };
}

async function attempt<T>(task: () => Promise<T>): Promise<Outcome<T>> {
  try {
    return { ok: true, value: await task() };
  } catch (error) {
    return failed(error);
  }
}

export function memberOnboarding(guildId: Id): Promise<Outcome<MemberOnboarding>> {
  return attempt(() => request<MemberOnboarding>("GET", `/guilds/${idSegment(guildId)}/onboarding`));
}

export function onboardingConfig(guildId: Id): Promise<Outcome<GuildOnboarding>> {
  return attempt(() => request<GuildOnboarding>("GET", `/guilds/${idSegment(guildId)}/onboarding/config`));
}

export function saveOnboarding(guildId: Id, draft: OnboardingDraft): Promise<Outcome<GuildOnboarding>> {
  return attempt(() => request<GuildOnboarding>("PUT", `/guilds/${idSegment(guildId)}/onboarding`, draft));
}

export function answerOnboarding(guildId: Id, optionIds: string[]): Promise<Outcome<MemberOnboarding>> {
  return attempt(() =>
    request<MemberOnboarding>("PUT", `/guilds/${idSegment(guildId)}/onboarding/answers`, { option_ids: optionIds }),
  );
}

export async function screeningPending(guildId: Id): Promise<boolean> {
  try {
    const screening = await request<{ enabled?: boolean; pending?: boolean }>(
      "GET",
      `/guilds/${idSegment(guildId)}/screening`,
    );
    return screening.enabled === true && screening.pending === true;
  } catch {
    return false;
  }
}
