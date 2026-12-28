import { ApiError, idSegment, request } from "./api";
import type { Id } from "./api";
import type {
  ApplicationForm,
  ApplicationQuestion,
  ApplicationStatus,
  GivenAnswer,
  GuildAdmission,
  MemberApplicationPage,
  OwnApplication,
} from "./admissionModel";
import { describe } from "./store";

export type ApplicationTarget = { kind: "invite"; code: string } | { kind: "discover"; guildId: Id };

export type GuildVanity = {
  guild_id: Id;
  slug: string | null;
  uses: number;
  held: { slug: string; until: number }[];
};

export type Outcome<T> = { ok: true; value: T } | { ok: false; error: string };

export const APPLICATION_REQUIRED = 40174;

const REFUSALS: Readonly<Record<number, string>> = {
  40101: "Ce serveur a suspendu ses arrivées après une vague d'inscriptions : réessayez dans quelques minutes.",
  [APPLICATION_REQUIRED]: "Ce serveur examine les candidatures : postulez pour le rejoindre.",
  40175: "Ce serveur a refusé votre candidature il y a moins de 24 heures : vous pourrez postuler de nouveau après ce délai.",
  40176: "Trop de candidatures attendent déjà : réessayez plus tard.",
  40177: "Cette candidature n'attend plus de réponse : elle a déjà été traitée, retirée ou elle a expiré.",
  40178: "Cette personne ne peut pas rejoindre le serveur pour l'instant.",
  40179: "Cette adresse est déjà prise.",
  40180: "Cette adresse est réservée : choisissez-en une autre.",
  40181: "Terminez d'abord toutes les étapes du guide.",
  40182: "Votre serveur garde déjà 5 anciennes adresses : reprenez-en une, ou attendez qu'une place se libère.",
};

export function admissionRefusal(failure: unknown): string {
  if (failure instanceof ApiError) {
    const known = REFUSALS[failure.code ?? 0];
    if (known !== undefined) {
      return known;
    }
    if (failure.status === 429) {
      return "Trop de demandes rapprochées : patientez un peu avant de recommencer.";
    }
  }
  return describe(failure);
}

export function needsApplication(failure: unknown): boolean {
  return failure instanceof ApiError && failure.code === APPLICATION_REQUIRED;
}

export async function asked<T>(
  task: () => Promise<T>,
  overrides: Readonly<Partial<Record<number, string>>> = {},
): Promise<Outcome<T>> {
  try {
    return { ok: true, value: await task() };
  } catch (failure) {
    const code = failure instanceof ApiError ? REFUSALS[failure.code ?? 0] : undefined;
    const status = failure instanceof ApiError ? (overrides[failure.code ?? 0] ?? overrides[failure.status]) : undefined;
    return { ok: false, error: code ?? status ?? admissionRefusal(failure) };
  }
}

function doorOf(target: ApplicationTarget): string {
  return target.kind === "invite"
    ? `/invites/${encodeURIComponent(target.code)}/application`
    : `/guilds/${idSegment(target.guildId)}/discover-application`;
}

export function applicationForm(target: ApplicationTarget): Promise<Outcome<ApplicationForm>> {
  return asked(() => request<ApplicationForm>("GET", doorOf(target)), {
    403: "Vous ne pouvez pas rejoindre ce serveur.",
    404: "Cette invitation est invalide ou a expiré.",
  });
}

export function sendApplication(target: ApplicationTarget, answers: GivenAnswer[]): Promise<Outcome<OwnApplication>> {
  return asked(() => request<OwnApplication>("POST", doorOf(target), { answers }), {
    400: "Le formulaire de ce serveur vient de changer. Ce que vous avez écrit est gardé : relisez les questions, puis envoyez de nouveau.",
    403: "Vous ne pouvez pas rejoindre ce serveur.",
    404: "Cette invitation est invalide ou a expiré.",
  });
}

export function ownApplications(): Promise<Outcome<OwnApplication[]>> {
  return asked(() => request<OwnApplication[]>("GET", "/users/@me/guild-applications"));
}

export function withdrawApplication(id: Id): Promise<Outcome<unknown>> {
  return asked(() => request<unknown>("DELETE", `/users/@me/guild-applications/${idSegment(id)}`));
}

export function guildAdmission(guildId: Id): Promise<Outcome<GuildAdmission>> {
  return asked(() => request<GuildAdmission>("GET", `/guilds/${idSegment(guildId)}/admission`));
}

export function saveAdmission(
  guildId: Id,
  applications: boolean,
  questions: ApplicationQuestion[],
): Promise<Outcome<GuildAdmission>> {
  return asked(
    () => request<GuildAdmission>("PUT", `/guilds/${idSegment(guildId)}/admission`, { applications, questions }),
    { 400: "Le serveur a refusé ces questions : vérifiez leurs intitulés et leurs choix." },
  );
}

export function memberApplications(
  guildId: Id,
  status: ApplicationStatus | null,
  before: Id | null,
): Promise<Outcome<MemberApplicationPage>> {
  const query = new URLSearchParams();
  if (status !== null) {
    query.set("status", status);
  }
  if (before !== null) {
    query.set("before", before);
  }
  const suffix = query.size === 0 ? "" : `?${query.toString()}`;
  return asked(() =>
    request<MemberApplicationPage>("GET", `/guilds/${idSegment(guildId)}/member-applications${suffix}`),
  );
}

export function waitingApplications(guildId: Id): Promise<Outcome<{ pending: number }>> {
  return asked(() =>
    request<{ pending: number }>("GET", `/guilds/${idSegment(guildId)}/member-applications/pending`),
  );
}

function decide(guildId: Id, id: Id, step: string, body: unknown): Promise<Outcome<unknown>> {
  return asked(
    () =>
      request<unknown>(
        "POST",
        `/guilds/${idSegment(guildId)}/member-applications/${idSegment(id)}/${step}`,
        body,
      ),
    { 403: "Vous n'avez plus la permission d'examiner les candidatures de ce serveur." },
  );
}

export function approveApplication(guildId: Id, id: Id): Promise<Outcome<unknown>> {
  return decide(guildId, id, "approve", {});
}

export function rejectApplication(guildId: Id, id: Id, reason: string): Promise<Outcome<unknown>> {
  return decide(guildId, id, "reject", { reason });
}

export async function contactApplicant(guildId: Id, id: Id, content: string): Promise<Outcome<unknown>> {
  return asked(
    () =>
      request<unknown>(
        "POST",
        `/guilds/${idSegment(guildId)}/member-applications/${idSegment(id)}/contact`,
        { content },
      ),
    {
      400: "Vous avez bloqué cette personne : débloquez-la avant de lui écrire.",
      403: "Vous n'avez plus la permission d'examiner les candidatures de ce serveur.",
    },
  );
}

export function guildVanity(guildId: Id): Promise<Outcome<GuildVanity>> {
  return asked(() => request<GuildVanity>("GET", `/guilds/${idSegment(guildId)}/vanity`));
}

export function saveVanity(guildId: Id, slug: string): Promise<Outcome<GuildVanity>> {
  return asked(() => request<GuildVanity>("PUT", `/guilds/${idSegment(guildId)}/vanity`, { slug }), {
    400: "Utilisez 3 à 32 lettres sans accent, chiffres ou tirets, sans tiret au début, à la fin ni en double.",
  });
}

export function cutVanity(guildId: Id): Promise<Outcome<GuildVanity>> {
  return asked(() => request<GuildVanity>("DELETE", `/guilds/${idSegment(guildId)}/vanity`));
}
