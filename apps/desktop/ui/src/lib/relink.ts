import { listAttachments, listDmAttachments } from "./apiAll";
import type { Attachment, Id } from "./api";
import { readAttachments } from "./store";

type Linked = { id: Id; attachments?: Attachment[]; dm_id?: Id; channel_id?: Id };

export async function relink(message: Linked, place: (files: Attachment[]) => void): Promise<boolean> {
  try {
    const listed =
      message.dm_id === undefined
        ? await listAttachments(message.channel_id ?? "", message.id)
        : await listDmAttachments(message.dm_id, message.id);
    place(readAttachments(listed));
    return true;
  } catch {
    return false;
  }
}

export function relinked<M extends Linked>(message: M, id: Id, files: Attachment[]): M {
  return message.id === id ? { ...message, attachments: files } : message;
}
