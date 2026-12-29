import { asked } from "./admission";
import type { Outcome } from "./admission";
import { ApiError, idSegment, request } from "./api";
import type { AutomodAlert, Id } from "./api";
import { RULE_TIMEOUTS } from "./automodRules";
import type { AutomodAction, AutomodRule } from "./automodRules";
import type { AiPause } from "./socialText";

export type AiPlace = "machine" | "network" | "external" | "unverified";
export type AiPlaceReason = "address" | "declared" | "model_name" | "engine" | "silent";
export type AiEngine = { place: AiPlace; place_reason: AiPlaceReason; service?: string };
export type AiGate = "open" | "not_configured" | "not_allowed" | "awaiting_admin";
export type AiSilence = "slow" | "absent" | "busy" | "invalid" | "paused";
export type AiAction = "alert" | "delete" | "hold";

export type AiRuleState = {
  rule_id: Id;
  awaiting_team: boolean;
  read: number;
  matched: number;
  silences: { slow: number; absent: number; busy: number; invalid: number };
  last_silence?: AiSilence;
  last_silence_at?: number;
  wait_p95_ms?: number;
  waits: number;
  false_positives: number;
};

export type GuildAutomodAi = { gate: AiGate; place?: AiPlace; rules_max: number; since: number; rules: AiRuleState[] };

export type GuildAiNotice = { place?: AiPlace; ai_pause?: AiPause; automod_channel_ids: Id[]; summaries: boolean };

export type AutomodTest = {
  silence?: AiSilence;
  matched: boolean;
  triggers: boolean;
  confidence: number;
  min_confidence: number;
  reason: string;
  duration_ms: number;
};

export type AiDraft = {
  name: string;
  policy: string;
  action: AiAction;
  alertChannel: Id | null;
  timeout: number | null;
  confidence: number;
  holdWithoutAnswer: boolean;
  adultChannels: boolean;
  exemptRoles: Id[];
  exemptChannels: Id[];
};

export const POLICY_MAX = 400;
export const TEST_MAX = 4_000;
export const RULE_CHANGED = 40183;
export const EXTERNAL_NEEDED = 40189;

export const CONFIDENCES: readonly { value: number; label: string }[] = [
  { value: 70, label: "70 % : signale souvent, se trompe plus" },
  { value: 75, label: "75 %" },
  { value: 80, label: "80 %" },
  { value: 85, label: "85 % : conseillé" },
  { value: 90, label: "90 %" },
  { value: 95, label: "95 % : signale peu, se trompe moins" },
];

export const ACTIONS: readonly { value: AiAction; label: string; hint: string }[] = [
  { value: "alert", label: "Prévenir l'équipe", hint: "Le message reste publié. Conseillé pour commencer." },
  { value: "delete", label: "Supprimer le message et prévenir l'équipe", hint: "Le message paraît, puis disparaît quand l'IA a répondu." },
  {
    value: "hold",
    label: "Bloquer le message avant sa publication",
    hint: "Chaque message attend la réponse de l'IA, 2 secondes au plus.",
  },
];

export const POLICY_MODELS: readonly { name: string; policy: string }[] = [
  {
    name: "Arnaques",
    policy:
      "Repérer les messages qui cherchent à tromper pour obtenir de l'argent ou un compte : faux cadeaux, faux placements, faux support technique, demandes de code ou de mot de passe. Un message qui met en garde contre une arnaque est permis.",
  },
  {
    name: "Harcèlement",
    policy:
      "Repérer les menaces et les insultes répétées ou humiliantes qui visent une personne du serveur. Les plaisanteries entre amis, les gros mots qui ne visent personne et les citations pour demander de l'aide sont permis.",
  },
  {
    name: "Publicité",
    policy:
      "Repérer les messages qui font la publicité d'un service, d'une boutique ou d'un autre serveur sans rapport avec la conversation. Répondre à quelqu'un qui demande un conseil d'achat est permis.",
  },
];

const KNOWN = "rcord connaît l'adresse qu'il appelle, pas ce que cette machine fait ensuite des textes.";

const PLACES: Readonly<Record<AiPlace, { badge: string; line: string }>> = {
  machine: { badge: "Sur la machine du serveur", line: `Les textes sont envoyés à une IA sur la même machine que ce serveur rcord. ${KNOWN}` },
  network: { badge: "Sur le réseau privé", line: `Les textes sont envoyés à une IA sur une autre machine du réseau privé de cette instance. ${KNOWN}` },
  external: { badge: "Service extérieur", line: "Les textes partent vers un service extérieur : ils quittent cette instance et son réseau." },
  unverified: { badge: "Non vérifié", line: "Le moteur d'IA ne répond pas : rcord ne sait pas où partiraient les textes, donc rien ne lui est envoyé." },
};

const REASONS: Readonly<Record<AiPlaceReason, string>> = {
  address: "d'après l'adresse du moteur",
  declared: "parce que l'administrateur l'a indiqué",
  model_name: "d'après le nom du modèle, qui tourne dans le nuage",
  engine: "le moteur le dit lui-même",
  silent: "le moteur ne répond pas",
};

const GATES: Readonly<Record<AiGate, string | null>> = {
  open: null,
  not_configured: "Indisponible : l'IA de cette instance n'est pas configurée. Un administrateur de l'instance peut la régler dans le Panneau Admin.",
  not_allowed: "Indisponible : l'administrateur de cette instance n'a pas permis l'AutoMod par l'IA. Il est éteint par défaut.",
  awaiting_admin:
    "En pause : le moteur d'IA transmet à un service extérieur, et l'administrateur de l'instance ne l'a pas encore accepté. Aucun message n'est lu en attendant.",
};

const SILENCES: Readonly<Record<AiSilence, string>> = {
  slow: "l'IA n'a pas répondu à temps",
  absent: "le moteur d'IA est injoignable",
  busy: "l'IA avait trop de textes à lire",
  invalid: "la réponse de l'IA était inutilisable",
  paused: "l'IA est laissée en repos 30 secondes après plusieurs échecs",
};

const REFUSALS: Readonly<Record<number, string>> = {
  40183:
    "Quelqu'un d'autre a modifié cette règle depuis que vous l'avez ouverte. Ce que vous avez écrit est gardé : enregistrez de nouveau pour remplacer sa version, ou annulez pour la relire.",
  40189: "Le moteur d'IA transmet à un service extérieur : confirmez-le pour activer cette règle.",
  40190: "L'AutoMod par l'IA n'est pas disponible sur cette instance pour l'instant.",
  400: "Règle refusée : trois règles d'IA au plus par serveur, une politique de 1 à 400 caractères et un salon d'alerte de ce serveur.",
  403: "Il vous faut la permission « Gérer le serveur ».",
  404: "Cette règle n'existe plus.",
};

export function placeBadge(place: AiPlace): string {
  return PLACES[place].badge;
}

export function placeLine(place: AiPlace): string {
  return PLACES[place].line;
}

export function placeReason(reason: AiPlaceReason): string {
  return REASONS[reason];
}

export function gateLine(gate: AiGate): string | null {
  return GATES[gate];
}

export function silenceLine(silence: AiSilence): string {
  return SILENCES[silence];
}

export function seconds(ms: number): string {
  return `${(Math.max(100, ms) / 1_000).toLocaleString("fr-FR", { maximumFractionDigits: 1 })} s`;
}

const plural = (count: number, one: string, many: string): string => `${count.toLocaleString("fr-FR")} ${count > 1 ? many : one}`;

export function stateLine(state: AiRuleState): string {
  const parts = [plural(state.read, "message lu", "messages lus"), plural(state.matched, "signalé", "signalés")];
  const silent = state.silences.slow + state.silences.absent + state.silences.busy + state.silences.invalid;
  if (silent > 0) {
    parts.push(`${silent.toLocaleString("fr-FR")} sans réponse${state.last_silence === undefined ? "" : ` (${SILENCES[state.last_silence]})`}`);
  }
  if (state.wait_p95_ms !== undefined && state.waits > 0) {
    parts.push(`attente avant publication : ${seconds(state.wait_p95_ms)} au plus pour 95 % des messages`);
  }
  if (state.false_positives > 0) {
    parts.push(plural(state.false_positives, "faux positif noté", "faux positifs notés"));
  }
  return parts.join(" · ");
}

export function actionOf(rule: AutomodRule): AiAction {
  if (rule.actions.some((action) => action.type === "block_message")) {
    return "hold";
  }
  return rule.actions.some((action) => action.type === "delete_message") ? "delete" : "alert";
}

export function aiSummary(rule: AutomodRule): string {
  const parts = [ACTIONS.find((entry) => entry.value === actionOf(rule))?.label ?? ""];
  const timeout = rule.actions.find((action) => action.type === "timeout");
  if (timeout?.type === "timeout") {
    parts.push(`exclusion de ${RULE_TIMEOUTS.find((entry) => entry.value === timeout.duration_secs)?.label ?? `${timeout.duration_secs} s`}`);
  }
  parts.push(`dès ${rule.trigger_metadata.min_confidence ?? 85} % de certitude`);
  return parts.join(" · ");
}

export function newAiDraft(): AiDraft {
  return {
    name: "",
    policy: "",
    action: "alert",
    alertChannel: null,
    timeout: null,
    confidence: 85,
    holdWithoutAnswer: false,
    adultChannels: false,
    exemptRoles: [],
    exemptChannels: [],
  };
}

export function aiDraftOf(rule: AutomodRule): AiDraft {
  const alert = rule.actions.find((action) => action.type === "send_alert");
  const timeout = rule.actions.find((action) => action.type === "timeout");
  return {
    name: rule.name,
    policy: rule.trigger_metadata.policy ?? "",
    action: actionOf(rule),
    alertChannel: alert?.type === "send_alert" ? alert.channel_id : null,
    timeout: timeout?.type === "timeout" ? timeout.duration_secs : null,
    confidence: rule.trigger_metadata.min_confidence ?? 85,
    holdWithoutAnswer: rule.trigger_metadata.fallback === "hold",
    adultChannels: rule.trigger_metadata.adult_channels === true,
    exemptRoles: [...rule.exempt_role_ids],
    exemptChannels: [...rule.exempt_channel_ids],
  };
}

export function letters(raw: string): number {
  return [...raw.trim()].length;
}

export function aiDraftIssue(draft: AiDraft): string | null {
  if (draft.name.trim() === "") {
    return "Donnez un nom à la règle.";
  }
  if (letters(draft.policy) === 0) {
    return "Écrivez ce que l'IA doit repérer.";
  }
  if (letters(draft.policy) > POLICY_MAX) {
    return `La politique tient en ${POLICY_MAX} caractères au plus.`;
  }
  if (draft.action !== "hold" && draft.alertChannel === null) {
    return "Choisissez le salon où l'équipe est prévenue.";
  }
  return null;
}

export function aiRuleBody(draft: AiDraft): Record<string, unknown> {
  const actions: AutomodAction[] = [];
  if (draft.action === "hold") {
    actions.push({ type: "block_message" });
  } else if (draft.action === "delete") {
    actions.push({ type: "delete_message" });
  }
  if (draft.alertChannel !== null) {
    actions.push({ type: "send_alert", channel_id: draft.alertChannel });
  }
  if (draft.timeout !== null) {
    actions.push({ type: "timeout", duration_secs: draft.timeout });
  }
  return {
    name: draft.name.trim(),
    trigger_metadata: {
      policy: draft.policy.trim(),
      min_confidence: draft.confidence,
      fallback: draft.action === "hold" && draft.holdWithoutAnswer ? "hold" : "allow",
      adult_channels: draft.adultChannels,
    },
    actions,
    exempt_role_ids: draft.exemptRoles,
    exempt_channel_ids: draft.exemptChannels,
  };
}

export function testLine(result: AutomodTest): string {
  if (result.silence !== undefined) {
    return `Pas de verdict : ${SILENCES[result.silence]}. Un vrai message suivrait le choix fait pour les absences de réponse.`;
  }
  if (!result.matched) {
    return `Rien à signaler (certitude : ${result.confidence} %, réponse en ${seconds(result.duration_ms)}).`;
  }
  return result.triggers
    ? `La règle agirait (certitude : ${result.confidence} %, réponse en ${seconds(result.duration_ms)}).`
    : `L'IA reconnaît la politique, mais sa certitude (${result.confidence} %) est sous votre seuil de ${result.min_confidence} % : la règle n'agirait pas.`;
}

export function alertVerb(alert: AutomodAlert): string {
  if (alert.blocked) {
    return "a bloqué";
  }
  return alert.deleted === true ? "a supprimé" : "a signalé";
}

const root = (guildId: Id): string => `/guilds/${idSegment(guildId)}/automod`;

export function isCode(failure: unknown, code: number): boolean {
  return failure instanceof ApiError && failure.code === code;
}

export async function readAi(guildId: Id): Promise<Outcome<{ rules: AutomodRule[]; ai: GuildAutomodAi }>> {
  return asked(async () => {
    const [rules, ai] = await Promise.all([
      request<AutomodRule[]>("GET", `${root(guildId)}/rules`),
      request<GuildAutomodAi>("GET", `${root(guildId)}/ai`),
    ]);
    return { rules: rules.filter((rule) => rule.trigger_type === "ai_policy"), ai };
  }, REFUSALS);
}

export function readAiPlace(guildId: Id): Promise<Outcome<GuildAutomodAi>> {
  return asked(() => request<GuildAutomodAi>("GET", `${root(guildId)}/ai`));
}

export type Saved = { ok: true; value: AutomodRule } | { ok: false; error: string; code: number | null };

async function saved(task: () => Promise<AutomodRule>): Promise<Saved> {
  let code: number | null = null;
  const outcome = await asked(async () => {
    try {
      return await task();
    } catch (failure) {
      code = failure instanceof ApiError ? failure.code : null;
      throw failure;
    }
  }, REFUSALS);
  return outcome.ok ? outcome : { ...outcome, code };
}

export function createAiRule(guildId: Id, draft: AiDraft): Promise<Saved> {
  return saved(() => request<AutomodRule>("POST", `${root(guildId)}/rules`, { ...aiRuleBody(draft), trigger_type: "ai_policy", enabled: false }));
}

export function changeAiRule(guildId: Id, rule: Pick<AutomodRule, "id" | "updated_at">, patch: Record<string, unknown>): Promise<Saved> {
  return saved(() => request<AutomodRule>("PATCH", `${root(guildId)}/rules/${idSegment(rule.id)}`, { ...patch, updated_at: rule.updated_at }));
}

export function removeAiRule(guildId: Id, ruleId: Id): Promise<Outcome<unknown>> {
  return asked(() => request<unknown>("DELETE", `${root(guildId)}/rules/${idSegment(ruleId)}`), REFUSALS);
}

export function tryAiRule(guildId: Id, ruleId: Id, content: string): Promise<Outcome<AutomodTest>> {
  return asked(() => request<AutomodTest>("POST", `${root(guildId)}/rules/${idSegment(ruleId)}/test`, { content }), {
    ...REFUSALS,
    400: `Écrivez un texte à essayer, de ${TEST_MAX.toLocaleString("fr-FR")} caractères au plus.`,
  });
}

export function markFalsePositive(channelId: Id, messageId: Id, wrong: boolean): Promise<Outcome<AutomodAlert>> {
  return asked(
    () => request<AutomodAlert>("PATCH", `/channels/${idSegment(channelId)}/messages/${idSegment(messageId)}/automod`, { false_positive: wrong }),
    { 403: "Il vous faut la permission « Gérer les messages » dans ce salon.", 404: "Cette alerte n'existe plus." },
  );
}

export function readAiNotice(guildId: Id): Promise<Outcome<GuildAiNotice>> {
  return asked(() => request<GuildAiNotice>("GET", `${root(guildId)}/notice`));
}

export const NOTICE_UNKNOWN = "Impossible de savoir pour l'instant si une IA lit des messages de ce serveur : rouvrez cette page dans un moment.";

export function roomLabel(room: { name: string; kind: string }): string {
  return room.kind === "text" ? `# ${room.name}` : room.name;
}

export function noticeText(notice: GuildAiNotice, nameOf: (id: Id) => string | null): string[] {
  if (notice.ai_pause === "awaiting_admin") {
    return [
      "Ce serveur a choisi de faire lire des messages par une IA, mais tout est en pause : elle transmettrait à un service extérieur, et l'administrateur de l'instance ne l'a pas encore accepté. Rien ne lui est envoyé en attendant.",
    ];
  }
  const lines: string[] = [];
  if (notice.automod_channel_ids.length > 0) {
    const names = notice.automod_channel_ids.map(nameOf).filter((name): name is string => name !== null);
    const shown = names.slice(0, 5).join(", ");
    const left = notice.automod_channel_ids.length - Math.min(names.length, 5);
    lines.push(
      `La modération de ce serveur fait lire par une IA les nouveaux messages de ${plural(notice.automod_channel_ids.length, "salon que vous voyez", "salons que vous voyez")}${shown === "" ? "" : ` : ${shown}${left > 0 ? ` et ${plural(left, "autre", "autres")}` : ""}`}.`,
    );
  }
  if (notice.summaries) {
    lines.push("Ce serveur fait aussi résumer par une IA ses conversations animées.");
  }
  if (lines.length > 0) {
    lines.push(`${notice.place === undefined ? "" : `${PLACES[notice.place].line} `}Ni la modération ni les résumés ne lisent vos messages privés, de groupe ou secrets.`);
  }
  return lines;
}
