import { writable } from "svelte/store";
import { idSegment, request } from "./api";
import type { Id, User } from "./api";

export type FamilyRole = "parent" | "youth";

export type FamilyLink = {
  id: Id;
  role: FamilyRole;
  other: User;
  created_at: number;
  accepted_at: number | null;
  locked: boolean;
};

export type FamilyCode = { code: string; qr_text: string; expires_at: number };

export type FamilyNewcomer = { name: string; at: number };

export type FamilySetting = "password" | "two_factor" | "email" | "passkeys" | "protection" | "privacy";

export type FamilyOverview = {
  link_id: Id;
  youth_id: Id;
  accepted_at: number;
  days: number;
  protected: boolean;
  locked: boolean;
  new_friends: FamilyNewcomer[];
  new_guilds: FamilyNewcomer[];
  voice_calls: number;
  video_calls: number;
  setting_changes: { setting: FamilySetting; at: number }[];
};

export type FamilyChange = { linkId: Id | null; ended: boolean; turn: number };

export const FAMILY_CODE_PREFIX = "rcord-famille:";

export const SHARED: readonly string[] = [
  "le nom de vos nouveaux amis et la date",
  "le nom des serveurs que vous rejoignez et la date",
  "le nombre de vos appels privés, vocaux et vidéo, sans dire avec qui",
  "les changements de vos réglages de sécurité : mot de passe, double authentification, e-mail, passkeys, protection du compte et confidentialité des messages, sans leur contenu",
  "si votre compte est protégé, et si cette protection est verrouillée",
];

export const NEVER_SHARED: readonly string[] = [
  "vos messages, vos fichiers et vos recherches",
  "le nom des salons privés et de vos conversations",
  "vos conversations secrètes",
  "les personnes que vous appelez",
  "ce qui s'est passé avant votre accord",
];

export const SETTING_LABELS: Readonly<Record<FamilySetting, string>> = {
  password: "Mot de passe changé",
  two_factor: "Double authentification modifiée",
  email: "Adresse e-mail modifiée",
  passkeys: "Passkeys modifiées",
  protection: "Protection du compte modifiée",
  privacy: "Confidentialité des messages modifiée",
};

export const LOCK_LIMIT =
  "Le verrou tient tant que le lien existe. L'adolescent peut rompre le lien à tout moment, sans mot de passe parental : le parent en est averti aussitôt, et la protection du compte redevient modifiable.";

export const familyChange = writable<FamilyChange>({ linkId: null, ended: false, turn: 0 });

export function followFamily(payload: Record<string, unknown>): void {
  const linkId = typeof payload.link_id === "string" ? payload.link_id : null;
  familyChange.update((last) => ({ linkId, ended: payload.ended === true, turn: last.turn + 1 }));
}

export function groupedCode(code: string): string {
  return code.match(/.{1,8}/g)?.join(" ") ?? code;
}

export function codeIssue(raw: string): string | null {
  const typed = raw.trim().replace(FAMILY_CODE_PREFIX, "").replace(/[\s-]/g, "");
  if (typed === "") {
    return "Collez ou scannez le code affiché sur l'appareil de l'adolescent.";
  }
  return /^[0-9a-f]{64}$/i.test(typed) ? null : "Un code famille compte 64 chiffres et lettres de a à f.";
}

export function callsLine(voice: number, video: number): string {
  const spoken = voice === 0 ? "aucun appel vocal" : `${voice} appel${voice > 1 ? "s" : ""} ${voice > 1 ? "vocaux" : "vocal"}`;
  const filmed = video === 0 ? "aucun appel vidéo" : `${video} appel${video > 1 ? "s" : ""} vidéo`;
  return `${spoken}, ${filmed}`;
}

export function familyLinks(): Promise<FamilyLink[]> {
  return request<FamilyLink[]>("GET", "/family/links");
}

export function issueFamilyCode(): Promise<FamilyCode> {
  return request<FamilyCode>("POST", "/family/code");
}

export function withdrawFamilyCode(): Promise<void> {
  return request<void>("DELETE", "/family/code");
}

export function joinFamily(code: string): Promise<void> {
  return request<void>("POST", "/family/links", { code });
}

export function acceptFamily(linkId: Id): Promise<void> {
  return request<void>("POST", `/family/links/${idSegment(linkId)}/accept`);
}

export function endFamily(linkId: Id): Promise<void> {
  return request<void>("DELETE", `/family/links/${idSegment(linkId)}`);
}

export function lockProtection(linkId: Id, locked: boolean): Promise<void> {
  return request<void>("PUT", `/family/links/${idSegment(linkId)}`, { locked });
}

export function familyOverview(linkId: Id): Promise<FamilyOverview> {
  return request<FamilyOverview>("GET", `/family/links/${idSegment(linkId)}/overview`);
}
