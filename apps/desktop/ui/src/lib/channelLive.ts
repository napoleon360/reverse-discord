import { withHideMuted } from "./channelFilter";
import { onDispatch } from "./panels";
import { app, setScreeningPending } from "./store";

let attached = false;

function guildOf(payload: Record<string, unknown>): string | null {
  return typeof payload.guild_id === "string" ? payload.guild_id : null;
}

export function attachChannelLive(): void {
  if (attached) {
    return;
  }
  attached = true;
  void import("./voiceLive").then((live) => live.attachVoiceLive());
  onDispatch((event, payload) => {
    if (event === "VOICE_CHANNEL_STATUS_UPDATE") {
      const status = typeof payload.status === "string" ? payload.status : "";
      app.update((state) => ({
        ...state,
        channels: state.channels.map((entry) =>
          entry.id === payload.channel_id ? { ...entry, voice_status: status } : entry,
        ),
      }));
    } else if (event === "MEMBER_SCREENING_UPDATE" || event === "GUILD_SCREENING_UPDATE") {
      const guildId = guildOf(payload);
      if (guildId !== null && (event === "MEMBER_SCREENING_UPDATE" || payload.enabled === false)) {
        setScreeningPending(guildId, payload.pending === true);
      }
    } else if (event === "USER_GUILD_SETTINGS_UPDATE") {
      const guildId = guildOf(payload);
      if (guildId !== null) {
        app.update((state) => ({
          ...state,
          hiddenMutedGuilds: withHideMuted(state.hiddenMutedGuilds, guildId, payload.hide_muted_channels === true),
        }));
      }
    } else if (event === "MESSAGE_CROSSPOSTED") {
      app.update((state) => ({
        ...state,
        messages: state.messages.map((entry) =>
          entry.id === payload.message_id ? { ...entry, crossposted: true } : entry,
        ),
      }));
    }
  });
}
