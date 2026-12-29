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
};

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
    return shorten(value);
  }
  if (typeof value === "boolean") {
    return value ? "oui" : "non";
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

export function describeChanges(changes: unknown): string[] {
  if (!isRecord(changes)) {
    return [];
  }
  return pairs(changes)
    .slice(0, CHANGE_LIMIT)
    .map(([key, value]) => {
      const label = LABELS[key] ?? key;
      return isRecord(value) && ("old" in value || "new" in value)
        ? `${label} : ${show(key, value.old)} → ${show(key, value.new)}`
        : `${label} : ${show(key, value)}`;
    });
}
