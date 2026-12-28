import { writable } from "svelte/store";
import type { Id } from "./api";

export type ThreadView = { channelId: Id; threadId: Id | null; starterId: Id | null };

export type EventsView = { guildId: Id; create: boolean };

type Listener = (event: string, payload: Record<string, unknown>) => void;

const listeners = new Set<Listener>();

export const threadPanel = writable<ThreadView | null>(null);

export const eventsModal = writable<EventsView | null>(null);

export const groupModal = writable<Id | null>(null);

export type ScreenPickerMode = "native" | "web";

export const screenPicker = writable<ScreenPickerMode | null>(null);

export const eventCounts = writable<Record<Id, number>>({});

export type ReminderTarget =
  | { kind: "channel"; guildId: Id | null; channelId: Id; messageId: Id }
  | { kind: "dm"; dmId: Id; messageId: Id };

export const reminderModal = writable<ReminderTarget | null>(null);

export type InboxTab = "unread" | "mentions" | "saved";

export const inboxPanel = writable<InboxTab | null>(null);

export type ExportTarget =
  | { kind: "channel"; guildId: Id; channelId: Id }
  | { kind: "thread"; guildId: Id; channelId: Id; threadId: Id }
  | { kind: "dm"; dmId: Id };

export const exportModal = writable<ExportTarget | null>(null);

export type BoardTarget = { channelId: Id; dmId: Id | null; guildId: Id | null; title: string };

export const whiteboardPanel = writable<BoardTarget | null>(null);

export type VoiceToolsView =
  | { kind: "debug" }
  | { kind: "moderator"; guildId: Id; userId: Id }
  | { kind: "verify"; userId: Id }
  | { kind: "nick"; guildId: Id; userId: Id };

export const voiceTools = writable<VoiceToolsView | null>(null);

export type OnboardingView = { guildId: Id; mode: "welcome" | "browse" };

export const onboardingPanel = writable<OnboardingView | null>(null);

export type TopicsView = { channelId: Id; after: Id | null };

export const topicsPanel = writable<TopicsView | null>(null);

export const chatStacked = writable(false);

export const covered = writable(false);

export const inactiveGroupsOpen = writable(false);

export type ToastAction = { label: string; testid: string; run: () => void };

export type Toast = {
  id: number;
  title: string;
  body: string;
  tone: "info" | "event" | "warning";
  action: ToastAction | null;
  other?: ToastAction;
  plugin?: { name: string; id: string };
};

export const toasts = writable<Toast[]>([]);

export function toggleInbox(tab: InboxTab = "unread"): void {
  inboxPanel.update((open) => (open === null ? tab : null));
}

export function onDispatch(listener: Listener): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

export function relayDispatch(event: string, payload: Record<string, unknown>): void {
  for (const listener of listeners) {
    listener(event, payload);
  }
}

export function closePanels(): void {
  threadPanel.set(null);
  eventsModal.set(null);
  groupModal.set(null);
  reminderModal.set(null);
  inboxPanel.set(null);
  exportModal.set(null);
  topicsPanel.set(null);
  toasts.set([]);
}
