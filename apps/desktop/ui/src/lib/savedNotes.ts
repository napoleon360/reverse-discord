import { get } from "svelte/store";
import { absoluteUrl, getBaseUrl, idSegment, request } from "./api";
import type { Attachment, DmChannel, DmMessage, Id, Message, VoiceNote } from "./api";
import { displayName } from "./format";
import { messageLink } from "./messageLinks";
import { forwardContent, planForward } from "./notesForward";
import { app, editableContent, findUser, run, selectDm, startUpload } from "./store";
import { pushToast } from "./toasts";

let ensuring: Promise<DmChannel | null> | null = null;

function knownNotes(): DmChannel | null {
  return get(app).dms.find((entry) => entry.saved_notes === true) ?? null;
}

async function createNotes(): Promise<DmChannel | null> {
  const channel = await run(() => request<DmChannel>("POST", "/users/@me/saved-channel", {}));
  if (channel === undefined) {
    return null;
  }
  const marked: DmChannel = { ...channel, saved_notes: true };
  app.update((state) => ({
    ...state,
    dms: state.dms.some((entry) => entry.id === marked.id) ? state.dms : [marked, ...state.dms],
  }));
  return knownNotes() ?? marked;
}

export async function ensureSavedNotes(): Promise<DmChannel | null> {
  const known = knownNotes();
  if (known !== null) {
    return known;
  }
  ensuring ??= createNotes().finally(() => {
    ensuring = null;
  });
  return ensuring;
}

export async function openSavedNotes(): Promise<void> {
  const channel = await ensureSavedNotes();
  if (channel !== null) {
    await selectDm(channel.id);
  }
}

function voiceOf(attachment: Attachment): VoiceNote | null {
  return attachment.duration_ms && attachment.waveform
    ? { durationMs: attachment.duration_ms, waveform: attachment.waveform }
    : null;
}

async function copyAttachment(attachment: Attachment, dmId: Id): Promise<Id | null> {
  const url = absoluteUrl(attachment.url);
  if (url === null) {
    return null;
  }
  try {
    const response = await fetch(url, { credentials: "omit" });
    if (!response.ok) {
      return null;
    }
    const blob = await response.blob();
    const file = new File([blob], attachment.filename, {
      type: attachment.content_type ?? blob.type,
    });
    const outcome = await startUpload(
      { dmId },
      file,
      () => undefined,
      voiceOf(attachment),
      attachment.spoiler === true,
    ).done;
    return outcome.attachment?.id ?? null;
  } catch {
    return null;
  }
}

function origin(message: Message | DmMessage): { place: string; link: string } {
  const state = get(app);
  if ("dm_id" in message) {
    const channel = state.dms.find((entry) => entry.id === message.dm_id);
    const others = (channel?.recipients ?? []).filter((user) => user.id !== state.user?.id);
    const named =
      channel?.is_group && channel.name ? channel.name : others.map((user) => displayName(user)).join(", ");
    return {
      place: named === "" ? "message privé" : `message privé avec ${named}`,
      link: messageLink(getBaseUrl(), null, message.dm_id, message.id),
    };
  }
  const channel = state.channels.find((entry) => entry.id === message.channel_id);
  const guild = state.guilds.find((entry) => entry.id === channel?.guild_id);
  const place = channel === undefined ? "" : `#${channel.name}${guild === undefined ? "" : ` (${guild.name})`}`;
  return {
    place,
    link: messageLink(getBaseUrl(), channel?.guild_id ?? null, message.channel_id, message.id),
  };
}

export async function forwardToSavedNotes(message: Message | DmMessage): Promise<boolean> {
  const notes = await ensureSavedNotes();
  if (notes === null) {
    return false;
  }
  const state = get(app);
  const plan = planForward(message.attachments ?? []);
  const attachmentIds: Id[] = [];
  const skipped = plan.skipped.map((file) => file.filename);
  for (const attachment of plan.copy) {
    const copied = await copyAttachment(attachment, notes.id);
    if (copied === null) {
      skipped.push(attachment.filename);
    } else {
      attachmentIds.push(copied);
    }
  }
  const where = origin(message);
  const content = forwardContent(
    {
      author: displayName(findUser(state, message.author_id), message.author_id),
      place: where.place,
      link: where.link,
      content: editableContent(state, message),
    },
    skipped,
  );
  const sent = await run(() =>
    request<DmMessage>("POST", `/dms/${idSegment(notes.id)}/messages`, {
      content,
      attachment_ids: attachmentIds,
    }),
  );
  if (sent === undefined) {
    return false;
  }
  pushToast({
    title: "Transféré vers Messages enregistrés",
    body:
      skipped.length === 0
        ? "Le message est rangé dans votre bloc-notes privé."
        : `Rangé dans votre bloc-notes ; ${skipped.length} fichier${skipped.length > 1 ? "s" : ""} non copié${skipped.length > 1 ? "s" : ""}.`,
    tone: "info",
    action: { label: "Ouvrir", testid: "toast-open-notes", run: () => void selectDm(notes.id) },
  });
  return true;
}
