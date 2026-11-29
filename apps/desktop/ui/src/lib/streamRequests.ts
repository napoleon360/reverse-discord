import { get } from "svelte/store";
import type { Id } from "./api";
import { displayName } from "./format";
import { screenPicker } from "./panels";
import { DESKTOP } from "./platform";
import { app, findUser, inLocalSet } from "./store";
import { pushToast } from "./toasts";

export const STREAM_REQUEST_TOAST_MS = 12_000;

export type StreamRequest = { id: Id; fromId: Id; fromName: string; channelId: Id };

function text(value: unknown): string | null {
  return typeof value === "string" && value !== "" ? value : null;
}

export function readStreamRequest(payload: Record<string, unknown>): StreamRequest | null {
  const from = typeof payload.from === "object" && payload.from !== null ? (payload.from as Record<string, unknown>) : null;
  const id = text(payload.id);
  const fromId = text(from?.id);
  const channelId = text(payload.channel_id);
  if (id === null || fromId === null || channelId === null) {
    return null;
  }
  const fromName = text(from?.display_name) ?? text(from?.username) ?? fromId;
  return { id, fromId, fromName, channelId };
}

export function receiveStreamRequest(payload: Record<string, unknown>): void {
  const request = readStreamRequest(payload);
  const state = get(app);
  if (
    request === null ||
    !state.voice.connected ||
    state.voice.channelId !== request.channelId ||
    state.screenSharing ||
    inLocalSet(state, "ignored", request.fromId)
  ) {
    return;
  }
  const known = findUser(state, request.fromId);
  const name = state.memberProfiles[request.fromId]?.nick ?? (known === null ? request.fromName : displayName(known, request.fromId));
  pushToast(
    {
      title: `${name} aimerait voir ton écran`,
      body: "Une simple invitation : partage ton écran seulement si tu le veux.",
      tone: "event",
      action: {
        label: "Partager l'écran",
        testid: "stream-request-share",
        run: () => screenPicker.set(DESKTOP ? "native" : "web"),
      },
    },
    STREAM_REQUEST_TOAST_MS,
  );
}
