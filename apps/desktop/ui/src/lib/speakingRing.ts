import type { Id } from "./api";

export type SpeechContext = {
  speaking: Readonly<Record<Id, boolean>>;
  voice: { connected: boolean; channelId: Id | null };
  user: { id: Id } | null;
  voiceStates: Readonly<Record<Id, { channelId: Id | null } | undefined>>;
};

export function hearsSpeech(state: SpeechContext, userId: Id): boolean {
  const { voice } = state;
  if (state.speaking[userId] !== true || !voice.connected || voice.channelId === null) {
    return false;
  }
  return userId === state.user?.id || state.voiceStates[userId]?.channelId === voice.channelId;
}
