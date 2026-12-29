import type { AutomodTrigger, Id } from "./api";

export type AutomodAction =
  | { type: "block_message" }
  | { type: "delete_message" }
  | { type: "send_alert"; channel_id: Id }
  | { type: "timeout"; duration_secs: number }
  | { type: "pause_invites" }
  | { type: "hold_newcomers" };

export type AutomodRule = {
  id: Id;
  guild_id: Id;
  name: string;
  enabled: boolean;
  trigger_type: AutomodTrigger;
  trigger_metadata: {
    keywords?: string[];
    allow_list?: string[];
    mention_limit?: number;
    spam_count?: number;
    spam_window_secs?: number;
    similarity?: number;
    join_threshold?: number;
    join_window_secs?: number;
    lockdown_secs?: number;
    policy?: string;
    min_confidence?: number;
    fallback?: "allow" | "hold";
    adult_channels?: boolean;
  };
  actions: AutomodAction[];
  exempt_role_ids: Id[];
  exempt_channel_ids: Id[];
  updated_at: number;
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
  spamCount: number;
  spamWindow: number;
  similarity: number;
  joinThreshold: number;
  joinWindow: number;
  lockdown: number;
  pauseInvites: boolean;
  holdNewcomers: boolean;
};

export type RaidState = {
  guild_id: Id;
  active: boolean;
  rule_id?: Id;
  started_at?: number;
  until?: number;
  joins: number;
  pause_invites: boolean;
  hold_newcomers: boolean;
};

export const TRIGGER_LABELS: Readonly<Record<AutomodTrigger, string>> = {
  keyword: "Mots ou expressions bloqués",
  link: "Liens externes",
  invite: "Invitations vers d'autres serveurs",
  mention_spam: "Mentions en masse",
  spam: "Rafales de messages identiques",
  raid: "Vague d'arrivées (anti-raid)",
  ai_policy: "Politique lue par l'IA",
};

export const FIXED_TRIGGERS = (Object.keys(TRIGGER_LABELS) as AutomodTrigger[]).filter((trigger) => trigger !== "ai_policy");

export const LOCKDOWN_CHOICES: readonly { value: number; label: string }[] = [
  { value: 300, label: "5 minutes" },
  { value: 900, label: "15 minutes" },
  { value: 3_600, label: "1 heure" },
  { value: 21_600, label: "6 heures" },
  { value: 86_400, label: "24 heures" },
];

export function inRange(value: number, low: number, high: number): boolean {
  return Number.isInteger(value) && value >= low && value <= high;
}

export function matchedLabel(trigger: AutomodTrigger, matched: string | null | undefined): string | null {
  if (matched === null || matched === undefined || matched === "") {
    return null;
  }
  const burst = /^(\d+)x\/(\d+)s$/.exec(matched);
  if (trigger === "spam" && burst !== null) {
    return `${burst[1]} messages similaires en ${burst[2]} s`;
  }
  const wave = /^(\d+)\/(\d+)s$/.exec(matched);
  if (trigger === "raid" && wave !== null) {
    return `${wave[1]} arrivées en ${wave[2]} s`;
  }
  return `« ${matched} »`;
}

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
    spamCount: 4,
    spamWindow: 30,
    similarity: 85,
    joinThreshold: 10,
    joinWindow: 60,
    lockdown: 900,
    pauseInvites: trigger === "raid",
    holdNewcomers: trigger === "raid",
    ...(trigger === "raid" ? { block: false } : {}),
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
    spamCount: rule.trigger_metadata.spam_count ?? 4,
    spamWindow: rule.trigger_metadata.spam_window_secs ?? 30,
    similarity: rule.trigger_metadata.similarity ?? 85,
    joinThreshold: rule.trigger_metadata.join_threshold ?? 10,
    joinWindow: rule.trigger_metadata.join_window_secs ?? 60,
    lockdown: rule.trigger_metadata.lockdown_secs ?? 900,
    pauseInvites: rule.actions.some((action) => action.type === "pause_invites"),
    holdNewcomers: rule.actions.some((action) => action.type === "hold_newcomers"),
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
  if (draft.trigger === "spam") {
    if (!inRange(draft.spamCount, 2, 20)) {
      return "Une rafale compte de 2 à 20 messages";
    }
    if (!inRange(draft.spamWindow, 5, 600)) {
      return "La fenêtre d'une rafale va de 5 à 600 secondes";
    }
    if (!inRange(draft.similarity, 50, 100)) {
      return "La ressemblance va de 50 à 100 %";
    }
  }
  if (draft.trigger === "raid") {
    if (!inRange(draft.joinThreshold, 3, 500)) {
      return "Le seuil d'arrivées va de 3 à 500";
    }
    if (!inRange(draft.joinWindow, 10, 3_600)) {
      return "La fenêtre d'arrivées va de 10 secondes à 1 heure";
    }
    if (!draft.pauseInvites && !draft.holdNewcomers && draft.alertChannel === null) {
      return "Choisissez au moins une réaction à la vague d'arrivées";
    }
    return null;
  }
  if (!draft.block && draft.alertChannel === null && draft.timeout === null) {
    return "Choisissez au moins une action";
  }
  return null;
}

export function ruleBody(draft: RuleDraft): Record<string, unknown> {
  const actions: AutomodAction[] = [];
  const raid = draft.trigger === "raid";
  if (draft.block && !raid) {
    actions.push({ type: "block_message" });
  }
  if (draft.alertChannel !== null) {
    actions.push({ type: "send_alert", channel_id: draft.alertChannel });
  }
  if (draft.timeout !== null && !raid) {
    actions.push({ type: "timeout", duration_secs: draft.timeout });
  }
  if (raid && draft.pauseInvites) {
    actions.push({ type: "pause_invites" });
  }
  if (raid && draft.holdNewcomers) {
    actions.push({ type: "hold_newcomers" });
  }
  const metadata: Record<string, unknown> = {};
  if (draft.trigger === "keyword") {
    metadata.keywords = lines(draft.words);
  } else if (draft.trigger === "link") {
    metadata.allow_list = lines(draft.allowList);
  } else if (draft.trigger === "mention_spam") {
    metadata.mention_limit = Math.round(draft.mentionLimit);
  } else if (draft.trigger === "spam") {
    metadata.spam_count = Math.round(draft.spamCount);
    metadata.spam_window_secs = Math.round(draft.spamWindow);
    metadata.similarity = Math.round(draft.similarity);
  } else if (draft.trigger === "raid") {
    metadata.join_threshold = Math.round(draft.joinThreshold);
    metadata.join_window_secs = Math.round(draft.joinWindow);
    metadata.lockdown_secs = Math.round(draft.lockdown);
  }
  return {
    name: draft.name.trim(),
    trigger_metadata: metadata,
    actions,
    exempt_role_ids: raid ? [] : draft.exemptRoles,
    exempt_channel_ids: raid ? [] : draft.exemptChannels,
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
  if (rule.actions.some((action) => action.type === "pause_invites")) {
    parts.push("suspend les invitations");
  }
  if (rule.actions.some((action) => action.type === "hold_newcomers")) {
    parts.push("met les arrivants en attente");
  }
  return parts.join(", ");
}
