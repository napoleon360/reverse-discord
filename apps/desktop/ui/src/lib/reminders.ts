import { idSegment, request } from "./api";
import type { DmMessage, Id, Message, Reminder } from "./api";
import type { ReminderTarget } from "./panels";
import { reminderPresets } from "./reminderTimes";
import type { ReminderPresetKey } from "./reminderTimes";
import { adoptReminder, forgetReminder, run } from "./store";

export type MentionReason = "user" | "role" | "everyone" | "close_friend";

export type InboxMention = { reason: MentionReason; close_friend?: boolean } & (
  | { kind: "channel"; guild_id: Id; message: Message }
  | { kind: "dm"; message: DmMessage }
);

export type MentionsPage = { mentions: InboxMention[]; next_before?: Id };

export const MENTIONS_PAGE = 25;

function reminderBody(target: ReminderTarget, remindAt: number, note: string | null): Record<string, unknown> {
  const place =
    target.kind === "channel"
      ? { channel_id: idSegment(target.channelId) }
      : { dm_id: idSegment(target.dmId) };
  const trimmed = note?.trim() ?? "";
  return {
    ...place,
    message_id: idSegment(target.messageId),
    remind_at: remindAt,
    ...(trimmed === "" ? {} : { note: trimmed }),
  };
}

export async function createReminder(
  target: ReminderTarget,
  remindAt: number,
  note: string | null = null,
): Promise<Reminder> {
  const created = await request<Reminder>(
    "POST",
    "/users/@me/reminders",
    reminderBody(target, remindAt, note),
  );
  adoptReminder(created);
  return created;
}

export async function remindLater(target: ReminderTarget, preset: ReminderPresetKey): Promise<boolean> {
  const chosen = reminderPresets(Date.now()).find((entry) => entry.key === preset);
  if (chosen === undefined) {
    return false;
  }
  return (await run(() => createReminder(target, chosen.at))) !== undefined;
}

export async function deleteReminder(reminderId: Id): Promise<boolean> {
  const done = await run(() =>
    request<void>("DELETE", `/users/@me/reminders/${idSegment(reminderId)}`),
  );
  if (done === undefined) {
    return false;
  }
  forgetReminder(reminderId);
  return true;
}

export function listMentions(before: Id | null, guildId: Id | null = null): Promise<MentionsPage> {
  const query = new URLSearchParams({ limit: String(MENTIONS_PAGE) });
  if (before !== null) {
    query.set("before", idSegment(before));
  }
  if (guildId !== null) {
    query.set("guild_id", idSegment(guildId));
  }
  return request<MentionsPage>("GET", `/users/@me/mentions?${query.toString()}`);
}

export function listRecent(kind: "channel" | "dm", conversationId: Id): Promise<Array<Message | DmMessage>> {
  const base = kind === "channel" ? "/channels" : "/dms";
  return request<Array<Message | DmMessage>>("GET", `${base}/${idSegment(conversationId)}/messages?limit=3`);
}
