import * as api from "./api";
import type { Id } from "./api";
import type { LayerStats, VideoStats } from "./webrtc";
import type { NativeShareStats } from "./desktopCapture";
import { soundGain } from "./audio/soundPrefs";
import { STREAM_VOLUMES_KEY, STREAM_VOLUME_MAX, app, audibleRingingCalls, nativeShare, othersSpeaking, pushToTalk, remember, rtc, shareFailureKind, voiceConnection } from "./store";
import type { AppState } from "./store";

export function ringtoneAudible(state: AppState, dmId: Id): boolean {
  return (
    soundGain(state.soundfx, "call.incoming", { othersSpeaking: false, hour: 12 }) > 0 &&
    audibleRingingCalls(state).some((call) => call.dmId === dmId)
  );
}

export function holdPushToTalk(held: boolean): void {
  if (held) {
    pushToTalk?.press();
  } else {
    pushToTalk?.lift();
  }
}

export function screenShareFailureKind(): string | null {
  return shareFailureKind;
}

export function dismissShareAudioNotice(): void {
  app.update((state) => (state.shareAudioNotice === null ? state : { ...state, shareAudioNotice: null }));
}

export async function enableStreamSound(): Promise<boolean> {
  if (voiceConnection === null || rtc === null) {
    return false;
  }
  return rtc.resumePlayback(voiceConnection);
}

export function voiceStatsPeers(): Array<{ userId: Id | null; link: RTCPeerConnection }> {
  return voiceConnection === null || rtc === null ? [] : rtc.statsPeers(voiceConnection);
}

export function setStreamQuality(
  userId: Id,
  source: api.VideoSource,
  quality: api.StreamQuality,
): void {
  if (voiceConnection !== null && rtc !== null) {
    rtc.watchVideo(voiceConnection, userId, source, quality);
  }
  app.update((state) => ({
    ...state,
    watching: state.watching.map((entry) =>
      entry.userId === userId && entry.source === source ? { ...entry, quality } : entry,
    ),
  }));
}

export function setStreamVolumeOf(userId: Id, percent: number): void {
  const bounded = Math.min(Math.max(Math.round(Number.isFinite(percent) ? percent : 100), 0), STREAM_VOLUME_MAX);
  app.update((state) => {
    const streamVolumes = { ...state.streamVolumes, [userId]: bounded };
    remember(STREAM_VOLUMES_KEY, JSON.stringify(streamVolumes));
    return { ...state, streamVolumes };
  });
  if (voiceConnection !== null && rtc !== null) {
    rtc.setStreamVolume(voiceConnection, userId, bounded / 100);
  }
}

export async function streamStats(userId: Id, source: api.VideoSource): Promise<VideoStats | null> {
  return voiceConnection === null || rtc === null ? null : rtc.readVideoStats(voiceConnection, userId, source);
}

export function nativeCaptureStats(): Promise<NativeShareStats | null> {
  return nativeShare === null ? Promise.resolve(null) : nativeShare.stats();
}

export async function broadcastStats(source: api.VideoSource): Promise<LayerStats[]> {
  return voiceConnection === null || rtc === null ? [] : rtc.readPublishStats(voiceConnection, source);
}
