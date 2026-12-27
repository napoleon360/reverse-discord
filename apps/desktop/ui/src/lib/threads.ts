import { get, writable } from "svelte/store";
import { addReaction, idSegment, removeReaction, request } from "./api";
import { listAttachments, listReactionUsers } from "./apiExtra";
import type { Attachment, Id, Message, ReactionSummary, SendOptions, ThreadInfo } from "./api";
import { dated } from "./linkAge";
import { onDispatch, threadPanel } from "./panels";
import { sortThreads } from "./socialView";
import { displayName } from "./format";
import { app, celebrateSuperReaction, explainSuperRefusal, findUser, readReactions, run } from "./store";
import { holdsReaction, withReactionKind } from "./superReactions";

export type ThreadState = {
  channelId: Id | null;
  thread: ThreadInfo | null;
  messages: Message[];
  list: ThreadInfo[];
  loading: boolean;
};

const EMPTY: ThreadState = { channelId: null, thread: null, messages: [], list: [], loading: false };

export const threadState = writable<ThreadState>(EMPTY);

let epoch = 0;

function withThread(list: readonly ThreadInfo[], thread: ThreadInfo): ThreadInfo[] {
  return sortThreads([...list.filter((entry) => entry.id !== thread.id), thread]);
}

function withDates(message: Message): Message {
  message.attachments?.forEach(dated);
  return message;
}

function asMessage(payload: Record<string, unknown>): Message {
  return withDates({
    edited: false,
    reply_to: null,
    reactions: [],
    ...(payload as Partial<Message>),
  } as Message);
}

export function withThreadReaction(
  reactions: readonly ReactionSummary[] | undefined,
  emoji: string,
  added: boolean,
  mine: boolean,
  burst = false,
): ReactionSummary[] {
  return withReactionKind(reactions, emoji, burst, added, mine);
}

function patchThreadMessage(messageId: Id, change: (message: Message) => Message): void {
  threadState.update((current) =>
    current.messages.some((entry) => entry.id === messageId)
      ? {
          ...current,
          messages: current.messages.map((entry) => (entry.id === messageId ? change(entry) : entry)),
        }
      : current,
  );
}

function receive(event: string, payload: Record<string, unknown>): void {
  const state = get(threadState);
  if (state.channelId === null) {
    return;
  }
  if (event === "THREAD_CREATE" || event === "THREAD_UPDATE") {
    const thread = payload as ThreadInfo;
    if (thread.parent_channel_id !== state.channelId) {
      return;
    }
    threadState.update((current) => ({
      ...current,
      list: withThread(current.list, thread),
      thread: current.thread?.id === thread.id ? thread : current.thread,
    }));
  } else if (event === "MESSAGE_CREATE") {
    if (state.thread === null || payload.thread_id !== state.thread.id) {
      return;
    }
    const message = asMessage(payload);
    threadState.update((current) =>
      current.messages.some((entry) => entry.id === message.id)
        ? current
        : { ...current, messages: [...current.messages, message] },
    );
  } else if (event === "MESSAGE_UPDATE") {
    threadState.update((current) => ({
      ...current,
      messages: current.messages.map((entry) =>
        entry.id === payload.id
          ? {
              ...entry,
              content: typeof payload.content === "string" ? payload.content : entry.content,
              edited: payload.edited !== false,
              embeds: Array.isArray(payload.embeds) ? (payload.embeds as Message["embeds"]) : entry.embeds,
            }
          : entry,
      ),
    }));
  } else if (event === "REACTION_ADD" || event === "REACTION_REMOVE") {
    const messageId = typeof payload.message_id === "string" ? payload.message_id : null;
    const emoji = typeof payload.emoji === "string" ? payload.emoji : null;
    if (messageId === null || emoji === null) {
      return;
    }
    const mine = payload.user_id === get(app).user?.id;
    const burst = payload.burst === true;
    if (event === "REACTION_ADD" && burst && get(threadState).messages.some((entry) => entry.id === messageId)) {
      celebrateSuperReaction(messageId, emoji, mine);
    }
    patchThreadMessage(messageId, (message) => ({
      ...message,
      reactions: withThreadReaction(message.reactions, emoji, event === "REACTION_ADD", mine, burst),
    }));
  } else if (event === "MESSAGE_DELETE" || event === "MESSAGE_DELETE_BULK") {
    const gone = Array.isArray(payload.ids) ? payload.ids : [payload.id];
    threadState.update((current) => ({
      ...current,
      messages: current.messages.filter((entry) => !gone.includes(entry.id)),
    }));
  } else if (event === "CHANNEL_DELETE" && payload.id === state.channelId) {
    closeThreads();
  }
}

onDispatch(receive);

export async function showThreads(channelId: Id, threadId: Id | null): Promise<void> {
  epoch += 1;
  const current = epoch;
  threadState.update((state) => ({
    channelId,
    thread: null,
    messages: [],
    list: state.channelId === channelId ? state.list : [],
    loading: true,
  }));
  const channel = idSegment(channelId);
  const [list, thread, messages] = await Promise.all([
    run(() => request<ThreadInfo[]>("GET", `/channels/${channel}/threads`)),
    threadId === null
      ? Promise.resolve(null)
      : run(() => request<ThreadInfo>("GET", `/threads/${idSegment(threadId)}`)),
    threadId === null
      ? Promise.resolve(null)
      : run(() => request<Message[]>("GET", `/threads/${idSegment(threadId)}/messages?limit=100`)),
  ]);
  if (current !== epoch) {
    return;
  }
  threadState.set({
    channelId,
    thread: thread ?? null,
    messages: (messages ?? []).map(withDates),
    list: sortThreads(list ?? []),
    loading: false,
  });
}

export function closeThreads(): void {
  epoch += 1;
  threadState.set(EMPTY);
  threadPanel.set(null);
}

export async function createThread(channelId: Id, starterId: Id, name: string): Promise<boolean> {
  const created = await run(() =>
    request<ThreadInfo>(
      "POST",
      `/channels/${idSegment(channelId)}/messages/${idSegment(starterId)}/threads`,
      { name: name.trim() },
    ),
  );
  if (created === undefined) {
    return false;
  }
  threadPanel.set({ channelId, threadId: created.id, starterId: null });
  return true;
}

export async function sendThreadMessage(
  threadId: Id,
  content: string,
  attachmentIds: readonly Id[] = [],
  options: SendOptions = {},
): Promise<boolean> {
  const body: Record<string, unknown> = { content };
  if (attachmentIds.length > 0) {
    body.attachment_ids = attachmentIds;
  }
  if (options.silent === true) {
    body.silent = true;
  }
  const sent = await run(() => request<Message>("POST", `/threads/${idSegment(threadId)}/messages`, body));
  if (sent === undefined) {
    return false;
  }
  threadState.update((state) =>
    state.thread?.id !== threadId || state.messages.some((entry) => entry.id === sent.id)
      ? state
      : { ...state, messages: [...state.messages, withDates(sent)] },
  );
  return true;
}

export async function updateThread(
  threadId: Id,
  patch: { name?: string; archived?: boolean },
): Promise<boolean> {
  const updated = await run(() =>
    request<ThreadInfo>("PATCH", `/threads/${idSegment(threadId)}`, patch),
  );
  if (updated === undefined) {
    return false;
  }
  threadState.update((state) => ({
    ...state,
    list: withThread(state.list, updated),
    thread: state.thread?.id === updated.id ? updated : state.thread,
  }));
  return true;
}

export async function toggleThreadReaction(message: Message, emoji: string, burst = false): Promise<void> {
  const active = holdsReaction(message.reactions, emoji, burst);
  const guildId = get(app).activeGuildId;
  const reactions = await run(async () => {
    try {
      return readReactions(
        active
          ? await removeReaction(message.channel_id, message.id, emoji, burst)
          : await addReaction(message.channel_id, message.id, emoji, burst),
      );
    } catch (failure) {
      if (explainSuperRefusal(failure, guildId)) {
        return undefined;
      }
      throw failure;
    }
  });
  if (reactions !== undefined) {
    patchThreadMessage(message.id, (entry) => ({ ...entry, reactions }));
  }
}

export async function threadReactors(
  message: Message,
  emoji: string,
  burst = false,
): Promise<{ count: number; names: string[] } | null> {
  try {
    const listed = await listReactionUsers(message.channel_id, message.id, emoji, burst);
    const state = get(app);
    return {
      count: listed.count,
      names: listed.users.map((user) => displayName(findUser(state, user.id) ?? user, user.id)),
    };
  } catch {
    return null;
  }
}

export async function refreshThreadAttachments(message: Message): Promise<boolean> {
  try {
    const listed: Attachment[] = await listAttachments(message.channel_id, message.id);
    patchThreadMessage(message.id, (entry) => withDates({ ...entry, attachments: listed }));
    return true;
  } catch {
    return false;
  }
}

export async function deleteThreadMessage(message: Message): Promise<void> {
  await run(() =>
    request<void>(
      "DELETE",
      `/channels/${idSegment(message.channel_id)}/messages/${idSegment(message.id)}`,
    ),
  );
}
