import { get } from "svelte/store";
import { idSegment, isId, listDmMessages, listDms, request } from "./api";
import type { DmChannel, DmMessage, Id, MessageRequest } from "./api";
import { compareIds } from "./format";
import { app, ignores, loadReadStates, run, selectDm } from "./store";
import type { AppState } from "./store";

const PREVIEW_PAGE = 50;

export function openRequests(state: AppState): MessageRequest[] {
  return state.messageRequests.filter(
    ({ sender }) =>
      !ignores(state, sender.id) &&
      !state.relationships.some((entry) => entry.user.id === sender.id && entry.kind === "blocked"),
  );
}

function path(dmId: Id): string {
  return `/users/@me/message-requests/${idSegment(dmId)}`;
}

function forget(dmIds: readonly Id[]): void {
  app.update((state) => ({
    ...state,
    messageRequests: state.messageRequests.filter((entry) => !dmIds.includes(entry.dm_id)),
  }));
}

export function readRequest(value: unknown): MessageRequest | null {
  if (typeof value !== "object" || value === null) {
    return null;
  }
  const entry = value as MessageRequest;
  return isId(entry.dm_id) && isId(entry.last_message_id) && isId(entry.sender?.id) ? entry : null;
}

export async function refreshRequests(): Promise<void> {
  const messageRequests = await request<MessageRequest[]>("GET", "/users/@me/message-requests");
  app.update((state) => (state.token === null ? state : { ...state, messageRequests }));
}

export async function followRequest(payload: Record<string, unknown>): Promise<void> {
  const dmIds = Array.isArray(payload.dm_ids) ? payload.dm_ids.filter(isId) : [];
  const waiting = payload.status === "pending" ? readRequest(payload.request) : null;
  forget(dmIds);
  if (waiting !== null) {
    app.update((state) => ({ ...state, messageRequests: [waiting, ...state.messageRequests] }));
  }
  if (payload.status === "accepted") {
    const dms = await listDms();
    app.update((state) => (state.token === null ? state : { ...state, dms }));
    await loadReadStates();
  }
}

export async function previewRequest(dmId: Id): Promise<DmMessage[]> {
  const messages = await listDmMessages(dmId, {}, PREVIEW_PAGE);
  return [...messages].sort((left, right) => compareIds(left.id, right.id));
}

export async function acceptRequest(dmId: Id): Promise<boolean> {
  const channel = await run(() => request<DmChannel>("PUT", path(dmId)));
  if (channel === undefined) {
    await refreshRequests().catch(() => undefined);
    return false;
  }
  forget([dmId]);
  if (!get(app).dms.some((entry) => entry.id === channel.id)) {
    app.update((state) => ({ ...state, dms: [channel, ...state.dms] }));
  }
  await selectDm(channel.id);
  return true;
}

export async function dismissRequest(dmId: Id): Promise<boolean> {
  const outcome = await run(async () => {
    await request<unknown>("DELETE", path(dmId));
    return true;
  });
  if (outcome !== true) {
    await refreshRequests().catch(() => undefined);
    return false;
  }
  forget([dmId]);
  return true;
}
