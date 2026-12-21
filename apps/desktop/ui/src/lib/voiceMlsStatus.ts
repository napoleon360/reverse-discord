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
