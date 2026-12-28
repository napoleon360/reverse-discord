import { writable } from "svelte/store";
import { readOwn, writeOwn } from "./look";

export type AppIconChoice = "classic" | "aurora" | "ember" | "forest" | "night" | "petal";
export type TypingStyle = "dots" | "wave" | "bar" | "keyboard";

export const APP_ICONS: readonly AppIconChoice[] = ["classic", "aurora", "ember", "forest", "night", "petal"];
export const TYPING_STYLES: readonly TypingStyle[] = ["dots", "wave", "bar", "keyboard"];

const ICON_KEY = "rcord.appIcon";
const TYPING_KEY = "rcord.typingIndicator";

function pick<T extends string>(raw: unknown, known: readonly T[], fallback: T): T {
  return known.find((entry) => entry === raw) ?? fallback;
}

export const appIcon = writable<AppIconChoice>("classic");
export const typingStyle = writable<TypingStyle>("dots");

export function iconHref(choice: AppIconChoice): string {
  return choice === "classic" ? "/favicon.svg" : `/icons/app/${choice}.svg`;
}

let shownIcon: AppIconChoice | null = null;

function showIcon(choice: AppIconChoice): void {
  if (shownIcon === choice || typeof document === "undefined") {
    return;
  }
  shownIcon = choice;
  for (const link of document.querySelectorAll<HTMLLinkElement>('link[rel="icon"]')) {
    link.type = "image/svg+xml";
    link.removeAttribute("sizes");
    link.href = iconHref(choice);
  }
  if ("__TAURI_INTERNALS__" in window) {
    void import("./desktopIcon").then((desktop) => desktop.showDesktopIcon(choice));
  }
}

export function adoptIdentityPrefs(icon: unknown, typing: unknown): void {
  const nextIcon = pick(icon, APP_ICONS, "classic");
  const nextTyping = pick(typing, TYPING_STYLES, "dots");
  writeOwn(ICON_KEY, nextIcon);
  writeOwn(TYPING_KEY, nextTyping);
  appIcon.set(nextIcon);
  typingStyle.set(nextTyping);
  if (nextIcon !== "classic" || shownIcon !== null) {
    showIcon(nextIcon);
  }
}

export function restoreIdentityPrefs(): void {
  adoptIdentityPrefs(readOwn(ICON_KEY), readOwn(TYPING_KEY));
}
