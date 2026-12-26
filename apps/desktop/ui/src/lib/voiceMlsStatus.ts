import { writable } from "svelte/store";
import { IDLE_MLS } from "./voiceMlsDriver";
import type { MlsPhase, MlsView } from "./voiceMlsDriver";

export const mlsView = writable<MlsView>(IDLE_MLS);

export const MLS_PHASE_LABELS: Record<MlsPhase, string> = {
  idle: "inactif",
  loading: "chargement du module…",
  founding: "fondation du groupe…",
  waiting: "en attente d'accueil…",
  synced: "synchronisé",
  committing: "validation en cours…",
  resyncing: "resynchronisation…",
  unavailable: "indisponible",
};

export function mlsPhaseLabel(view: MlsView, others: number): string {
  if (view.phase === "synced" && !(view.confirmed && view.members.length > 1)) {
    return others > 0 ? "en attente des autres participants…" : "seul dans le groupe";
  }
  return MLS_PHASE_LABELS[view.phase];
}
