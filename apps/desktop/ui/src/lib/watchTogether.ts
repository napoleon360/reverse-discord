import { get, writable } from "svelte/store";
import { ApiError, request } from "./api";
import type { Id } from "./api";
import { onDispatch } from "./panels";
import { app } from "./store";
import { ServerClock, readWatchEvent, supersedes } from "./watchSync";
import type { WatchEvent } from "./watchSync";

export type WatchCommand =
  | { action: "start"; url?: string; shared_control?: boolean }
  | { action: "enqueue"; url: string }
  | { action: "remove"; entry_id: number }
  | { action: "play"; entry_id: number; position_secs: number; duration_secs?: number | null }
  | { action: "pause"; entry_id: number; position_secs: number }
  | { action: "seek"; entry_id: number; position_secs: number }
  | { action: "skip"; entry_id: number }
  | { action: "ended"; entry_id: number }
  | { action: "title"; entry_id: number; title: string }
  | { action: "set_shared"; shared_control: boolean }
  | { action: "transfer"; host_id: Id }
  | { action: "stop" };

export const watchEvent = writable<WatchEvent | null>(null);
export const watchPanelOpen = writable(false);
export const watchError = writable<string | null>(null);
export const watchClock = new ServerClock();

let followed: Id | null = null;
let wasConnected = false;
let ended = false;

function voiceChannel(): Id | null {
  return followed;
}

function forget(): void {
  followed = null;
  ended = true;
  watchEvent.set(null);
  watchPanelOpen.set(false);
}

function describe(failure: unknown): string {
  if (failure instanceof ApiError) {
    if (failure.status === 403) {
      return "Seul l'hôte contrôle la lecture, sauf si le contrôle partagé est activé.";
    }
    if (failure.status === 404) {
      return "Aucune session Watch Together dans ce salon.";
    }
    return failure.message;
  }
  return failure instanceof Error ? failure.message : "Action impossible.";
}

function accept(event: WatchEvent | null, force = false): void {
  if (event === null) {
    return;
  }
  if (event.channel_id !== voiceChannel()) {
    return;
  }
  if (force || supersedes(get(watchEvent), event)) {
    watchEvent.set(event);
  }
}

export async function refreshWatch(): Promise<void> {
  const channelId = voiceChannel();
  if (channelId === null) {
    watchEvent.set(null);
    return;
  }
  const sentAt = Date.now();
  try {
    const event = readWatchEvent(await request<unknown>("GET", "/voice/watch"));
    if (event !== null) {
      watchClock.observe(event.server_time_ms, sentAt, Date.now());
    }
    accept(event, true);
  } catch (failure) {
    watchError.set(describe(failure));
  }
}

export async function sendWatch(command: WatchCommand): Promise<boolean> {
  const sentAt = Date.now();
  try {
    const event = readWatchEvent(await request<unknown>("POST", "/voice/watch", command));
    if (event !== null) {
      watchClock.observe(event.server_time_ms, sentAt, Date.now());
    }
    accept(event);
    watchError.set(null);
    return true;
  } catch (failure) {
    watchError.set(describe(failure));
    return false;
  }
}

export function openWatch(): void {
  watchPanelOpen.set(true);
  void refreshWatch();
}

app.subscribe((state) => {
  const { voice } = state;
  const connected = voice.connected && voice.channelId !== null;
  const rejoined = connected && !wasConnected;
  wasConnected = connected;
  if (!connected) {
    ended = false;
    return;
  }
  if (ended) {
    return;
  }
  if (voice.channelId !== followed) {
    followed = voice.channelId;
    watchEvent.set(null);
    void refreshWatch();
  } else if (rejoined) {
    void refreshWatch();
  }
});

onDispatch((event, payload) => {
  if (event === "WATCH_STATE_UPDATE") {
    const parsed = readWatchEvent(payload);
    if (parsed !== null && !watchClock.calibrated) {
      const now = Date.now();
      watchClock.observe(parsed.server_time_ms, now, now);
    }
    accept(parsed);
  } else if (event === "READY" || event === "RESUMED") {
    const { voice } = get(app);
    if (voice.connected && voice.suspended !== true && !ended) {
      void refreshWatch();
    }
  } else if (event === "VOICE_STATE_UPDATE" && payload.user_id === get(app).user?.id && payload.channel_id == null) {
    forget();
  }
});
