import { ApiError, UnreachableError, getBaseUrl, getToken, idSegment, request, toApiError } from "../api";
import type { Id } from "../api";
import { IntegrityError, catalogPath, errorText, verifiedBytes } from "./marketText";

export type MarketClass = "theme" | "soundpack" | "plugin";
export type MarketStatus = "pending_review" | "approved" | "rejected" | "revoked";
export type MarketSort = "popular" | "recent" | "rating";
export type FileKind = "manifest" | "sound" | "style" | "code" | "preview" | "asset";
export type ReportState = "open" | "resolved" | "dismissed";

export type MarketPolicy = {
  enabled: boolean;
  allow_js_plugins: boolean;
  require_approval: boolean;
  mods_per_user: number;
  publish_per_day: number;
};

export type MarketAuthor = { id: Id; username: string; display_name?: string };

export type MarketMod = {
  id: Id;
  slug: string;
  manifest_id: string;
  name: string;
  summary: string;
  class: MarketClass;
  author: MarketAuthor;
  version: string | null;
  version_id: Id | null;
  sha256: string | null;
  size: number | null;
  permissions: string[];
  status: MarketStatus;
  verified: boolean;
  featured: boolean;
  installs: number;
  rating_average: number;
  rating_count: number;
  created_at: number;
  updated_at: number;
  withdrawn?: boolean;
};

export type MarketVersion = {
  id: Id;
  version: string;
  sha256: string;
  size: number;
  permissions: string[];
  release_notes: string;
  status: MarketStatus;
  review_reason?: string;
  reviewed_at?: number;
  created_at: number;
};

export type MarketFile = { path: string; size: number; sha256: string; kind: FileKind };
export type MarketSound = { id: string; path: string; duration_ms: number; container: string };
export type MarketRating = { user: MarketAuthor; stars: number; review: string; created_at: number; updated_at: number };

export type MarketDetail = MarketMod & {
  description: string;
  versions: MarketVersion[];
  files: MarketFile[];
  sounds: MarketSound[];
  styles: string[];
  code_path: string | null;
  preview_path: string | null;
  ratings: MarketRating[];
  my_rating: MarketRating | null;
  reported: boolean;
  installed: boolean;
  revoked_reason?: string;
};

export type CatalogPage = { mods: MarketMod[]; featured: MarketMod[]; total: number; offset: number; limit: number };

export type CatalogQuery = { q: string; kind: MarketClass | null; verifiedOnly: boolean; sort: MarketSort; offset: number };

export type MyMod = MarketMod & { versions: MarketVersion[]; revoked_reason?: string; open_reports: number };

export type RevokedMod = { id: Id; manifest_id: string; class: MarketClass; name: string; reason: string; revoked_at: number; sha256: string[] };

export type ModUpdate = { id: Id; version_id: Id; version: string; sha256: string; permissions: string[] };

export type SyncReply = { revoked: RevokedMod[]; updates: ModUpdate[]; withdrawn: Id[]; elsewhere: MarketMod[]; revocations_head?: string };

export type RevocationsPage = { revoked: RevokedMod[]; cursor: string | null; more: boolean };

export type ReviewEntry = { mod: MarketMod; version: MarketVersion; description: string };

export type SourceFile = { path: string; size: number; sha256: string; kind: FileKind; text: string | null };

export type ReviewSource = { mod: MarketMod; version: MarketVersion; manifest: string; files: SourceFile[] };

export type AdminReport = {
  id: Id;
  mod: MarketMod;
  reporter: MarketAuthor;
  reason: string;
  status: ReportState;
  created_at: number;
  resolved_at?: number;
};

export {
  ARCHIVE_REFUSED_CODE,
  CLASS_LABEL,
  CLOSED_CODE,
  IntegrityError,
  MARKET_VIEW_KEY,
  NOTES_MAX,
  REASON_MAX,
  REVIEW_MAX,
  REVOKED_CODE,
  SHA_HEADER,
  STATUS_LABEL,
  SUMMARY_MAX,
  directionMark,
  installsText,
  starsText,
  textIssue,
} from "./marketText";

const SESSION_EXPIRED = 40001;

export function marketPolicy(): Promise<MarketPolicy> {
  return request<MarketPolicy>("GET", "/marketplace/status");
}

export function fetchCatalog(query: CatalogQuery, limit = 24): Promise<CatalogPage> {
  return request<CatalogPage>("GET", catalogPath(query, limit));
}

export function fetchDetail(id: Id): Promise<MarketDetail> {
  return request<MarketDetail>("GET", `/marketplace/mods/${idSegment(id)}`);
}

export function fetchRatings(id: Id, offset: number): Promise<MarketRating[]> {
  return request<MarketRating[]>("GET", `/marketplace/mods/${idSegment(id)}/ratings?offset=${Math.max(0, Math.floor(offset))}`);
}

export function rateMod(id: Id, stars: number, review: string): Promise<MarketDetail> {
  return request<MarketDetail>("PUT", `/marketplace/mods/${idSegment(id)}/rating`, { stars, review: review.trim() });
}

export function unrateMod(id: Id): Promise<MarketDetail> {
  return request<MarketDetail>("DELETE", `/marketplace/mods/${idSegment(id)}/rating`);
}

export function reportMod(id: Id, reason: string): Promise<void> {
  return request<void>("POST", `/marketplace/mods/${idSegment(id)}/report`, { reason: reason.trim() });
}

export function recordInstall(id: Id, versionId: Id): Promise<void> {
  return request<void>("POST", `/marketplace/mods/${idSegment(id)}/install`, { version_id: idSegment(versionId) });
}

export function forgetInstall(id: Id): Promise<void> {
  return request<void>("DELETE", `/marketplace/mods/${idSegment(id)}/install`);
}

export function fetchMine(): Promise<MyMod[]> {
  return request<MyMod[]>("GET", "/marketplace/mine");
}

export function withdrawMod(id: Id): Promise<void> {
  return request<void>("DELETE", `/marketplace/mods/${idSegment(id)}`);
}

export function syncMods(mods: readonly { id: Id; sha256: string }[]): Promise<SyncReply> {
  return request<SyncReply>("POST", "/marketplace/sync", { mods: mods.slice(0, 64) });
}

export function fetchRevocations(after: string | null): Promise<RevocationsPage> {
  return request<RevocationsPage>("GET", `/marketplace/revocations${after === null ? "" : `?after=${encodeURIComponent(after)}`}`);
}

export function reviewQueue(): Promise<ReviewEntry[]> {
  return request<ReviewEntry[]>("GET", "/admin/marketplace/queue");
}

export function reviewSource(versionId: Id): Promise<ReviewSource> {
  return request<ReviewSource>("GET", `/admin/marketplace/versions/${idSegment(versionId)}/source`);
}

export function approveVersion(versionId: Id, reason: string): Promise<MarketMod> {
  return request<MarketMod>("POST", `/admin/marketplace/versions/${idSegment(versionId)}/approve`, { reason: reason.trim() });
}

export function rejectVersion(versionId: Id, reason: string): Promise<MarketMod> {
  return request<MarketMod>("POST", `/admin/marketplace/versions/${idSegment(versionId)}/reject`, { reason: reason.trim() });
}

export function revokeMod(id: Id, reason: string): Promise<RevokedMod> {
  return request<RevokedMod>("POST", `/admin/marketplace/mods/${idSegment(id)}/revoke`, { reason: reason.trim() });
}

export function featureMod(id: Id, featured: boolean): Promise<void> {
  return request<void>("PUT", `/admin/marketplace/mods/${idSegment(id)}/featured`, { featured });
}

export function adminMods(): Promise<MarketMod[]> {
  return request<MarketMod[]>("GET", "/admin/marketplace/mods");
}

export function adminReports(status: ReportState | null): Promise<AdminReport[]> {
  return request<AdminReport[]>("GET", `/admin/marketplace/reports${status === null ? "" : `?status=${status}`}`);
}

export function resolveReport(id: Id, status: "resolved" | "dismissed"): Promise<void> {
  return request<void>("POST", `/admin/marketplace/reports/${idSegment(id)}/resolve`, { status });
}

async function raw(path: string, init: RequestInit, retried = false): Promise<Response> {
  const token = getToken();
  const headers = new Headers(init.headers);
  if (token !== null) {
    headers.set("authorization", `Bearer ${token}`);
  }
  let response: Response;
  try {
    response = await fetch(`${getBaseUrl()}/api/v1${path}`, { ...init, headers });
  } catch (failure) {
    throw new UnreachableError(failure);
  }
  if (response.ok) {
    return response;
  }
  const failure = toApiError(response.status, await response.text());
  if (failure.code === SESSION_EXPIRED && !retried) {
    await marketPolicy();
    return raw(path, init, true);
  }
  throw failure;
}

export async function downloadMod(id: Id, versionId: Id, expectedSha: string): Promise<Uint8Array> {
  const response = await raw(`/marketplace/mods/${idSegment(id)}/download?version=${idSegment(versionId)}`, { method: "GET" });
  return verifiedBytes(response, expectedSha, true);
}

export async function fetchModFile(id: Id, versionId: Id | null, file: MarketFile): Promise<Uint8Array> {
  const params = new URLSearchParams({ path: file.path });
  if (versionId !== null) {
    params.set("version", idSegment(versionId));
  }
  const response = await raw(`/marketplace/mods/${idSegment(id)}/files?${params.toString()}`, { method: "GET" });
  return verifiedBytes(response, file.sha256, false);
}

export async function publishArchive(
  archive: Uint8Array,
  summary: string,
  notes: string,
  target: Id | null,
): Promise<MyMod> {
  const form = new FormData();
  form.append("summary", summary.trim());
  form.append("release_notes", notes.trim());
  form.append("archive", new Blob([archive as Uint8Array<ArrayBuffer>], { type: "application/octet-stream" }), "mod.rcordmod");
  const path = target === null ? "/marketplace/mods" : `/marketplace/mods/${idSegment(target)}/versions`;
  const response = await raw(path, { method: "POST", body: form });
  return (await response.json()) as MyMod;
}

export function marketError(failure: unknown, fallback: string): string {
  if (failure instanceof IntegrityError) {
    return failure.message;
  }
  if (failure instanceof UnreachableError) {
    return "Serveur injoignable : vérifiez votre connexion puis réessayez.";
  }
  if (failure instanceof ApiError) {
    return errorText(failure.status, failure.code, failure.message) ?? fallback;
  }
  return fallback;
}
