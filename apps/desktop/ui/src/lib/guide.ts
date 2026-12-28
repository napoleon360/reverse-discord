import { writable } from "svelte/store";
import { asked } from "./admission";
import type { Outcome } from "./admission";
import type { PublicPerson } from "./admissionModel";
import { idSegment, request } from "./api";
import type { Id } from "./api";
import { compareIds } from "./format";

export const TASKS_MIN = 3;
export const TASKS_MAX = 5;
export const RESOURCES_MAX = 7;
export const WELCOME_MAX = 1_000;
export const TITLE_MAX = 60;
export const DESCRIPTION_MAX = 200;

export type GuideTaskKind = "accept_rules" | "read_channel" | "post_message" | "choose_role" | "complete_profile";

export type GuideTask = { id: string; title: string; kind: GuideTaskKind; channel_id?: Id; hidden?: boolean };

export type GuideResource = { channel_id: Id; title: string; description?: string; kept?: number };

export type GuideDoubtReason = "empty_channel" | "closed_channel" | "read_only_channel" | "no_role_offered";

export type GuideDoubt = { task_id: string; reason: GuideDoubtReason };

export type GuildGuide = {
  guild_id: Id;
  enabled: boolean;
  welcome: string;
  author?: PublicPerson;
  tasks: GuideTask[];
  resources: GuideResource[];
  doubts?: GuideDoubt[];
  updated_at?: number;
};

export const DOUBTS: Readonly<Record<GuideDoubtReason, string>> = {
  empty_channel: "Ce salon n'a aucun message : l'étape reste cachée aux membres tant qu'il n'y a rien à lire.",
  closed_channel: "Une personne qui vient d'arriver ne voit pas ce salon : l'étape lui est cachée.",
  read_only_channel: "Une personne qui vient d'arriver ne peut pas écrire dans ce salon : l'étape lui est cachée.",
  no_role_offered: "L'accueil ne propose aucun rôle : l'étape reste cachée aux membres.",
};

export type MemberGuideTask = GuideTask & { done: boolean };

export type MemberGuide = {
  guild_id: Id;
  enabled: boolean;
  welcome: string;
  author?: PublicPerson;
  tasks: MemberGuideTask[];
  resources: (GuideResource & { closed?: boolean })[];
  key_channel_ids: Id[];
  finished: boolean;
  hidden: boolean;
};

export type GuideDraft = {
  enabled: boolean;
  welcome: string;
  author_id: Id | null;
  tasks: GuideTask[];
  resources: GuideResource[];
  updated_at: number;
};

export const TASK_KINDS: readonly { kind: GuideTaskKind; label: string; title: string }[] = [
  { kind: "accept_rules", label: "Accepter le règlement", title: "Lisez et acceptez le règlement" },
  { kind: "read_channel", label: "Lire un salon", title: "Lisez les informations du serveur" },
  { kind: "post_message", label: "Écrire un premier message", title: "Présentez-vous" },
  { kind: "choose_role", label: "Choisir un rôle", title: "Choisissez vos centres d'intérêt" },
  { kind: "complete_profile", label: "Compléter son profil", title: "Complétez votre profil" },
];

export const GUIDE_CHANGED =
  "Quelqu'un d'autre a modifié le guide depuis que vous l'avez ouvert. Rien n'a été enregistré : relisez-le, puis refaites votre modification.";

export const guideOpen = writable(false);

export const memberGuide = writable<MemberGuide | null>(null);

export function needsChannel(kind: GuideTaskKind): boolean {
  return kind === "read_channel" || kind === "post_message";
}

export function freshTaskId(tasks: readonly GuideTask[]): string {
  const taken = new Set(tasks.map((task) => task.id));
  let number = 1;
  while (taken.has(`t${number}`)) {
    number += 1;
  }
  return `t${number}`;
}

export function guideIssue(draft: GuideDraft, known: ReadonlySet<Id>): string | null {
  if (draft.enabled && draft.welcome.trim() === "") {
    return "Écrivez un message de bienvenue avant d'activer le guide.";
  }
  if (draft.enabled && draft.tasks.length < TASKS_MIN) {
    return `Ajoutez au moins ${TASKS_MIN} étapes avant d'activer le guide.`;
  }
  for (const [index, task] of draft.tasks.entries()) {
    if (task.hidden === true) {
      continue;
    }
    if (task.title.trim() === "") {
      return `Étape ${index + 1} : écrivez son titre.`;
    }
    if (needsChannel(task.kind) && (task.channel_id === undefined || !known.has(task.channel_id))) {
      return `Étape ${index + 1} : choisissez un salon.`;
    }
  }
  for (const [index, page] of draft.resources.entries()) {
    if (page.kept !== undefined) {
      continue;
    }
    if (!known.has(page.channel_id)) {
      return `Page ${index + 1} : choisissez un salon.`;
    }
    if (page.title.trim() === "") {
      return `Page ${index + 1} : écrivez son titre.`;
    }
  }
  const shown = draft.resources.filter((page) => page.kept === undefined).map((page) => page.channel_id);
  if (new Set(shown).size !== shown.length) {
    return "Deux pages montrent le même salon.";
  }
  return null;
}

export function cleanedDraft(draft: GuideDraft): GuideDraft {
  return {
    ...draft,
    welcome: draft.welcome.trim(),
    tasks: draft.tasks.map((task) => ({
      id: task.id,
      title: task.title.trim(),
      kind: task.kind,
      ...(task.hidden === true ? { hidden: true } : needsChannel(task.kind) ? { channel_id: task.channel_id } : {}),
    })),
    resources: draft.resources.map((page) => ({
      channel_id: page.channel_id,
      title: page.title.trim(),
      description: (page.description ?? "").trim(),
      ...(page.kept === undefined ? {} : { kept: page.kept }),
    })),
  };
}

export function previewOf(guildId: Id, draft: GuideDraft, author: PublicPerson | undefined): MemberGuide {
  const cleaned = cleanedDraft({
    ...draft,
    tasks: draft.tasks.filter((task) => task.hidden !== true),
    resources: draft.resources.filter((page) => page.kept === undefined),
  });
  return {
    guild_id: guildId,
    enabled: true,
    welcome: cleaned.welcome,
    author,
    tasks: cleaned.tasks.map((task) => ({ ...task, done: false })),
    resources: cleaned.resources,
    key_channel_ids: [
      ...new Set(cleaned.tasks.flatMap((task) => (task.channel_id === undefined ? [] : [task.channel_id]))),
    ],
    finished: false,
    hidden: false,
  };
}

export function mergedPage<T extends { id: Id }>(known: readonly T[], latest: readonly T[], full: boolean): T[] {
  const oldest = latest[0]?.id;
  if (oldest === undefined || !full || !known.some((entry) => compareIds(entry.id, oldest) >= 0)) {
    return [...latest];
  }
  return [...known.filter((entry) => compareIds(entry.id, oldest) < 0), ...latest];
}

export function shownTasks(tasks: readonly MemberGuideTask[], known: ReadonlySet<Id>): MemberGuideTask[] {
  return tasks.filter((task) => task.done || task.channel_id === undefined || known.has(task.channel_id));
}

export function progressLabel(tasks: readonly MemberGuideTask[]): string {
  const done = tasks.filter((task) => task.done).length;
  return `${done} étape${done > 1 ? "s" : ""} sur ${tasks.length}`;
}

export function loadGuide(guildId: Id): Promise<Outcome<MemberGuide>> {
  return asked(() => request<MemberGuide>("GET", `/guilds/${idSegment(guildId)}/guide`));
}

export function hideGuide(guildId: Id, hidden: boolean): Promise<Outcome<MemberGuide>> {
  return asked(() => request<MemberGuide>("PUT", `/guilds/${idSegment(guildId)}/guide/hidden`, { hidden }));
}

export function guideConfig(guildId: Id): Promise<Outcome<GuildGuide>> {
  return asked(() => request<GuildGuide>("GET", `/guilds/${idSegment(guildId)}/guide/config`));
}

export function saveGuide(guildId: Id, draft: GuideDraft): Promise<Outcome<GuildGuide>> {
  return asked(() => request<GuildGuide>("PUT", `/guilds/${idSegment(guildId)}/guide/config`, cleanedDraft(draft)), {
    40183: GUIDE_CHANGED,
    400: "Le serveur a refusé ce guide : vérifiez que chaque salon existe encore, et que la personne qui signe fait toujours partie de l'équipe.",
  });
}
