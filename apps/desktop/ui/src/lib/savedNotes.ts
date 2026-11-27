import { get } from "svelte/store";
import { request } from "./api";
import type { DmChannel, DmMessage, Message } from "./api";
import { app, run, selectDm } from "./store";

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

export async function forwardToSavedNotes(message: Message | DmMessage): Promise<boolean> {
  const notes = await ensureSavedNotes();
  if (notes === null) {
    return false;
  }
  const kit = await import("./chatActions");
  const place = "dm_id" in message ? { dmId: message.dm_id } : { channelId: message.channel_id };
  const failed = await kit.forwardMessage(place, message, {
    kind: "dm",
    channel_id: notes.id,
    name: "Messages enregistrés",
    saved_notes: true,
    attach: true,
  });
  if (failed !== null) {
    app.update((state) => ({ ...state, error: failed }));
    return false;
  }
  return true;
}
