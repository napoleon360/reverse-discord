import { get, writable } from "svelte/store";
import type { Id, VideoSource } from "./api";
import {
  app,
  connectVoice,
  focusStream,
  joinDmCall,
  selectChannel,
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

export type StageFocus = { anchor: string | null; minimizedAt: string | null };

export type StageView = "full" | "mini" | "none";

export const voiceJoining = writable<Id | null>(null);

export const stageOpen = writable(true);

export const stageLayout = writable<StageLayout>("grid");

export const stageFocus = writable<StageFocus>({ anchor: null, minimizedAt: null });

export function stageSpot(state: AppState): string {
  return [state.mode, state.activeGuildId ?? "", state.activeChannelId ?? "", state.activeDmId ?? ""].join("|");
}

export function voiceHome(state: AppState): boolean {
  const { voice } = state;
  if (!voice.connected || voice.channelId === null) {
    return false;
  }
  if (voice.guildId === null) {
    return state.mode === "home" && state.activeDmId === voice.channelId;
  }
  return state.mode === "guild" && state.activeChannelId === voice.channelId;
}

function fullStageHere(state: AppState): boolean {
  const { voice } = state;
  if (voice.connected && voice.guildId === null) {
    return state.mode === "home" && state.activeDmId === voice.channelId;
  }
  return state.mode === "guild";
}

export function stageView(state: AppState, focus: StageFocus): StageView {
  if (state.watching.length === 0) {
    return "none";
  }
  const spot = stageSpot(state);
  const pinned = spot === focus.anchor || voiceHome(state);
  return fullStageHere(state) && pinned && focus.minimizedAt !== spot ? "full" : "mini";
}

export function minimizeStage(): void {
  const spot = stageSpot(get(app));
  stageFocus.update((focus) => ({ ...focus, minimizedAt: spot }));
}

export async function expandStage(): Promise<void> {
  stageOpen.set(true);
  const state = get(app);
  const { voice } = state;
  if (fullStageHere(state) || voice.channelId === null) {
    stageFocus.set({ anchor: stageSpot(state), minimizedAt: null });
    return;
  }
  stageFocus.set({ anchor: null, minimizedAt: null });
  if (voice.guildId === null) {
    await selectDm(voice.channelId);
    return;
  }
  const channelId = voice.channelId;
  await selectGuild(voice.guildId);
  await selectChannel(channelId);
}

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

function anchorHere(): void {
  stageFocus.set({ anchor: stageSpot(get(app)), minimizedAt: null });
  stageOpen.set(true);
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
    const view = stageView(state, get(stageFocus));
    if (view === "mini") {
      void expandStage();
    } else if (view === "full") {
      minimizeStage();
    } else {
      toggleStage();
    }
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
