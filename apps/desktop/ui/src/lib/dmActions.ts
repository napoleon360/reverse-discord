import { get } from "svelte/store";
import { withoutEphemerals } from "./ephemerals";
import * as api from "./apiAll";
import type { DmChannel, DmMessage, Id, Relationship } from "./apiAll";
import { friendRequestFailure } from "./friendErrors";
import { stripSilentPrefix } from "./signature";
import { tokenizeMentions } from "./markdown";
import type { OutboxTarget } from "./outbox";
import { HISTORY_PAGE, SESSION_EXPIRED, app, behindPresent, claimAck, conversationAnchor, describe, dmWindow, embedsOf, explainWithNotice, flushOutbox, isUnread, loadDmPins, markRead, openDm, outboxOwner, outboxPending, patchDmMessage, queueMessage, readAttachments, requestAck, retryOutboxSoon, run, sessionExpired, showDirectMessage, text, upsertRelationship } from "./store";
import { describeReactors, findDmMessage, withEmojiTokens } from "./messageActions";
import { dmMentionDirectory } from "./deferredActions";
import type { AppState, Attempt, Reactors } from "./store";

export function dmUnreadCount(state: AppState, dmId: Id): number {
  return state.readStates[dmId]?.unreadCount ?? 0;
}

export function dismissCallNotice(): void {
  app.update((state) => ({ ...state, callNotice: null }));
}

export async function sendFriendRequest(username: string): Promise<Attempt<Relationship>> {
  const name = username.trim();
  if (name === "") {
    return { ok: false, error: "Saisissez un nom d'utilisateur." };
  }
  let relation: Relationship;
  try {
    relation = await api.requestFriendByName(name);
  } catch (failure) {
    if (sessionExpired(failure)) {
      return { ok: false, error: SESSION_EXPIRED };
    }
    return {
      ok: false,
      error:
        failure instanceof api.ApiError
          ? friendRequestFailure(failure.status, failure.code, failure.message)
          : describe(failure),
    };
  }
  app.update((state) => ({
    ...state,
    error: null,
    relationships: upsertRelationship(state.relationships, relation.user, relation.kind),
  }));
  return { ok: true, value: relation };
}

export async function createGroupDm(userIds: Id[], name: string): Promise<boolean> {
  if (userIds.length < 2) {
    return false;
  }
  const outcome = await run(async () => {
    const channel = await api.openDm(userIds, name.trim() === "" ? null : name.trim());
    await openDm(channel);
    return true;
  });
  return outcome === true;
}

export async function showDmChannel(channel: DmChannel): Promise<boolean> {
  return (await run(async () => {
    await openDm(channel);
    return true;
  })) === true;
}

export function adoptDirectMessage(message: DmMessage): void {
  showDirectMessage(message.dm_id, message.reply_to ?? null, message);
}

export async function postDirectMessage(
  content: string,
  attachmentIds: Id[] = [],
  options: api.SendOptions = {},
): Promise<boolean> {
  const state = get(app);
  const { activeDmId: dmId, dmReplyTo } = state;
  const flagged = stripSilentPrefix(content.trim());
  const text = flagged.text;
  const sending: api.SendOptions = {
    silent: options.silent === true || flagged.silent,
    ttlSecs: options.ttlSecs ?? null,
  };
  const body = tokenizeMentions(text, dmMentionDirectory(state));
  if (dmId === null || (body === "" && attachmentIds.length === 0) || secretDm(state, dmId)) {
    return false;
  }
  const replyId = dmReplyTo !== null && dmReplyTo.dm_id === dmId ? dmReplyTo.id : null;
  sending.ping = replyId !== null && state.replyPing;
  const target: OutboxTarget = { kind: "dm", id: dmId };
  const anchor = conversationAnchor(state, target);
  if (state.gatewayStatus !== "online" || outboxPending(state)) {
    const queued = queueMessage(target, body, text, replyId, attachmentIds, false, anchor, sending);
    if (queued && state.gatewayStatus === "online") {
      void flushOutbox();
    }
    return queued;
  }
  const owner = outboxOwner();
  let message: DmMessage;
  try {
    message = await api.sendDmMessage(dmId, body, replyId, attachmentIds, sending);
  } catch (failure) {
    if (failure instanceof api.UnreachableError) {
      const queued = queueMessage(target, body, text, replyId, attachmentIds, true, anchor, sending, owner);
      retryOutboxSoon();
      return queued;
    }
    if (failure instanceof api.ApiError && failure.status !== 401) {
      explainWithNotice("dm", dmId, failure);
    } else if (!sessionExpired(failure)) {
      app.update((current) => ({ ...current, error: describe(failure) }));
    }
    return false;
  }
  showDirectMessage(dmId, replyId, message);
  return true;
}

export async function reviseDirectMessage(messageId: Id, content: string): Promise<boolean> {
  const target = findDmMessage(get(app), messageId);
  const body = tokenizeMentions(
    withEmojiTokens(get(app), content.trim()),
    dmMentionDirectory(get(app)),
  );
  if (target === null || (body === "" && (target.attachments ?? []).length === 0) || secretDm(get(app), target.dm_id)) {
    return false;
  }
  const outcome = await run(async () => {
    const updated = await api.editDmMessage(target.dm_id, messageId, body);
    app.update((state) =>
      patchDmMessage(state, messageId, (message) => ({
        ...message,
        content: updated?.content ?? body,
        edited: true,
        mentions: updated?.mentions ?? message.mentions,
        mention_everyone: updated?.mention_everyone ?? message.mention_everyone,
        embeds: embedsOf(updated?.embeds),
      })),
    );
    return true;
  });
  return outcome === true;
}

export async function openDmPins(): Promise<void> {
  const dmId = get(app).activeDmId;
  if (dmId === null) {
    return;
  }
  app.update((state) => ({ ...state, dmPinsOpen: true, dmPins: [] }));
  await run(() => loadDmPins(dmId));
}

export function closeDmPins(): void {
  app.update((state) => ({ ...state, dmPinsOpen: false, dmPins: [] }));
}

export async function loadOlderDmMessages(): Promise<void> {
  const { activeDmId: dmId, dmMessages, dmHistoryComplete } = get(app);
  const oldest = withoutEphemerals(dmMessages)[0];
  if (dmId === null || dmHistoryComplete || oldest === undefined) {
    return;
  }
  await run(async () => {
    const older = await api.listDmMessages(dmId, { before: oldest.id }, HISTORY_PAGE);
    app.update((state) => {
      if (state.activeDmId !== dmId) {
        return state;
      }
      const kept = withoutEphemerals(state.dmMessages);
      const known = new Set(kept.map((message) => message.id));
      const fresh = older.filter((message) => !known.has(message.id));
      const complete = older.length < HISTORY_PAGE;
      return {
        ...state,
        dmMessages: dmWindow(state, dmId, [...fresh, ...kept], complete, state.dmNewerAvailable),
        dmHistoryComplete: complete,
      };
    });
  });
}

export async function loadNewerDmMessages(): Promise<void> {
  const { activeDmId: dmId, dmMessages, dmNewerAvailable } = get(app);
  const stored = withoutEphemerals(dmMessages);
  const newest = stored[stored.length - 1];
  if (dmId === null || !dmNewerAvailable || newest === undefined) {
    return;
  }
  await run(async () => {
    const newer = await api.listDmMessages(dmId, { after: newest.id }, HISTORY_PAGE);
    app.update((state) => {
      if (state.activeDmId !== dmId) {
        return state;
      }
      const kept = withoutEphemerals(state.dmMessages);
      const known = new Set(kept.map((message) => message.id));
      const merged = [...kept, ...newer.filter((message) => !known.has(message.id))];
      const last = merged[merged.length - 1]?.id;
      const behind =
        newer.length >= HISTORY_PAGE || (newer.length > 0 && behindPresent(state, dmId, last));
      return {
        ...state,
        dmMessages: dmWindow(state, dmId, merged, state.dmHistoryComplete, behind),
        dmNewerAvailable: behind,
      };
    });
  });
}

export function acknowledgeDm(): void {
  const { activeDmId: dmId, readStates, dmNewerAvailable, mode, dmManualUnreadId } = get(app);
  if (dmId === null || mode !== "home" || dmNewerAvailable || dmManualUnreadId !== null) {
    return;
  }
  const mark = readStates[dmId];
  if (mark === undefined || (mark.unreadCount === 0 && !isUnread(mark))) {
    return;
  }
  if (!claimAck("dm", dmId, mark)) {
    return;
  }
  app.update((state) => markRead(state, dmId));
  requestAck("dm", dmId);
}

export function notifyDmTyping(): void {
  const dmId = get(app).activeDmId;
  if (dmId !== null) {
    void api.sendDmTyping(dmId).catch(() => undefined);
  }
}

export async function refreshDmAttachments(messageId: Id): Promise<boolean> {
  const target = findDmMessage(get(app), messageId);
  if (target === null) {
    return false;
  }
  try {
    const listed = readAttachments(await api.listDmAttachments(target.dm_id, messageId));
    app.update((state) =>
      patchDmMessage(state, messageId, (message) => ({ ...message, attachments: listed })),
    );
    return true;
  } catch {
    return false;
  }
}

export async function fetchDmReactors(messageId: Id, emoji: string, burst = false): Promise<Reactors | null> {
  const target = findDmMessage(get(app), messageId);
  if (target === null) {
    return null;
  }
  try {
    return describeReactors(await api.listDmReactionUsers(target.dm_id, messageId, emoji, burst));
  } catch {
    return null;
  }
}

export function secretDm(state: AppState, dmId: Id): boolean {
  return state.dms.some((entry) => entry.id === dmId && entry.is_encrypted === true);
}
