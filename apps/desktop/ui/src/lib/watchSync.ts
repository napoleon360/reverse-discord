export type WatchVideo = { entry_id: number; video_id: string; title: string | null; added_by: string };

export type WatchState = {
  channel_id: string;
  guild_id: string | null;
  dm_id: string | null;
  host_id: string;
  shared_control: boolean;
  current: WatchVideo | null;
  queue: WatchVideo[];
  playing: boolean;
  position_secs: number;
  duration_secs: number | null;
  updated_at_ms: number;
  revision: number;
};

export type WatchEvent = {
  channel_id: string;
  guild_id: string | null;
  dm_id: string | null;
  state: WatchState | null;
  server_time_ms: number;
};

export type LocalPlayback = { time: number; playing: boolean; ready: boolean };

export type SyncStep = { seek: number | null; play: boolean | null };

export const DRIFT_TOLERANCE_SECS = 1.5;
export const PLAYER_ORIGIN = "https://www.youtube-nocookie.com";
export const PLAYER_STATE = { unstarted: -1, ended: 0, playing: 1, paused: 2, buffering: 3, cued: 5 } as const;
export const WATCH_VOLUME_KEY = "rcord.watch.volume";
export const WATCH_CAPTIONS_KEY = "rcord.watch.captions";

const VIDEO_ID = /^[A-Za-z0-9_-]{11}$/;

function record(value: unknown): Record<string, unknown> | null {
  return typeof value === "object" && value !== null && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : null;
}

function idText(value: unknown): string | null {
  return typeof value === "string" && /^\d{1,20}$/.test(value) ? value : null;
}

function finite(value: unknown): number | null {
  return typeof value === "number" && Number.isFinite(value) ? value : null;
}

export function readVideo(value: unknown): WatchVideo | null {
  const entry = record(value);
  const entryId = finite(entry?.entry_id);
  const addedBy = idText(entry?.added_by);
  if (entry === null || entryId === null || addedBy === null || typeof entry.video_id !== "string") {
    return null;
  }
  if (!VIDEO_ID.test(entry.video_id)) {
    return null;
  }
  return {
    entry_id: entryId,
    video_id: entry.video_id,
    title: typeof entry.title === "string" ? entry.title : null,
    added_by: addedBy,
  };
}

export function readWatchState(value: unknown): WatchState | null {
  const state = record(value);
  const channelId = idText(state?.channel_id);
  const hostId = idText(state?.host_id);
  const position = finite(state?.position_secs);
  const updated = finite(state?.updated_at_ms);
  const revision = finite(state?.revision);
  if (state === null || channelId === null || hostId === null || position === null || updated === null || revision === null) {
    return null;
  }
  const queue: WatchVideo[] = [];
  for (const entry of Array.isArray(state.queue) ? state.queue : []) {
    const video = readVideo(entry);
    if (video !== null) {
      queue.push(video);
    }
  }
  return {
    channel_id: channelId,
    guild_id: idText(state.guild_id),
    dm_id: idText(state.dm_id),
    host_id: hostId,
    shared_control: state.shared_control === true,
    current: readVideo(state.current),
    queue,
    playing: state.playing === true,
    position_secs: position,
    duration_secs: finite(state.duration_secs),
    updated_at_ms: updated,
    revision,
  };
}

export function readWatchEvent(value: unknown): WatchEvent | null {
  const event = record(value);
  const channelId = idText(event?.channel_id);
  const serverTime = finite(event?.server_time_ms);
  if (event === null || channelId === null || serverTime === null) {
    return null;
  }
  const state = event.state === null || event.state === undefined ? null : readWatchState(event.state);
  if (event.state !== null && event.state !== undefined && state === null) {
    return null;
  }
  return {
    channel_id: channelId,
    guild_id: idText(event.guild_id),
    dm_id: idText(event.dm_id),
    state,
    server_time_ms: serverTime,
  };
}

export function expectedPosition(state: WatchState, serverNowMs: number): number {
  const elapsed = state.playing ? Math.max(serverNowMs - state.updated_at_ms, 0) / 1000 : 0;
  const position = state.position_secs + elapsed;
  return state.duration_secs === null ? position : Math.min(position, state.duration_secs);
}

export function canControl(state: WatchState | null, userId: string | null): boolean {
  return state !== null && userId !== null && (state.shared_control || state.host_id === userId);
}

export function isHost(state: WatchState | null, userId: string | null): boolean {
  return state !== null && userId !== null && state.host_id === userId;
}

export function supersedes(previous: WatchEvent | null, next: WatchEvent): boolean {
  if (previous === null || previous.channel_id !== next.channel_id) {
    return true;
  }
  if (previous.state === null || next.state === null) {
    return next.server_time_ms >= previous.server_time_ms;
  }
  return next.state.revision >= previous.state.revision;
}

export class ServerClock {
  offsetMs = 0;
  bestRoundTrip = Number.POSITIVE_INFINITY;
  calibrated = false;

  observe(serverMs: number, sentAtMs: number, receivedAtMs: number): void {
    const roundTrip = Math.max(receivedAtMs - sentAtMs, 0);
    if (this.calibrated && roundTrip > this.bestRoundTrip) {
      return;
    }
    this.bestRoundTrip = roundTrip;
    this.offsetMs = serverMs - (sentAtMs + roundTrip / 2);
    this.calibrated = true;
  }

  now(localMs: number): number {
    return localMs + this.offsetMs;
  }
}

export function syncStep(
  state: WatchState | null,
  local: LocalPlayback,
  serverNowMs: number,
  tolerance = DRIFT_TOLERANCE_SECS,
): SyncStep {
  if (state === null || state.current === null || !local.ready) {
    return { seek: null, play: null };
  }
  const target = expectedPosition(state, serverNowMs);
  const seek = Math.abs(local.time - target) > tolerance ? target : null;
  const play = local.playing === state.playing ? null : state.playing;
  return { seek, play };
}

export function playerSrc(videoId: string, origin: string, startSecs: number, captions = false): string {
  if (!VIDEO_ID.test(videoId)) {
    throw new Error("invalid YouTube video id");
  }
  const start = Math.max(Math.floor(startSecs), 0);
  const query = new URLSearchParams({
    enablejsapi: "1",
    origin,
    rel: "0",
    playsinline: "1",
    controls: "0",
    disablekb: "1",
    modestbranding: "1",
    autoplay: "1",
    start: String(start),
    cc_load_policy: captions ? "1" : "0",
  });
  return `${PLAYER_ORIGIN}/embed/${videoId}?${query.toString()}`;
}

export function playerCommand(func: string, args: unknown[] = []): string {
  return JSON.stringify({ event: "command", func, args, id: "rcord-watch", channel: "widget" });
}

export function listeningMessage(): string {
  return JSON.stringify({ event: "listening", id: "rcord-watch", channel: "widget" });
}

export type PlayerInfo = {
  time: number | null;
  state: number | null;
  duration: number | null;
  title: string | null;
  ready: boolean;
};

export function readPlayerMessage(data: unknown): PlayerInfo | null {
  let parsed: unknown = data;
  if (typeof data === "string") {
    try {
      parsed = JSON.parse(data);
    } catch {
      return null;
    }
  }
  const message = record(parsed);
  if (message === null || typeof message.event !== "string") {
    return null;
  }
  const ready = message.event === "onReady" || message.event === "initialDelivery";
  const info = record(message.info);
  const video = record(info?.videoData);
  return {
    time: finite(info?.currentTime),
    state: message.event === "onStateChange" ? finite(message.info) : finite(info?.playerState),
    duration: finite(info?.duration),
    title: typeof video?.title === "string" && video.title !== "" ? video.title : null,
    ready,
  };
}

export function readCaptions(raw: string | null): boolean {
  return raw === "on";
}

export function captionCommands(on: boolean): [string, unknown[]][] {
  return on
    ? [
        ["loadModule", ["captions"]],
        ["loadModule", ["cc"]],
        ["setOption", ["captions", "reload", true]],
      ]
    : [
        ["setOption", ["captions", "track", {}]],
        ["unloadModule", ["captions"]],
        ["unloadModule", ["cc"]],
      ];
}

export function readCaptionTracks(data: unknown): boolean | null {
  let parsed: unknown = data;
  if (typeof data === "string") {
    try {
      parsed = JSON.parse(data);
    } catch {
      return null;
    }
  }
  const message = record(parsed);
  if (message === null || message.event !== "apiInfoDelivery") {
    return null;
  }
  const info = record(message.info);
  const lists = [info?.namespaces, info?.modules, info?.options].filter((entry): entry is unknown[] => Array.isArray(entry));
  if (lists.length === 0) {
    return null;
  }
  const names = lists.flat();
  return names.includes("captions") || names.includes("cc");
}

export function readVolume(raw: string | null): number {
  const value = raw === null ? Number.NaN : Number(raw);
  return Number.isFinite(value) ? Math.min(Math.max(Math.round(value), 0), 100) : 70;
}

export function formatClock(totalSecs: number): string {
  const secs = Math.max(Math.floor(totalSecs), 0);
  const hours = Math.floor(secs / 3600);
  const minutes = Math.floor((secs % 3600) / 60);
  const seconds = secs % 60;
  const tail = `${String(minutes).padStart(hours > 0 ? 2 : 1, "0")}:${String(seconds).padStart(2, "0")}`;
  return hours > 0 ? `${hours}:${tail}` : tail;
}
