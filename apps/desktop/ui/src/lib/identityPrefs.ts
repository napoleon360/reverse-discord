import { get, writable } from "svelte/store";

export type AppIconChoice = "classic" | "aurora" | "ember" | "forest" | "night" | "petal";
export type TypingStyle = "dots" | "wave" | "bar" | "keyboard";

export const APP_ICONS: readonly AppIconChoice[] = ["classic", "aurora", "ember", "forest", "night", "petal"];
export const TYPING_STYLES: readonly TypingStyle[] = ["dots", "wave", "bar", "keyboard"];

const ICON_KEY = "rcord.appIcon";
const TYPING_KEY = "rcord.typingIndicator";

function pick<T extends string>(raw: unknown, known: readonly T[], fallback: T): T {
  return known.find((entry) => entry === raw) ?? fallback;
}

function recalled(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

function kept(key: string, value: string): void {
  try {
    localStorage.setItem(key, value);
  } catch {
    return;
  }
}

export const appIcon = writable<AppIconChoice>(pick(recalled(ICON_KEY), APP_ICONS, "classic"));
export const typingStyle = writable<TypingStyle>(pick(recalled(TYPING_KEY), TYPING_STYLES, "dots"));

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

export function restoreIdentityPrefs(): void {
  const choice = get(appIcon);
  if (choice !== "classic") {
    showIcon(choice);
  }
}

export function adoptIdentityPrefs(icon: unknown, typing: unknown): void {
  const nextIcon = pick(icon, APP_ICONS, "classic");
  const nextTyping = pick(typing, TYPING_STYLES, "dots");
  kept(ICON_KEY, nextIcon);
  kept(TYPING_KEY, nextTyping);
  appIcon.set(nextIcon);
  typingStyle.set(nextTyping);
  if (nextIcon !== "classic" || shownIcon !== null) {
    showIcon(nextIcon);
  }
}
