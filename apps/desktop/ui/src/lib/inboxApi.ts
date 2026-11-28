import { idSegment, request } from "./api";
import type { Id, ReadState } from "./api";
import { compareIds } from "./format";
import { app } from "./store";

export type InboxUnread = ReadState & { kind: "channel" | "dm"; muted?: boolean };

export type UnreadPage = { entries: InboxUnread[]; total: number };

export type InboxAckBody = { channel_ids?: Id[]; dm_ids?: Id[]; all?: boolean };

export function loadUnread(guildId: Id | null = null): Promise<UnreadPage> {
  const query = guildId === null ? "" : `?guild_id=${idSegment(guildId)}`;
  return request<UnreadPage>("GET", `/users/@me/inbox/unread${query}`);
}

export function settleLocally(ids: ReadonlySet<Id>): void {
  if (ids.size === 0) {
    return;
  }
  app.update((state) => {
    const readStates = { ...state.readStates };
    for (const id of ids) {
      const mark = readStates[id];
      if (mark === undefined) {
        continue;
      }
      const last = mark.lastMessageId;
      const caughtUp = last !== null && (mark.lastReadId === null || compareIds(last, mark.lastReadId) > 0);
      readStates[id] = { ...mark, lastReadId: caughtUp ? last : mark.lastReadId, mentionCount: 0, unreadCount: 0 };
    }
    return {
      ...state,
      readStates,
      unreadMarkerId:
        state.activeChannelId !== null && ids.has(state.activeChannelId) ? null : state.unreadMarkerId,
      manualUnreadId:
        state.activeChannelId !== null && ids.has(state.activeChannelId) ? null : state.manualUnreadId,
      dmUnreadMarkerId: state.activeDmId !== null && ids.has(state.activeDmId) ? null : state.dmUnreadMarkerId,
    };
  });
}

export async function acknowledgeInbox(body: InboxAckBody): Promise<number> {
  const answer = await request<{ read_states: ReadState[] }>("POST", "/users/@me/inbox/ack", body);
  settleLocally(new Set(answer.read_states.map((entry) => entry.channel_id)));
  return answer.read_states.length;
}

export function closeDirectMessage(dmId: Id): Promise<unknown> {
  return request<unknown>("POST", `/dms/${idSegment(dmId)}/close`, {});
}
