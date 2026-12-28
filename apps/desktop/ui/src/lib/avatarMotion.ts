import { writable } from "svelte/store";
import { readOwn, writeOwn } from "./look";

export type AvatarMotion = "hover" | "always";

export type MotionState = { pref: AvatarMotion; reduced: boolean };

const KEY = "rcord.avatarMotion";
const QUERY =
  typeof matchMedia === "function" ? matchMedia("(prefers-reduced-motion: reduce)") : null;

export const motion = writable<MotionState>({ pref: "hover", reduced: QUERY?.matches === true });

QUERY?.addEventListener("change", (event) => motion.update((state) => ({ ...state, reduced: event.matches })));

export function restoreAvatarMotion(): void {
  motion.update((state) => ({ ...state, pref: readOwn(KEY) === "always" ? "always" : "hover" }));
}

export function setAvatarMotion(pref: AvatarMotion): void {
  motion.update((state) => (state.pref === pref ? state : { ...state, pref }));
  writeOwn(KEY, pref);
}

export function animates(state: MotionState, hovering: boolean): boolean {
  return !state.reduced && (state.pref === "always" || hovering);
}
