import { writable } from "svelte/store";
import type { Readable } from "svelte/store";
import type { BudgetLoad } from "./cameraBudget";

export type MaskMode = "off" | "loading" | "segment" | "motion";

export type CameraState = {
  mode: MaskMode;
  load: BudgetLoad | null;
  notice: string | null;
  canRetry: boolean;
};

export const SEGMENT_FAILED =
  "La détection de la personne n'a pas pu démarrer sur cet appareil : le masque par mouvement la remplace.";
export const SEGMENT_SLOW =
  "La détection de la personne dépassait le temps d'une image depuis 3 secondes : le masque par mouvement, plus léger, a pris le relais.";

const IDLE: CameraState = { mode: "off", load: null, notice: null, canRetry: false };

type Claim = { state: CameraState; retry: () => void };

const state = writable<CameraState>(IDLE);
const claims = new Map<number, Claim>();
let serial = 0;

export const cameraStatus: Readable<CameraState> = { subscribe: state.subscribe };

function newest(): Claim | null {
  let latest = 0;
  for (const id of claims.keys()) {
    latest = Math.max(latest, id);
  }
  return claims.get(latest) ?? null;
}

function publish(): void {
  state.set(newest()?.state ?? IDLE);
}

export function claimCamera(onRetry: () => void): number {
  serial += 1;
  claims.set(serial, { state: { ...IDLE, mode: "loading" }, retry: onRetry });
  publish();
  return serial;
}

export function reportCamera(id: number, next: Partial<CameraState>): void {
  const claim = claims.get(id);
  if (claim !== undefined) {
    claims.set(id, { ...claim, state: { ...claim.state, ...next } });
    publish();
  }
}

export function releaseCamera(id: number): void {
  if (claims.delete(id)) {
    publish();
  }
}

export function retrySegmentation(): void {
  newest()?.retry();
}
