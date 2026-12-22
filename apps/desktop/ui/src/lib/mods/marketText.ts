import { MOD_ERROR_TEXT, sha256Hex } from "./modFormat";
import type { ModErrorCode } from "./modFormat";
import type { InstalledEntry } from "./marketRegistry";
import type { CatalogQuery, MarketClass, MarketStatus, RevokedMod } from "./marketplace";

export const SUMMARY_MAX = 140;
export const NOTES_MAX = 1000;
export const REVIEW_MAX = 500;
export const REASON_MAX = 500;
export const SHA_HEADER = "x-rcord-mod-sha256";
export const MARKET_VIEW_KEY = "rcord.market.view";
export const ARCHIVE_REFUSED_CODE = 40153;
export const CLOSED_CODE = 40154;
export const QUOTA_CODE = 40155;
export const CONFLICT_CODE = 40156;
export const REVOKED_CODE = 40157;
export const TEXT_CODE = 40158;

export const CLASS_LABEL: Readonly<Record<MarketClass, string>> = {
  theme: "Thème",
  soundpack: "Pack de sons",
  plugin: "Plugin",
};

export const STATUS_LABEL: Readonly<Record<MarketStatus, string>> = {
  pending_review: "En attente de revue",
  approved: "Publié",
  rejected: "Refusé",
  revoked: "Révoqué",
};

export type LocalItem = { kind: MarketClass; localId: string; name: string; manifestId: string; sha256: string | null; active: boolean };

export class IntegrityError extends Error {
  constructor() {
    super("L'empreinte SHA-256 du fichier reçu ne correspond pas à celle annoncée : il est écarté.");
    this.name = "IntegrityError";
  }
}

export function directionMark(text: string): boolean {
  return /[؜‎‏‪-‮⁦-⁩﻿]/u.test(text);
}

export function textIssue(text: string, max: number, required: boolean, multiline: boolean): string | null {
  const trimmed = text.trim();
  if (required && trimmed === "") {
    return "Ce champ est obligatoire.";
  }
  if (Array.from(trimmed).length > max) {
    return `${max} caractères au plus.`;
  }
  if (directionMark(text)) {
    return "Les caractères invisibles de direction du texte sont refusés.";
  }
  const controls = multiline ? /[\u0000-\u0009\u000b-\u001f\u007f-\u009f]/u : /[\u0000-\u001f\u007f-\u009f]/u;
  if (controls.test(trimmed.replace(/\r\n/g, "\n"))) {
    return multiline ? "Caractères de contrôle refusés." : "Une seule ligne, sans caractère de contrôle.";
  }
  return null;
}

export function catalogPath(query: CatalogQuery, limit: number): string {
  const params = new URLSearchParams();
  const search = query.q.trim();
  if (search !== "") {
    params.set("q", search.slice(0, 64));
  }
  if (query.kind !== null) {
    params.set("kind", query.kind);
  }
  if (query.verifiedOnly) {
    params.set("verified_only", "true");
  }
  params.set("sort", query.sort);
  params.set("offset", String(Math.max(0, Math.floor(query.offset))));
  params.set("limit", String(limit));
  return `/marketplace/mods?${params.toString()}`;
}

export async function verifiedBytes(response: Response, expected: string, header: boolean): Promise<Uint8Array> {
  if (header && response.headers.get(SHA_HEADER) !== expected) {
    throw new IntegrityError();
  }
  const bytes = new Uint8Array(await response.arrayBuffer());
  if ((await sha256Hex(bytes)) !== expected) {
    throw new IntegrityError();
  }
  return bytes;
}

export function revocationMatches(item: LocalItem, revoked: RevokedMod, installed: readonly InstalledEntry[]): boolean {
  if (item.kind !== revoked.class) {
    return false;
  }
  if (item.sha256 !== null && revoked.sha256.includes(item.sha256)) {
    return true;
  }
  return installed.some((entry) => entry.modId === revoked.id && entry.kind === item.kind && entry.localId === item.localId);
}

export const REVOKED_COPY = "Ce mod a été révoqué par l'administration de l'instance : son installation est bloquée.";

export function revocationReason(reason: string): string {
  return `Révoqué par l'administration de l'instance : ${reason}`;
}

export const MOD_REVOKED = "MOD_REVOKED";
const CLASSES: ReadonlySet<string> = new Set(["theme", "soundpack", "plugin"]);

export function readRevoked(value: unknown): RevokedMod | null {
  if (typeof value !== "object" || value === null) {
    return null;
  }
  const raw = value as Record<string, unknown>;
  if (typeof raw.id !== "string" || typeof raw.class !== "string" || !CLASSES.has(raw.class) || !Array.isArray(raw.sha256)) {
    return null;
  }
  const text = (field: unknown): string => (typeof field === "string" ? field : "");
  return {
    id: raw.id,
    manifest_id: text(raw.manifest_id),
    class: raw.class as MarketClass,
    name: text(raw.name),
    reason: text(raw.reason),
    revoked_at: typeof raw.revoked_at === "number" ? raw.revoked_at : 0,
    sha256: raw.sha256.filter((hash): hash is string => typeof hash === "string"),
  };
}

export const SYNC_SPACING_MS = 60_000;
export const FORCED_SYNC_SPACING_MS = 20_000;
export const SYNC_BACKOFF_MS = 120_000;
export const SYNC_STAMP_KEY = "rcord.market.lastSync";
export const CHECKS_KEY = "rcord.market.checks";
export const CHECK_FRESH_MS = 180_000;
const CHECKS_KEPT = 8;

function checksOf(raw: string | null): [string, number][] {
  if (raw === null) {
    return [];
  }
  try {
    const parsed = JSON.parse(raw) as unknown;
    return typeof parsed === "object" && parsed !== null && !Array.isArray(parsed)
      ? Object.entries(parsed).filter((entry): entry is [string, number] => typeof entry[1] === "number" && Number.isFinite(entry[1]))
      : [];
  } catch {
    return [];
  }
}

export function checkedLately(raw: string | null, identity: string, now: number): boolean {
  const at = checksOf(raw).find(([who]) => who === identity)?.[1] ?? 0;
  return at > 0 && at <= now && now - at <= CHECK_FRESH_MS;
}

export function withCheck(raw: string | null, identity: string, now: number): string {
  const others = checksOf(raw).filter(([who]) => who !== identity);
  return JSON.stringify(Object.fromEntries([...others, [identity, now] as [string, number]].slice(-CHECKS_KEPT)));
}

export function syncDelay(lastSync: number, now: number, force: boolean): number {
  return Math.max(0, lastSync + (force ? FORCED_SYNC_SPACING_MS : SYNC_SPACING_MS) - now);
}

export function readStamp(raw: string | null, now: number): number {
  const value = raw === null ? Number.NaN : Number(raw);
  return Number.isFinite(value) && value > 0 && value <= now + SYNC_BACKOFF_MS ? value : 0;
}

export function withoutOpen(raw: string | null, ids: readonly string[]): string | null {
  if (raw === null) {
    return null;
  }
  try {
    const parsed = JSON.parse(raw) as unknown;
    if (typeof parsed !== "object" || parsed === null || Array.isArray(parsed)) {
      return null;
    }
    const open = (parsed as { open?: unknown }).open;
    return typeof open === "string" && ids.includes(open) ? JSON.stringify({ ...parsed, open: null }) : null;
  } catch {
    return null;
  }
}

export function refusalText(message: string): string {
  const split = message.indexOf(":");
  const code = (split < 0 ? message : message.slice(0, split)).trim();
  const known = Object.hasOwn(MOD_ERROR_TEXT, code) ? MOD_ERROR_TEXT[code as ModErrorCode] : null;
  if (known === null) {
    return "elle ne respecte pas le format .rcordmod.";
  }
  const detail = split < 0 ? "" : message.slice(split + 1).trim();
  return detail === "" ? known : `${known} (${detail})`;
}

const FIELD_TEXT: ReadonlyArray<[string, string]> = [
  ["summary", `Le résumé est obligatoire pour un premier envoi et tient en ${SUMMARY_MAX} caractères, sans caractère de contrôle ni de direction.`],
  ["release_notes", `Les notes de version tiennent en ${NOTES_MAX} caractères, sans caractère de contrôle ni de direction.`],
  ["review", `Le commentaire tient en ${REVIEW_MAX} caractères, sans caractère de contrôle ni de direction.`],
  ["reason", `Le motif est obligatoire et tient en ${REASON_MAX} caractères, sans caractère de contrôle ni de direction.`],
];

function fieldText(message: string): string {
  const field = message.split(" ", 1)[0] ?? "";
  const known = FIELD_TEXT.find(([name]) => name === field);
  return known === undefined ? "Un texte est vide, trop long ou contient des caractères de contrôle ou de direction." : known[1];
}

function conflictText(message: string): string {
  if (message.includes("another account")) {
    return "Cet identifiant de mod est déjà publié par un autre compte : changez l'identifiant du manifeste.";
  }
  if (message.includes("greater")) {
    return "Le numéro de version doit être plus grand que toutes les versions déjà envoyées.";
  }
  if (message.includes("class")) {
    return "Une nouvelle version garde le type du mod (thème, pack de sons ou plugin).";
  }
  if (message.includes("differs")) {
    return "L'identifiant du manifeste de cette archive ne correspond pas à ce mod.";
  }
  if (message.includes("not waiting")) {
    return "Cette version n'est plus en attente de revue.";
  }
  if (message.includes("withdrawn")) {
    return "Vous avez retiré ce mod du Marketplace : son identifiant reste réservé pour que l'administration puisse encore le révoquer. Changez l'identifiant du manifeste pour publier à nouveau.";
  }
  return "Conflit avec une publication existante.";
}

function quotaText(message: string): string {
  if (message.includes("the limit of this instance")) {
    return "Vous avez atteint le nombre de mods permis par compte sur cette instance. Les mods publics que vous avez retirés restent comptés, même s'ils ne figurent plus dans « Mes créations ».";
  }
  if (message.includes("maximum number of versions")) {
    return "Ce mod a atteint le nombre de versions permis sur cette instance.";
  }
  if (message.includes("in the last 24 hours")) {
    return "Vous avez atteint le nombre d'envois permis en 24 heures : réessayez plus tard.";
  }
  return "Votre quota de publication est atteint pour le moment.";
}

export function errorText(status: number, code: number | null, message: string): string | null {
  switch (code) {
    case ARCHIVE_REFUSED_CODE:
      return `Archive refusée par la vérification du serveur : ${refusalText(message)}`;
    case CLOSED_CODE:
      return "Le Marketplace ou les plugins JavaScript sont désactivés sur cette instance.";
    case QUOTA_CODE:
      return quotaText(message);
    case CONFLICT_CODE:
      return conflictText(message);
    case REVOKED_CODE:
      return "Ce mod a été révoqué par l'administration de l'instance.";
    case TEXT_CODE:
      return fieldText(message);
    default:
      break;
  }
  if (status === 429) {
    return "Trop de requêtes : patientez quelques minutes puis réessayez.";
  }
  if (status === 404) {
    return "Ce mod n'est plus disponible sur le Marketplace.";
  }
  if (status === 403) {
    return "Action refusée : vous n'avez pas le droit de faire cela.";
  }
  if (status === 413) {
    return "L'archive dépasse 16 Mo.";
  }
  return null;
}

export function starsText(average: number, count: number): string {
  if (count === 0) {
    return "Pas encore noté";
  }
  return `${average.toLocaleString("fr-FR", { maximumFractionDigits: 1 })} sur 5 · ${count} avis`;
}

export function installsText(count: number): string {
  return `${count.toLocaleString("fr-FR")} installation${count > 1 ? "s" : ""}`;
}
