import { get, writable } from "svelte/store";
import type { Id, VideoSource } from "./api";
import {
  app,
  connectVoice,
  focusStream,
  joinDmCall,
  selectDm,
  selectGuild,
  selectVoiceChannel,
  timeoutEnd,
  watchStream,
} from "./store";
import type { AppState, VoiceState } from "./store";

export type JoinOutcome = "joined" | "toggled" | "busy" | "silenced" | "failed";

export type StageLayout = "focus" | "grid";

export type StageOffer = { userId: Id; source: VideoSource; watched: boolean };

export const voiceJoining = writable<Id | null>(null);

export const stageOpen = writable(true);

export const stageLayout = writable<StageLayout>("grid");

export function toggleStage(): void {
  stageOpen.update((open) => !open);
}

export function onStage(state: AppState): boolean {
  const { voice } = state;
  if (!voice.connected || voice.channelId === null) {
    return false;
  }
  if (voice.guildId === null) {
    return state.mode === "home" && state.activeDmId === voice.channelId;
  }
  return state.mode === "guild" && state.activeGuildId === voice.guildId;
}

export function openStage(): void {
  const state = get(app);
  const { voice } = state;
  if (!voice.connected || voice.channelId === null) {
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

export function relayedVideo(voice: VoiceState, userId: Id): boolean {
  return voice.mode === "p2p" || voice.transport === "relay" || voice.relayPeers.includes(userId);
}

export function relayedBroadcast(voice: VoiceState): boolean {
  return voice.connected && (voice.mode === "p2p" || voice.transport === "relay");
}

export function stageOffers(state: AppState): StageOffer[] {
  const { voice } = state;
  if (!voice.connected || voice.channelId === null) {
    return [];
  }
  const selfId = state.user?.id ?? null;
  const offers: StageOffer[] = [];
  for (const [userId, presence] of Object.entries(state.voiceStates)) {
    if (presence.channelId !== voice.channelId || userId === selfId) {
      continue;
    }
    const sources: VideoSource[] = [];
    if (presence.streaming) {
      sources.push("screen");
    }
    if (presence.video) {
      sources.push("camera");
    }
    for (const source of sources) {
      offers.push({
        userId,
        source,
        watched: state.watching.some((entry) => entry.userId === userId && entry.source === source),
      });
    }
  }
  return offers;
}

export function showStream(userId: Id, source: VideoSource): boolean {
  const watched = get(app).watching.some((entry) => entry.userId === userId && entry.source === source);
  if (watched) {
    focusStream(userId, source);
    stageOpen.set(true);
    return true;
  }
  if (watchStream(userId, source)) {
    stageOpen.set(true);
    return true;
  }
  return false;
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

export async function joinVoiceChannel(channelId: Id): Promise<JoinOutcome> {
  if (get(voiceJoining) !== null) {
    return "busy";
  }
  const state = get(app);
  const generator = state.channels.find((entry) => entry.id === channelId)?.is_temp_voice_generator === true;
  const hosted =
    generator &&
    state.channels.some(
      (entry) => entry.id === state.voice.channelId && entry.temp_voice_owner_id === state.user?.id,
    );
  if (state.voice.connected && (state.voice.channelId === channelId || hosted)) {
    toggleStage();
    return "toggled";
  }
  if (state.user !== null && timeoutEnd(state, state.user.id) !== null) {
    return "silenced";
  }
  selectVoiceChannel(channelId);
  voiceJoining.set(channelId);
  try {
    const joined = await connectVoice();
    if (joined) {
      stageOpen.set(true);
    }
    return joined ? "joined" : "failed";
  } finally {
    voiceJoining.set(null);
  }
}
