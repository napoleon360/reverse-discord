import { writable } from "svelte/store";

export type AvatarMotion = "hover" | "always";

export type MotionState = { pref: AvatarMotion; reduced: boolean };

const KEY = "rcord.avatarMotion";
const QUERY =
  typeof matchMedia === "function" ? matchMedia("(prefers-reduced-motion: reduce)") : null;

function storedPref(): AvatarMotion {
  try {
    return localStorage.getItem(KEY) === "always" ? "always" : "hover";
  } catch {
    return "hover";
  }
}

export const motion = writable<MotionState>({ pref: storedPref(), reduced: QUERY?.matches === true });

QUERY?.addEventListener("change", (event) => motion.update((state) => ({ ...state, reduced: event.matches })));

export function adoptAvatarMotion(pref: AvatarMotion): void {
  motion.update((state) => (state.pref === pref ? state : { ...state, pref }));
  try {
    localStorage.setItem(KEY, pref);
  } catch {
    return;
  }
}

export function setAvatarMotion(pref: AvatarMotion): void {
  motion.update((state) => ({ ...state, pref }));
  try {
    localStorage.setItem(KEY, pref);
  } catch {
    return;
  }
}

export function animates(state: MotionState, hovering: boolean): boolean {
  return !state.reduced && (state.pref === "always" || hovering);
}
