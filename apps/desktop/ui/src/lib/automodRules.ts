import type { AutomodTrigger, Id } from "./api";

export type AutomodAction =
  | { type: "block_message" }
  | { type: "send_alert"; channel_id: Id }
  | { type: "timeout"; duration_secs: number };

export type AutomodRule = {
  id: Id;
  guild_id: Id;
  name: string;
  enabled: boolean;
  trigger_type: AutomodTrigger;
  trigger_metadata: { keywords?: string[]; allow_list?: string[]; mention_limit?: number };
  actions: AutomodAction[];
  exempt_role_ids: Id[];
  exempt_channel_ids: Id[];
};

export type RuleDraft = {
  name: string;
  trigger: AutomodTrigger;
  words: string;
  allowList: string;
  mentionLimit: number;
  block: boolean;
  alertChannel: Id | null;
  timeout: number | null;
  exemptRoles: Id[];
  exemptChannels: Id[];
};

export const TRIGGER_LABELS: Readonly<Record<AutomodTrigger, string>> = {
  keyword: "Mots ou expressions bloqués",
  link: "Liens externes",
  invite: "Invitations vers d'autres serveurs",
  mention_spam: "Mentions en masse",
};

export const RULE_TIMEOUTS: readonly { value: number; label: string }[] = [
  { value: 60, label: "1 minute" },
  { value: 600, label: "10 minutes" },
  { value: 3_600, label: "1 heure" },
  { value: 86_400, label: "24 heures" },
];

export function emptyDraft(trigger: AutomodTrigger): RuleDraft {
  return {
    name: TRIGGER_LABELS[trigger],
    trigger,
    words: "",
    allowList: "",
    mentionLimit: 5,
    block: true,
    alertChannel: null,
    timeout: null,
    exemptRoles: [],
    exemptChannels: [],
  };
}

function lines(raw: string): string[] {
  return raw
    .split(/[\n,]/)
    .map((entry) => entry.trim())
    .filter((entry) => entry !== "");
}

export function draftOf(rule: AutomodRule): RuleDraft {
  const alert = rule.actions.find((action) => action.type === "send_alert");
  const timeout = rule.actions.find((action) => action.type === "timeout");
  return {
    name: rule.name,
    trigger: rule.trigger_type,
    words: (rule.trigger_metadata.keywords ?? []).join("\n"),
    allowList: (rule.trigger_metadata.allow_list ?? []).join("\n"),
    mentionLimit: rule.trigger_metadata.mention_limit ?? 5,
    block: rule.actions.some((action) => action.type === "block_message"),
    alertChannel: alert?.type === "send_alert" ? alert.channel_id : null,
    timeout: timeout?.type === "timeout" ? timeout.duration_secs : null,
    exemptRoles: [...rule.exempt_role_ids],
    exemptChannels: [...rule.exempt_channel_ids],
  };
}

export function draftIssue(draft: RuleDraft): string | null {
  if (draft.name.trim() === "") {
    return "Donnez un nom à la règle";
  }
  if (draft.trigger === "keyword" && lines(draft.words).length === 0) {
    return "Ajoutez au moins un mot ou une expression";
  }
  if (draft.trigger === "mention_spam" && !(draft.mentionLimit >= 1 && draft.mentionLimit <= 50)) {
    return "Le seuil de mentions va de 1 à 50";
  }
  if (!draft.block && draft.alertChannel === null && draft.timeout === null) {
    return "Choisissez au moins une action";
  }
  return null;
}

export function ruleBody(draft: RuleDraft): Record<string, unknown> {
  const actions: AutomodAction[] = [];
  if (draft.block) {
    actions.push({ type: "block_message" });
  }
  if (draft.alertChannel !== null) {
    actions.push({ type: "send_alert", channel_id: draft.alertChannel });
  }
  if (draft.timeout !== null) {
    actions.push({ type: "timeout", duration_secs: draft.timeout });
  }
  const metadata: Record<string, unknown> = {};
  if (draft.trigger === "keyword") {
    metadata.keywords = lines(draft.words);
  } else if (draft.trigger === "link") {
    metadata.allow_list = lines(draft.allowList);
  } else if (draft.trigger === "mention_spam") {
    metadata.mention_limit = Math.round(draft.mentionLimit);
  }
  return {
    name: draft.name.trim(),
    trigger_metadata: metadata,
    actions,
    exempt_role_ids: draft.exemptRoles,
    exempt_channel_ids: draft.exemptChannels,
  };
}

export function ruleSummary(rule: AutomodRule): string {
  const parts: string[] = [];
  if (rule.actions.some((action) => action.type === "block_message")) {
    parts.push("bloque");
  }
  if (rule.actions.some((action) => action.type === "send_alert")) {
    parts.push("alerte");
  }
  const timeout = rule.actions.find((action) => action.type === "timeout");
  if (timeout?.type === "timeout") {
    parts.push(`exclut ${RULE_TIMEOUTS.find((choice) => choice.value === timeout.duration_secs)?.label ?? `${timeout.duration_secs} s`}`);
  }
  return parts.join(", ");
}
