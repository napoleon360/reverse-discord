import { get } from "svelte/store";
import { getBaseUrl, idSegment, request } from "./api";
import type { Id, Message } from "./api";
import { closeLightbox } from "./lightbox";
import { chatOverlay } from "./chatOverlay";
import { threadPanel, topicsPanel } from "./panels";
import { gated } from "./safety";
import type { SafetySettings, SensitiveChoice } from "./safety";
import { describeSafety } from "./safetyTexts";
import { adoptSafety, app, openChannel, readAttachments, run, selectChannel } from "./store";

export type SafetyPatch = Partial<Pick<SafetySettings, "protected" | "age_confirmed">> & {
  sensitive_media?: SensitiveChoice;
};

export async function changeSafety(patch: SafetyPatch): Promise<string | null> {
  try {
    adoptSafety(await request<unknown>("PATCH", "/users/@me/safety", patch));
    return null;
  } catch (failure) {
    return describeSafety(failure);
  }
}

export function emptyGatedRoom(): void {
  threadPanel.set(null);
  topicsPanel.set(null);
  closeLightbox();
  app.update((state) => {
    const hits = state.search.hits.filter(
      (hit) => !gated(state.channels.find((entry) => entry.id === hit.message.channel_id), state.safety),
    );
    return {
      ...state,
      messages: [],
      pins: [],
      pinsOpen: false,
      replyTo: null,
      historyComplete: true,
      newerAvailable: false,
      search: { ...state.search, hits, total: Math.max(0, state.search.total - state.search.hits.length + hits.length) },
    };
  });
}

export async function enterRoom(channelId: Id): Promise<void> {
  const state = get(app);
  const channel = state.channels.find((entry) => entry.id === channelId);
  if (state.activeChannelId === channelId && channel !== undefined && !gated(channel, state.safety)) {
    await run(() => openChannel(channelId));
  }
}

export async function leaveRoom(): Promise<boolean> {
  const state = get(app);
  const calm = state.channels.find(
    (entry) => entry.kind === "text" && entry.nsfw !== true && entry.id !== state.activeChannelId,
  );
  if (calm === undefined) {
    return false;
  }
  await selectChannel(calm.id);
  return true;
}

export async function markSensitive(channelId: Id, messageId: Id, sensitive: boolean): Promise<boolean> {
  const outcome = await run(async () => {
    const path = `/channels/${idSegment(channelId)}/messages/${idSegment(messageId)}/sensitive`;
    const marked = await request<Message>("PUT", path, { sensitive });
    const attachments = readAttachments(marked.attachments);
    app.update((state) => ({
      ...state,
      messages: state.messages.map((message) => (message.id === messageId ? { ...message, attachments } : message)),
    }));
    return true;
  });
  return outcome === true;
}

export function leadsOutside(href: string, own: readonly string[]): boolean {
  try {
    const target = new URL(href);
    return (target.protocol === "https:" || target.protocol === "http:") && !own.includes(target.origin);
  } catch {
    return false;
  }
}

function ownOrigins(): string[] {
  const origins = [window.location.origin];
  try {
    origins.push(new URL(getBaseUrl()).origin);
  } catch {
    return origins;
  }
  return origins;
}

function warnBeforeLeaving(event: MouseEvent): void {
  if (get(app).safety?.protected !== true || (event.type === "auxclick" && event.button !== 1)) {
    return;
  }
  const anchor = event.target instanceof Element ? event.target.closest("a[href]") : null;
  if (!(anchor instanceof HTMLAnchorElement) || anchor.closest("[data-link-confirm]") !== null) {
    return;
  }
  if (!leadsOutside(anchor.href, ownOrigins())) {
    return;
  }
  event.preventDefault();
  event.stopImmediatePropagation();
  chatOverlay.set({ kind: "link", url: anchor.href, label: anchor.textContent?.trim() || anchor.href });
}

let guarding = false;

export function guardLinks(): void {
  if (guarding) {
    return;
  }
  guarding = true;
  document.addEventListener("click", warnBeforeLeaving, true);
  document.addEventListener("auxclick", warnBeforeLeaving, true);
}
