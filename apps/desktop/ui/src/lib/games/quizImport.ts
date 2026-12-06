import { ApiError, UnreachableError, idSegment, request } from "../api";
import type { Id } from "../api";
import { describeImportProblem } from "./partyView";

export type ImportOutcome = { ok: true; title: string; count: number } | { ok: false; message: string };

export async function importQuiz(sessionId: Id, raw: string, maxBytes: number): Promise<ImportOutcome> {
  if (new Blob([raw]).size > maxBytes) {
    return { ok: false, message: describeImportProblem("too_large") };
  }
  let parsed: unknown;
  try {
    parsed = JSON.parse(raw);
  } catch {
    return { ok: false, message: describeImportProblem("json") };
  }
  try {
    const result = await request<{ title?: unknown; count?: unknown }>("PUT", `/activities/${idSegment(sessionId)}/quiz`, parsed);
    return { ok: true, title: typeof result?.title === "string" ? result.title : "Quiz importé", count: typeof result?.count === "number" ? result.count : 0 };
  } catch (failure) {
    if (failure instanceof UnreachableError) {
      return { ok: false, message: "Serveur injoignable : réessayez dès la reconnexion." };
    }
    if (failure instanceof ApiError) {
      if (failure.status === 403) {
        return { ok: false, message: "Seul l'hôte peut importer un quiz." };
      }
      if (failure.status === 404) {
        return { ok: false, message: "Cette session de quiz n'existe plus." };
      }
      if (failure.status === 413) {
        return { ok: false, message: describeImportProblem("too_large") };
      }
      if (failure.status === 429) {
        return { ok: false, message: "Trop d'imports rapprochés : patientez quelques secondes." };
      }
      if (failure.code === 40122) {
        return { ok: false, message: "Une partie est en cours : importez votre quiz depuis le salon d'attente." };
      }
      return { ok: false, message: describeImportProblem(failure.message) };
    }
    return { ok: false, message: "Import impossible pour le moment." };
  }
}
