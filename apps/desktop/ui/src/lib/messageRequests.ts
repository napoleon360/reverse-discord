import { get } from "svelte/store";
import { idSegment, isId, listDmMessages, listDms, listMessages, request } from "./api";
import type { DmChannel, DmMessage, Id, Message, MessageRequest } from "./api";
import { compareIds } from "./format";
import { app, ignores, loadReadStates, run, selectDm } from "./store";
import type { AppState } from "./store";

const PREVIEW_PAGE = 50;
const RECOUNT_PAGE = 100;
const RECOUNT_PAGES = 5;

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

type Counted = Pick<Message, "id" | "reactions">;

async function counted(shown: readonly Counted[], page: (before: Id | undefined) => Promise<Counted[]>): Promise<Map<Id, Counted["reactions"]>> {
  const found = new Map<Id, Counted["reactions"]>();
  const stored = shown.map((message) => message.id).filter(isId).sort(compareIds);
  let before: Id | undefined;
  for (let turn = 0; turn < RECOUNT_PAGES && stored.length > 0; turn += 1) {
    const read = (await page(before)).sort((left, right) => compareIds(left.id, right.id));
    read.forEach((message) => found.set(message.id, message.reactions));
    if (read.length < RECOUNT_PAGE || compareIds(read[0].id, stored[0]) <= 0) {
      break;
    }
    before = read[0].id;
  }
  return found;
}

function recounted<T extends Counted>(messages: T[], found: ReadonlyMap<Id, Counted["reactions"]>): T[] {
  return messages.map((message) => (found.has(message.id) ? { ...message, reactions: found.get(message.id) } : message));
}

async function recountReactions(): Promise<void> {
  const { activeChannelId, activeDmId, dmMessages, messages, mode } = get(app);
  if (mode === "home" && activeDmId !== null) {
    const found = await counted(dmMessages, (before) => listDmMessages(activeDmId, before === undefined ? {} : { before }, RECOUNT_PAGE));
    app.update((state) => (state.activeDmId === activeDmId ? { ...state, dmMessages: recounted(state.dmMessages, found) } : state));
  } else if (mode !== "home" && activeChannelId !== null) {
    const found = await counted(messages, (before) => listMessages(activeChannelId, before === undefined ? {} : { before }, RECOUNT_PAGE));
    app.update((state) => (state.activeChannelId === activeChannelId ? { ...state, messages: recounted(state.messages, found) } : state));
  }
}

export async function followIgnores(): Promise<void> {
  await Promise.all([refreshRequests(), recountReactions()]);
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
