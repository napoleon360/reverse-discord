import type { Id } from "./api";
import type { AppState } from "./store";

export function sealRunning(state: Pick<AppState, "voiceStates" | "user">, channelId: Id): boolean | null {
  const seated = Object.entries(state.voiceStates).find(
    ([userId, presence]) =>
      presence.channelId === channelId &&
      userId !== state.user?.id &&
      presence.bot !== true &&
      presence.encrypted !== undefined,
  );
  return seated?.[1].encrypted ?? null;
}

export function callSealed(state: Pick<AppState, "voiceStates" | "channels" | "dms" | "user">, channelId: Id): boolean {
  return sealRunning(state, channelId) ?? sealChosen(state, channelId);
}

export function sealChosen(state: Pick<AppState, "channels" | "dms">, channelId: Id): boolean {
  const channel = state.channels.find((entry) => entry.id === channelId);
  const dm = channel === undefined ? state.dms.find((entry) => entry.id === channelId) : undefined;
  return (channel?.kind === "voice" && channel.voice_encrypted === true) || dm?.call_encrypted === true;
}

export function previewAllowed(voice: Pick<AppState["voice"], "connected" | "guildId" | "encrypted">): boolean {
  return voice.connected && voice.guildId !== null && voice.encrypted !== true;
}
