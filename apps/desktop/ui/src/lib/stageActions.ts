import { get, writable } from "svelte/store";
import type { Id, VideoSource } from "./api";
import { app, selectDm, selectGuild } from "./store";
import { focusStream, joinDmCall, watchStream } from "./voiceSession";
import type { VoiceState } from "./store";
import { expandStage, onStage, stageFocus, stageOpen, stageSpot, stageView, toggleStage, voiceJoining } from "./voiceDock";
import type { JoinOutcome, StageLayout } from "./voiceDock";

export function openStage(): void {
  const state = get(app);
  const { voice } = state;
  if (!voice.connected || voice.channelId === null) {
    return;
  }
  if (stageView(state, get(stageFocus)) === "mini") {
    void expandStage();
    return;
  }
  if (onStage(state)) {
    toggleStage();
    return;
  }
  stageOpen.set(true);
  if (voice.guildId === null) {
    void selectDm(voice.channelId);
  } else {
    void selectGuild(voice.guildId);
  }
}

export function showStream(userId: Id, source: VideoSource): boolean {
  const watched = get(app).watching.some((entry) => entry.userId === userId && entry.source === source);
  if (watched) {
    focusStream(userId, source);
    anchorHere();
    return true;
  }
  if (watchStream(userId, source)) {
    anchorHere();
    return true;
  }
  return false;
}

function anchorHere(): void {
  stageFocus.set({ anchor: stageSpot(get(app)), minimizedAt: null });
  stageOpen.set(true);
}

export async function joinCall(dmId: Id, video: boolean): Promise<JoinOutcome> {
  if (get(voiceJoining) !== null) {
    return "busy";
  }
  voiceJoining.set(dmId);
  try {
    const joined = await joinDmCall(dmId, video);
    if (joined) {
      stageOpen.set(true);
    }
    return joined ? "joined" : "failed";
  } finally {
    voiceJoining.set(null);
  }
}

export function relayedVideo(voice: VoiceState, userId: Id): boolean {
  return voice.mode === "p2p" || voice.transport === "relay" || voice.relayPeers.includes(userId);
}

export function relayedBroadcast(voice: VoiceState): boolean {
  return voice.connected && (voice.mode === "p2p" || voice.transport === "relay");
}

export const stageLayout = writable<StageLayout>("grid");
