import { get } from "svelte/store";
import * as api from "./apiAll";
import type { Id, PollTarget } from "./apiAll";
import { app, run, savedKey } from "./store";
import { setPoll } from "./sharedActions";

export type SavedPlace = { channelId: Id } | { dmId: Id };

export async function castVote(
  target: PollTarget,
  messageId: Id,
  answerIds: number[],
): Promise<boolean> {
  const poll = await run(() => api.votePoll(target, messageId, answerIds));
  if (poll === undefined) {
    return false;
  }
  setPoll(messageId, poll);
  return true;
}

export async function toggleSaved(
  place: SavedPlace,
  messageId: Id,
  attachmentId: Id | null,
): Promise<boolean> {
  const known = savedKey(get(app), messageId, attachmentId);
  if (known !== null) {
    const removed = await run(async () => {
      await api.removeBookmark(known.id);
      return true;
    });
    if (removed === true) {
      app.update((state) => ({
        ...state,
        bookmarkKeys: state.bookmarkKeys.filter((key) => key.id !== known.id),
      }));
    }
    return removed === true;
  }
  const saved = await run(() => api.saveBookmark(place, messageId, attachmentId));
  if (saved === undefined) {
    return false;
  }
  const key = { id: saved.id, message_id: saved.message_id, attachment_id: saved.attachment_id };
  app.update((state) => ({
    ...state,
    bookmarkKeys: [key, ...state.bookmarkKeys.filter((entry) => entry.id !== key.id)],
  }));
  return true;
}
