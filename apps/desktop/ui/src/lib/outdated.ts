import { writable } from "svelte/store";
import { DESKTOP } from "./platform";

const ENTRY = /<script[^>]+type="module"[^>]+src="([^"]+)"/;

export const outdated = writable(false);

let looking: Promise<void> | null = null;

export function entryOf(page: string): string | null {
  return ENTRY.exec(page)?.[1] ?? null;
}

async function compareWithServer(): Promise<void> {
  const loaded = document.querySelector('script[type="module"][src]')?.getAttribute("src") ?? null;
  const answer = await fetch("/index.html", { cache: "no-store" });
  const served = answer.ok ? entryOf(await answer.text()) : null;
  if (loaded !== null && served !== null && served !== loaded) {
    outdated.set(true);
  }
}

export function lookForNewVersion(): void {
  if (DESKTOP || looking !== null) {
    return;
  }
  looking = compareWithServer()
    .catch(() => undefined)
    .finally(() => (looking = null));
}
