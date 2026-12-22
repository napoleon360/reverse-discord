import { writable } from "svelte/store";
import type { BadgeSpec, PanelSpec, ToolbarSpec, UiNode } from "./uiTree";

export type Owned<T> = T & { pluginId: string; pluginName: string };

export type PluginCommand = { name: string; description: string; pluginId: string; pluginName: string };

export type PluginReply = {
  key: string;
  conversation: string;
  pluginId: string;
  pluginName: string;
  command: string;
  text: string | null;
  tree: UiNode[] | null;
  at: number;
};

export type Watch = "starting" | "running" | "waiting" | "unchecked" | "stopped";

export type Health = { watch: Watch; since: number; answeredAt: number | null; calls: number; refused: number; restarts: number };

export type JournalEntry = { at: number; method: string; outcome: "ok" | "refused" | "violation"; detail: string };

export const JOURNAL_MAX = 60;
export const REPLIES_MAX = 6;

export const toolbarButtons = writable<Owned<ToolbarSpec>[]>([]);
export const sidebarPanels = writable<Owned<PanelSpec>[]>([]);
export const statusBadges = writable<Owned<BadgeSpec>[]>([]);
export const pluginCommands = writable<PluginCommand[]>([]);
export const pluginReplies = writable<PluginReply[]>([]);
export const pluginHealth = writable<Record<string, Health>>({});
export const pluginJournal = writable<Record<string, JournalEntry[]>>({});

export function dismissReply(key: string): void {
  pluginReplies.update((list) => list.filter((reply) => reply.key !== key));
}

export type ActionSurface = "toolbar" | "panel" | "reply";

export type ActionSink = (pluginId: string, surface: ActionSurface, actionId: string, checked: boolean | null) => void;

let sink: ActionSink | null = null;

export function setActionSink(next: ActionSink | null): void {
  sink = next;
}

export function emitAction(pluginId: string, surface: ActionSurface, actionId: string, checked: boolean | null): void {
  sink?.(pluginId, surface, actionId, checked);
}
