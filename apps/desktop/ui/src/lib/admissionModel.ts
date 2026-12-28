import type { Id } from "./api";

export const QUESTIONS_MAX = 5;
export const OPTIONS_MIN = 2;
export const OPTIONS_MAX = 10;
export const QUESTION_TITLE_MAX = 150;
export const OPTION_MAX = 80;
export const SHORT_MAX = 150;
export const PARAGRAPH_MAX = 1_000;
export const REASON_MAX = 300;
export const CONTACT_MAX = 1_000;

export type QuestionKind = "short" | "paragraph" | "choice";

export type ApplicationQuestion = {
  id: string;
  title: string;
  kind: QuestionKind;
  required?: boolean;
  multiple?: boolean;
  options?: string[];
};

export type GuildAdmission = {
  guild_id: Id;
  applications: boolean;
  rules: boolean;
  questions: ApplicationQuestion[];
  pending: number;
};

export type ApplicationStatus = "pending" | "approved" | "rejected" | "withdrawn" | "expired";

export type ApplicationAnswer = { question: string; text?: string; choices?: string[] };

export type GivenAnswer = { question_id: string; question: string; text?: string; choices?: string[] };

export type OwnApplication = {
  id: Id;
  guild_id: Id;
  guild_name: string;
  guild_icon_url: string | null;
  status: ApplicationStatus;
  note?: string;
  created_at: number;
  expires_at: number;
  decided_at?: number;
  reapply_at?: number;
  answers?: ApplicationAnswer[];
};

export type ApplicationForm = {
  guild_id: Id;
  guild_name: string;
  guild_icon_url: string | null;
  applications: boolean;
  questions: ApplicationQuestion[];
  paused?: boolean;
  wait_days: number;
  keep_days: number;
  own?: OwnApplication;
};

export type PublicPerson = { id: Id; username: string; display_name?: string | null; avatar_url?: string | null };

export type MemberApplication = {
  id: Id;
  guild_id: Id;
  applicant: PublicPerson;
  status: ApplicationStatus;
  source: "invite" | "vanity" | "discovery";
  answers?: ApplicationAnswer[];
  reviewer?: PublicPerson;
  note?: string;
  contacted_by?: PublicPerson;
  contacted_at?: number;
  created_at: number;
  expires_at: number;
  decided_at?: number;
};

export type MemberApplicationPage = { applications: MemberApplication[]; pending: number; next_before?: Id };

export type AnswerDraft = { text: string; choices: string[] };

export const STATUS_LABELS: Readonly<Record<ApplicationStatus, string>> = {
  pending: "En attente",
  approved: "Acceptée",
  rejected: "Refusée",
  withdrawn: "Retirée",
  expired: "Expirée",
};

export const SOURCE_LABELS: Readonly<Record<MemberApplication["source"], string>> = {
  invite: "Par une invitation",
  vanity: "Par l'adresse du serveur",
  discovery: "Depuis Découvrir",
};

export function personName(person: PublicPerson | undefined): string {
  if (person === undefined) {
    return "un ancien membre";
  }
  const shown = person.display_name?.trim();
  return shown === undefined || shown === "" ? person.username : shown;
}

export function freshQuestionId(questions: readonly ApplicationQuestion[]): string {
  const taken = new Set(questions.map((question) => question.id));
  let number = 1;
  while (taken.has(`q${number}`)) {
    number += 1;
  }
  return `q${number}`;
}

export function sampleQuestions(): ApplicationQuestion[] {
  return [
    { id: "q1", title: "Comment avez-vous connu ce serveur ?", kind: "short", required: true, multiple: false, options: [] },
    { id: "q2", title: "Qu'aimeriez-vous y trouver ?", kind: "paragraph", required: true, multiple: false, options: [] },
    {
      id: "q3",
      title: "Quand êtes-vous le plus souvent là ?",
      kind: "choice",
      required: false,
      multiple: true,
      options: ["En journée", "Le soir", "Le week-end"],
    },
  ];
}

export function moved<T>(list: readonly T[], index: number, step: -1 | 1): T[] {
  const target = index + step;
  const next = [...list];
  if (target < 0 || target >= next.length || next[index] === undefined) {
    return next;
  }
  [next[index], next[target]] = [next[target], next[index]];
  return next;
}

export function questionsIssue(questions: readonly ApplicationQuestion[]): string | null {
  for (const [index, question] of questions.entries()) {
    const place = `Question ${index + 1}`;
    if (question.title.trim() === "") {
      return `${place} : écrivez son intitulé.`;
    }
    if (question.kind === "choice") {
      const options = (question.options ?? []).map((option) => option.trim()).filter((option) => option !== "");
      if (options.length < OPTIONS_MIN) {
        return `${place} : proposez au moins ${OPTIONS_MIN} choix.`;
      }
      if (new Set(options).size !== options.length) {
        return `${place} : deux choix portent le même texte.`;
      }
    }
  }
  return null;
}

export function cleanedQuestions(questions: readonly ApplicationQuestion[]): ApplicationQuestion[] {
  return questions.map((question) => ({
    id: question.id,
    title: question.title.trim(),
    kind: question.kind,
    required: question.required === true,
    ...(question.kind === "choice"
      ? {
          multiple: question.multiple === true,
          options: (question.options ?? []).map((option) => option.trim()).filter((option) => option !== ""),
        }
      : {}),
  }));
}

export function missingAnswer(
  questions: readonly ApplicationQuestion[],
  drafts: Readonly<Record<string, AnswerDraft>>,
): string | null {
  const missing = questions.find((question) => {
    if (question.required !== true) {
      return false;
    }
    const draft = drafts[question.id];
    return question.kind === "choice"
      ? (draft?.choices.length ?? 0) === 0
      : (draft?.text.trim() ?? "") === "";
  });
  return missing === undefined ? null : `Répondez à « ${missing.title} » pour envoyer votre candidature.`;
}

export function givenAnswers(
  questions: readonly ApplicationQuestion[],
  drafts: Readonly<Record<string, AnswerDraft>>,
): GivenAnswer[] {
  return questions.flatMap((question): GivenAnswer[] => {
    const draft = drafts[question.id];
    if (draft === undefined) {
      return [];
    }
    if (question.kind === "choice") {
      return draft.choices.length === 0 ? [] : [{ question_id: question.id, question: question.title, choices: [...draft.choices] }];
    }
    const text = draft.text.trim();
    return text === "" ? [] : [{ question_id: question.id, question: question.title, text }];
  });
}

export function keptDrafts(
  questions: readonly ApplicationQuestion[],
  drafts: Readonly<Record<string, AnswerDraft>>,
): Record<string, AnswerDraft> {
  return Object.fromEntries(
    questions.map((question) => {
      const draft = drafts[question.id];
      const choices = (draft?.choices ?? []).filter((choice) => (question.options ?? []).includes(choice));
      return [
        question.id,
        { text: draft?.text ?? "", choices: question.multiple === true ? choices : choices.slice(0, 1) },
      ];
    }),
  );
}

export function hasWritten(drafts: Readonly<Record<string, AnswerDraft>>): boolean {
  return Object.values(drafts).some((draft) => draft.text.trim() !== "" || draft.choices.length > 0);
}

export function answerText(answer: ApplicationAnswer): string {
  const text = answer.choices !== undefined && answer.choices.length > 0 ? answer.choices.join(", ") : (answer.text ?? "");
  return text === "" ? "Sans réponse" : text;
}

export function mayApply(own: OwnApplication | undefined, now: number): boolean {
  if (own === undefined) {
    return true;
  }
  return own.status !== "pending" && (own.reapply_at === undefined || own.reapply_at <= now);
}
