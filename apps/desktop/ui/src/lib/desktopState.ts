import { writable } from "svelte/store";

export type ShortcutReport = { pushToTalk: string | null; toggleMute: string | null; toggleDeafen: string | null };

export const desktopShortcuts = writable<ShortcutReport>({ pushToTalk: null, toggleMute: null, toggleDeafen: null });
