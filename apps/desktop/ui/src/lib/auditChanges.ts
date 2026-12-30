import { formatDate } from "./format";

const CHANGE_LIMIT = 8;
const VALUE_LIMIT = 60;

const LABELS: Record<string, string> = {
  old: "Avant",
  new: "Après",
  voice_encrypted: "Chiffrement des appels",
  name: "Nom",
  topic: "Sujet",
  position: "Position",
  parent_id: "Catégorie",
  slowmode_secs: "Mode lent",
  user_limit: "Limite de places",
  enabled: "Activé",
  applications: "Sur candidature",
  questions: "Questions",
  previous: "Ancienne adresse",
  slug: "Adresse",
  tasks: "Étapes",
  resources: "Pages",
  slots: "Soutiens",
  open: "Public sur le web",
  channel_id: "Salon",
  keep_days: "Jours gardés",
  rule_name: "Règle",
  rule_id: "Identifiant de la règle",
  message_id: "Identifiant du message",
  trigger_type: "Type de règle",
  matched: "Motif",
  confidence: "Certitude (%)",
  policy: "Politique",
  external_service: "Service extérieur accepté",
  false_positive: "Faux positif",
  min_confidence: "Seuil de certitude (%)",
  actions: "Actions",
  timeout_secs: "Durée d'exclusion (s)",
  fallback: "Si l'IA ne répond pas",
  adult_channels: "Salons 18+ lus",
  summaries_enabled: "Résumés de conversations",
  summaries_adult_rooms: "Résumer aussi les salons 18+",
  mention_limit: "Mentions permises",
  spam_count: "Messages en rafale",
  spam_window_secs: "Fenêtre de la rafale (s)",
  similarity: "Ressemblance (%)",
  join_threshold: "Arrivées avant confinement",
  join_window_secs: "Fenêtre des arrivées (s)",
  lockdown_secs: "Durée du confinement (s)",
  keywords: "Mots surveillés modifiés",
  allow_list: "Exceptions modifiées",
  exemptions: "Rôles ou salons exemptés modifiés",
  alert_channel: "Salon d'alertes modifié",
};

const WORDS: Record<string, string> = {
  block_message: "bloquer",
  send_alert: "alerter",
  timeout: "exclure temporairement",
  pause_invites: "suspendre les invitations",
  hold_newcomers: "mettre les arrivants en attente",
  delete_message: "supprimer",
  allow: "laisser passer",
  hold: "bloquer",
};

const ADDRESSES: ReadonlySet<string> = new Set(["previous", "slug"]);

type Fields = Record<string, unknown>;

const isRecord = (value: unknown): value is Fields => typeof value === "object" && value !== null && !Array.isArray(value);

const shorten = (raw: string): string => (raw.length > VALUE_LIMIT ? `${raw.slice(0, VALUE_LIMIT - 1)}…` : raw);

function show(key: string, value: unknown): string {
  if (value === null || value === undefined) {
    return "aucun";
  }
  if (key === "voice_encrypted") {
    return value === true ? "chiffré (expérimental)" : "non chiffré";
  }
  if (typeof value === "number" && /(_until|_at)$/.test(key)) {
    return formatDate(value);
  }
  if (typeof value === "string") {
    return key === "fallback" ? (WORDS[value] ?? value) : shorten(value);
  }
  if (typeof value === "boolean") {
    return value ? "oui" : "non";
  }
  if (key === "actions" && Array.isArray(value)) {
    return value.length === 0 ? "aucune" : value.map((name) => WORDS[String(name)] ?? String(name)).join(", ");
  }
  return shorten(JSON.stringify(value));
}

function pairs(changes: Fields): [string, unknown][] {
  const { old, new: next } = changes;
  if (!isRecord(old) || !isRecord(next)) {
    return Object.entries(changes);
  }
  return [...new Set([...Object.keys(old), ...Object.keys(next)])]
    .filter((key) => JSON.stringify(old[key] ?? null) !== JSON.stringify(next[key] ?? null))
    .map((key) => [key, { old: old[key], new: next[key] }]);
}

export type ChangeLine = { text: string; address: boolean };

export function describeChanges(changes: unknown): string[] {
  return changeLines(changes).map((line) => line.text);
}

export function changeLines(changes: unknown): ChangeLine[] {
  if (!isRecord(changes)) {
    return [];
  }
  return pairs(changes)
    .slice(0, CHANGE_LIMIT)
    .map(([key, value]) => {
      const label = LABELS[key] ?? key;
      const text =
        isRecord(value) && ("old" in value || "new" in value)
          ? `${label} : ${show(key, value.old)} → ${show(key, value.new)}`
          : `${label} : ${show(key, value)}`;
      return { text, address: ADDRESSES.has(key) };
    });
}
