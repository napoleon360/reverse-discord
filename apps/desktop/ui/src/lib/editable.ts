import type { Id } from "./api";

export type Editable = {
  author_id: Id;
  content: string;
  attachments?: readonly unknown[];
  stickers?: readonly unknown[];
  forwarded?: unknown;
  app?: unknown;
  encrypted?: unknown;
  system_notice_kind?: unknown;
};

export function editable(message: Editable, selfId: Id): boolean {
  if (message.author_id !== selfId) {
    return false;
  }
  if (message.forwarded || message.app || message.encrypted || message.system_notice_kind) {
    return false;
  }
  return message.content.trim() !== "" || (message.attachments?.length ?? 0) > 0;
}

export function lastEditable<T extends Editable>(messages: readonly T[], selfId: Id): T | null {
  for (let index = messages.length - 1; index >= 0; index -= 1) {
    if (editable(messages[index], selfId)) {
      return messages[index];
    }
  }
  return null;
}
