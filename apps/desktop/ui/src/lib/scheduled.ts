import { get } from "svelte/store";
import { idSegment, request } from "./api";
import type { Id, SendOptions } from "./api";
import { dmMentionDirectory } from "./deferredActions";
import { displayName } from "./format";
import { attempt } from "./lateActions";
import { plainExcerpt, readableText, tokenizeMentions } from "./markdown";
import type { MentionDirectory, TokenLabels } from "./markdown";
import { withEmojiTokens } from "./messageActions";
import { onDispatch } from "./panels";
import { failureLabel } from "./scheduleTimes";
import { ordered, scheduledLoad, scheduledMessages, waiting } from "./scheduledState";
import { stripSilentPrefix } from "./signature";
import type { ScheduledMessage } from "./scheduledState";
import { app, dmTitle, findUser, mentionDirectory } from "./store";
import type { AppState } from "./store";
import { pushToast } from "./toasts";

export type SchedulePlace = "channel" | "dm";

export const SCHEDULE_REFUSALS: Partial<Record<number, string>> = {
  40134: "Vous avez atteint le nombre maximal de messages programmés en attente : envoyez ou annulez-en un avant d'en programmer un autre.",
  40135: "Choisissez un moment entre une minute et 30 jours à partir de maintenant.",
  40136: "Un message ne peut pas être programmé dans une conversation secrète.",
  40137: "Ce message programmé est déjà envoyé, annulé ou en cours d'envoi.",
};

const USER_TOKENS = /<@(\d{1,20})>/g;

let listening = false;
let loadedFor: Id | null = null;
let epoch = 0;

function labels(state: AppState): TokenLabels {
  return {
    user: (id) => findUser(state, id)?.username ?? null,
    role: (id) => state.roles.find((role) => role.id === id)?.name ?? null,
    channel: (id) =>
      (state.channels.find((channel) => channel.id === id) ?? state.channelIndex.find((channel) => channel.id === id))?.name ??
      null,
  };
}

export function scheduledText(state: AppState, entry: ScheduledMessage): string {
  return readableText(entry.content, labels(state));
}

export function scheduledExcerpt(state: AppState, entry: ScheduledMessage, limit = 140): string {
  const excerpt = plainExcerpt(entry.content, limit, labels(state));
  const files = entry.attachments ?? [];
  if (files.length === 0) {
    return excerpt;
  }
  const attached = files.length === 1 ? `📎 ${files[0].filename}` : `📎 ${files.length} fichiers`;
  return excerpt === "" ? attached : `${excerpt} · ${attached}`;
}

export function scheduledPlace(state: AppState, entry: ScheduledMessage): string {
  if (entry.dm_id !== undefined) {
    const dm = state.dms.find((channel) => channel.id === entry.dm_id);
    return dm === undefined ? "Message privé" : dmTitle(state, dm);
  }
  const channel =
    state.channels.find((item) => item.id === entry.channel_id) ??
    state.channelIndex.find((item) => item.id === entry.channel_id);
  const guild = state.guilds.find((item) => item.id === entry.guild_id);
  const name = channel === undefined ? "#salon" : `#${channel.name}`;
  return guild === undefined ? name : `${name} · ${guild.name}`;
}

function editDirectory(state: AppState, entry: ScheduledMessage): MentionDirectory {
  let base: MentionDirectory;
  if (entry.dm_id !== undefined) {
    const dm = state.dms.find((channel) => channel.id === entry.dm_id);
    base = {
      users: (dm?.recipients ?? []).map((user) => ({ id: user.id, username: user.username, label: displayName(user) })),
      roles: [],
      channels: [],
      everyone: dm?.is_group === true,
    };
  } else if (entry.guild_id !== undefined && entry.guild_id === state.activeGuildId) {
    base = mentionDirectory(state);
  } else {
    base = { users: [], roles: [], channels: [], everyone: false };
  }
  const known = new Set(base.users.map((user) => user.id));
  const kept = [...entry.content.matchAll(USER_TOKENS)].flatMap((match) => {
    const id = match[1];
    const user = known.has(id) ? null : findUser(state, id);
    if (user === null) {
      return [];
    }
    known.add(id);
    return [{ id, username: user.username, label: displayName(user) }];
  });
  return { ...base, users: [...base.users, ...kept] };
}

export function scheduledBody(state: AppState, entry: ScheduledMessage, text: string): string {
  return tokenizeMentions(withEmojiTokens(state, text.trim()), editDirectory(state, entry));
}

function warnFailure(entry: ScheduledMessage, open: () => void): void {
  pushToast({
    title: "Message programmé non envoyé",
    body: `${scheduledPlace(get(app), entry)} : ${failureLabel(entry.failure)}`,
    tone: "info",
    action: { label: "Voir", testid: "scheduled-failure-open", run: open },
  });
}

function readScheduled(payload: Record<string, unknown>): ScheduledMessage | null {
  if (typeof payload.id !== "string" || typeof payload.send_at !== "number" || typeof payload.status !== "string") {
    return null;
  }
  return payload as unknown as ScheduledMessage;
}

function adopt(entry: ScheduledMessage): void {
  scheduledMessages.update((list) => ordered([...list.filter((known) => known.id !== entry.id), entry]));
}

function forget(id: Id): void {
  scheduledMessages.update((list) => list.filter((known) => known.id !== id));
}

export async function refreshScheduled(): Promise<boolean> {
  epoch += 1;
  const current = epoch;
  scheduledLoad.set("loading");
  const outcome = await attempt(() => request<ScheduledMessage[]>("GET", "/scheduled-messages"));
  if (current !== epoch) {
    return outcome.ok;
  }
  if (outcome.ok) {
    scheduledMessages.set(ordered(outcome.value));
  }
  scheduledLoad.set(outcome.ok ? "ready" : "error");
  return outcome.ok;
}

export function bootScheduled(open: () => void): void {
  if (!listening) {
    listening = true;
    onDispatch((event, payload) => {
      if (event === "SCHEDULED_MESSAGE_CREATE" || event === "SCHEDULED_MESSAGE_UPDATE") {
        const entry = readScheduled(payload);
        if (entry === null) {
          return;
        }
        const before = get(scheduledMessages).find((known) => known.id === entry.id);
        adopt(entry);
        if (entry.status === "failed" && before?.status !== "failed") {
          warnFailure(entry, open);
        }
      } else if (event === "SCHEDULED_MESSAGE_DELETE" && typeof payload.id === "string") {
        forget(payload.id);
      } else if (event === "READY") {
        void refreshScheduled();
      }
    });
  }
  const userId = get(app).user?.id ?? null;
  if (userId !== loadedFor || get(scheduledLoad) === "idle") {
    loadedFor = userId;
    epoch += 1;
    scheduledMessages.set([]);
    if (userId !== null) {
      void refreshScheduled();
    }
  }
}

export async function scheduleDraft(
  place: SchedulePlace,
  content: string,
  attachmentIds: Id[],
  options: SendOptions,
  sendAt: number,
): Promise<boolean | string> {
  const state = get(app);
  const placeId = place === "channel" ? state.activeChannelId : state.activeDmId;
  if (placeId === null) {
    return "Ouvrez un salon ou une conversation pour programmer un message.";
  }
  const flagged = stripSilentPrefix(content.trim());
  const body = tokenizeMentions(
    flagged.text,
    place === "channel" ? mentionDirectory(state) : dmMentionDirectory(state),
  );
  if (body === "" && attachmentIds.length === 0) {
    return "Écrivez un message ou joignez un fichier avant de programmer l'envoi.";
  }
  const replyId =
    place === "channel"
      ? state.replyTo !== null && state.replyTo.channel_id === placeId
        ? state.replyTo.id
        : null
      : state.dmReplyTo !== null && state.dmReplyTo.dm_id === placeId
        ? state.dmReplyTo.id
        : null;
  const outcome = await attempt(
    () =>
      request<ScheduledMessage>("POST", "/scheduled-messages", {
        ...(place === "channel" ? { channel_id: placeId } : { dm_id: placeId }),
        content: body,
        attachment_ids: attachmentIds,
        silent: options.silent === true || flagged.silent,
        send_at: sendAt,
        ...(replyId === null ? {} : { reply_to: replyId, mention_replied_user: state.replyPing }),
      }),
    SCHEDULE_REFUSALS,
  );
  if (!outcome.ok) {
    return outcome.error;
  }
  adopt(outcome.value);
  if (replyId !== null) {
    app.update((current) =>
      place === "channel" ? { ...current, replyTo: null } : { ...current, dmReplyTo: null },
    );
  }
  return true;
}

async function change(
  task: () => Promise<ScheduledMessage>,
): Promise<string | null> {
  const outcome = await attempt(task, SCHEDULE_REFUSALS);
  if (!outcome.ok) {
    return outcome.error;
  }
  adopt(outcome.value);
  return null;
}

function path(id: Id): string {
  return `/scheduled-messages/${idSegment(id)}`;
}

export function reviseScheduled(
  id: Id,
  patch: { content?: string; send_at?: number; silent?: boolean },
): Promise<string | null> {
  return change(() => request<ScheduledMessage>("PATCH", path(id), patch));
}

export function sendScheduledNow(id: Id): Promise<string | null> {
  return change(() => request<ScheduledMessage>("POST", `${path(id)}/send`, {}));
}

export async function dropScheduled(entry: ScheduledMessage): Promise<string | null> {
  if (waiting(entry)) {
    return change(() => request<ScheduledMessage>("DELETE", path(entry.id)));
  }
  const outcome = await attempt(() => request<unknown>("DELETE", path(entry.id)), SCHEDULE_REFUSALS);
  if (!outcome.ok) {
    return outcome.error;
  }
  forget(entry.id);
  return null;
}
