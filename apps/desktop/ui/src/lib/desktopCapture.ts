import { invoke } from "@tauri-apps/api/core";
import { LEGACY_CAPTURE_KEY, nativeRequest, readLegacyCapture, readSources } from "./screenPicker";
import type { CaptureSources, ShareChoice, SourceRef } from "./screenPicker";
import { parseAudioIssue } from "./shareAudio";
import type { ShareAudioIssue } from "./shareAudio";
import { engineCaps, sinkRoutes } from "./engineCaps";
import type { EngineCaps } from "./engineCaps";
import { WRITE_BACKLOG, workerSink } from "./trackSink";
import type { VideoSink } from "./trackSink";

export { audioIssueText } from "./shareAudio";

export type NativeAudioMode = "application" | "system_without_rcord";

export type NativeAudio = { sample_rate: number; channels: number; mode: NativeAudioMode };

export type CaptureTicket = {
  port: number;
  token: string;
  path: string;
  width: number;
  height: number;
  fps: number;
  credits: number;
  sharedSlots: number;
  audio: NativeAudio | null;
  audioIssue: ShareAudioIssue | null;
  isolated: boolean;
};

export type StageReport = { count: number; mean_ms: number; max_ms: number };

export type NativeCaptureReport = {
  backend: string;
  width: number;
  height: number;
  fps: number;
  elapsed_ms: number;
  fresh: number;
  repeated: number;
  sent: number;
  superseded: number;
  sent_fps: number;
  acquire: StageReport;
  convert: StageReport;
  send: StageReport;
  interval: StageReport;
};

export type PageCaptureStats = {
  received: number;
  written: number;
  skipped: number;
  decode: StageReport;
  arrival: StageReport;
  receivedFps: number;
};

export type NativeShareStats = { native: NativeCaptureReport | null; page: PageCaptureStats };

export type NativeShare = {
  stream: MediaStream;
  source: SourceRef;
  ticket: CaptureTicket;
  audioIssue: ShareAudioIssue | null;
  retarget: (choice: ShareChoice) => Promise<boolean>;
  stats: () => Promise<NativeShareStats>;
  stop: () => Promise<void>;
};

type AudioSink = {
  track: MediaStreamTrack;
  push: (data: ArrayBuffer) => void;
  close: () => void;
};

type SharedBufferEvent = Event & { getBuffer: () => ArrayBuffer; additionalData: unknown };

type WebViewBridge = {
  addEventListener: (type: "sharedbufferreceived", listener: (event: SharedBufferEvent) => void) => void;
  releaseBuffer?: (buffer: ArrayBuffer) => void;
};

type TrackGenerator = MediaStreamTrack & { writable: WritableStream<VideoFrame> };

type TrackGeneratorConstructor = new (init: { kind: "video" }) => TrackGenerator;

type Meter = { count: number; total: number; max: number };

type PageMeters = {
  received: number;
  written: number;
  skipped: number;
  decode: Meter;
  arrival: Meter;
  first: number | null;
  last: number | null;
};

const NATIVE_AUDIO_MODES: readonly NativeAudioMode[] = ["application", "system_without_rcord"];
const HEADER_BYTES = 16;
const VIDEO_KIND = 1;
const AUDIO_KIND = 2;
const SHARED_VIDEO_KIND = 3;
const I420_FORMAT = 1;
const FIRST_FRAME_MS = 8000;
const CREDIT = "1";
const SHARE_IMPOSSIBLE = "Le partage natif n'est pas disponible dans cette fenêtre";
const sharedSlots = new Map<number, Map<number, ArrayBuffer>>();
let listening = false;
const WORKLET_NAME = "rcord-native-capture";
const COLOR_SPACE: VideoColorSpaceInit = { primaries: "bt709", transfer: "bt709", matrix: "bt709", fullRange: false };

export async function listCaptureSources(): Promise<CaptureSources> {
  return readSources(await invoke("list_capture_sources"));
}

export function stopNativeCapture(): Promise<boolean> {
  return invoke<boolean>("stop_native_capture").catch(() => false);
}

export function legacyCaptureEnabled(): boolean {
  try {
    return readLegacyCapture(localStorage.getItem(LEGACY_CAPTURE_KEY));
  } catch {
    return false;
  }
}

function webviewBridge(): WebViewBridge | null {
  const bridge = (globalThis as { chrome?: { webview?: WebViewBridge } }).chrome?.webview;
  return bridge !== undefined && typeof bridge.addEventListener === "function" ? bridge : null;
}

function listenForSharedSlots(): void {
  const bridge = webviewBridge();
  if (bridge === null || listening) {
    return;
  }
  listening = true;
  bridge.addEventListener("sharedbufferreceived", (event) => {
    const note = typeof event.additionalData === "object" && event.additionalData !== null ? (event.additionalData as Record<string, unknown>) : {};
    const tag = note.rcord_capture;
    const slot = note.slot;
    if (typeof tag !== "number" || typeof slot !== "number") {
      return;
    }
    const slots = sharedSlots.get(tag) ?? new Map<number, ArrayBuffer>();
    slots.set(slot, event.getBuffer());
    sharedSlots.set(tag, slots);
  });
}

function releaseSharedSlots(tag: number): void {
  const slots = sharedSlots.get(tag);
  sharedSlots.delete(tag);
  const bridge = webviewBridge();
  if (slots === undefined || bridge === null || typeof bridge.releaseBuffer !== "function") {
    return;
  }
  for (const buffer of slots.values()) {
    try {
      bridge.releaseBuffer(buffer);
    } catch {
      continue;
    }
  }
}

function meter(): Meter {
  return { count: 0, total: 0, max: 0 };
}

function record(target: Meter, value: number): void {
  target.count += 1;
  target.total += value;
  target.max = Math.max(target.max, value);
}

function reportOf(source: Meter): StageReport {
  return { count: source.count, mean_ms: source.count === 0 ? 0 : source.total / source.count, max_ms: source.max };
}

function pageStats(meters: PageMeters): PageCaptureStats {
  const span = meters.first === null || meters.last === null ? 0 : meters.last - meters.first;
  return {
    received: meters.received,
    written: meters.written,
    skipped: meters.skipped,
    decode: reportOf(meters.decode),
    arrival: reportOf(meters.arrival),
    receivedFps: span > 0 ? ((meters.received - 1) * 1000) / span : 0,
  };
}

export function readTicket(value: unknown): CaptureTicket {
  const record = typeof value === "object" && value !== null ? (value as Record<string, unknown>) : {};
  const count = (entry: unknown): number => (typeof entry === "number" && Number.isFinite(entry) ? entry : 0);
  const audio = typeof record.audio === "object" && record.audio !== null ? (record.audio as Record<string, unknown>) : null;
  const mode = NATIVE_AUDIO_MODES.find((known) => known === audio?.mode);
  const ticket: CaptureTicket = {
    port: count(record.port),
    token: typeof record.token === "string" ? record.token : "",
    path: typeof record.path === "string" ? record.path : "/capture",
    width: count(record.width),
    height: count(record.height),
    fps: count(record.fps),
    credits: Math.max(1, count(record.credits)),
    sharedSlots: count(record.shared_slots),
    audio:
      audio === null || mode === undefined || count(audio.sample_rate) <= 0
        ? null
        : { sample_rate: count(audio.sample_rate), channels: count(audio.channels), mode },
    audioIssue: parseAudioIssue(record.audio_issue),
    isolated: record.isolated === true,
  };
  if (ticket.port <= 0 || ticket.token === "") {
    throw new Error("La capture native n'a pas pu démarrer");
  }
  return ticket;
}

function generatorSink(): VideoSink | null {
  const Generator = (globalThis as { MediaStreamTrackGenerator?: TrackGeneratorConstructor }).MediaStreamTrackGenerator;
  if (typeof Generator !== "function") {
    return null;
  }
  const generator = new Generator({ kind: "video" });
  const writer = generator.writable.getWriter();
  let pending = 0;
  return {
    track: generator,
    ready: () => pending < WRITE_BACKLOG,
    push: (frame, settled) => {
      pending += 1;
      writer.write(frame).then(
        () => {
          pending -= 1;
          settled();
        },
        () => {
          pending -= 1;
          frame.close();
          settled();
        },
      );
    },
    close: () => {
      void writer.close().catch(() => undefined);
      generator.stop();
    },
  };
}

function canvasSink(fps: number): VideoSink {
  const canvas = document.createElement("canvas");
  canvas.width = 2;
  canvas.height = 2;
  const context = canvas.getContext("2d");
  const track = canvas.captureStream(fps).getVideoTracks()[0];
  if (context === null || track === undefined) {
    throw new Error(SHARE_IMPOSSIBLE);
  }
  return {
    track,
    ready: () => true,
    push: (frame, settled) => {
      if (canvas.width !== frame.displayWidth || canvas.height !== frame.displayHeight) {
        canvas.width = frame.displayWidth;
        canvas.height = frame.displayHeight;
      }
      context.drawImage(frame, 0, 0);
      frame.close();
      settled();
    },
    close: () => track.stop(),
  };
}

export async function openVideoSink(fps: number, caps: EngineCaps = engineCaps()): Promise<VideoSink> {
  for (const route of sinkRoutes(caps)) {
    const sink = route === "generator" ? generatorSink() : route === "worker" ? await workerSink() : canvasSink(fps);
    if (sink !== null) {
      return sink;
    }
  }
  throw new Error(SHARE_IMPOSSIBLE);
}

async function audioSink(format: NativeAudio): Promise<AudioSink | null> {
  if (typeof AudioWorkletNode !== "function") {
    return null;
  }
  const context = new AudioContext({ sampleRate: format.sample_rate, latencyHint: "interactive" });
  try {
    await context.audioWorklet.addModule(new URL("./native-capture-worklet.js?no-inline", import.meta.url));
    const node = new AudioWorkletNode(context, WORKLET_NAME, {
      numberOfInputs: 0,
      numberOfOutputs: 1,
      outputChannelCount: [2],
    });
    const destination = context.createMediaStreamDestination();
    node.connect(destination);
    await context.resume().catch(() => undefined);
    const track = destination.stream.getAudioTracks()[0];
    if (track === undefined) {
      throw new Error("no audio track");
    }
    return {
      track,
      push: (data) => {
        const samples = new Float32Array(data, HEADER_BYTES, (data.byteLength - HEADER_BYTES) >> 2);
        node.port.postMessage(samples, [data]);
      },
      close: () => {
        node.disconnect();
        track.stop();
        void context.close().catch(() => undefined);
      },
    };
  } catch {
    void context.close().catch(() => undefined);
    return null;
  }
}

function i420Frame(data: ArrayBuffer, width: number, height: number, timestamp: number, transfer: boolean): VideoFrame {
  const luma = width * height;
  const init: VideoFrameBufferInit & { transfer?: ArrayBuffer[] } = {
    format: "I420",
    codedWidth: width,
    codedHeight: height,
    timestamp,
    colorSpace: COLOR_SPACE,
    layout: [
      { offset: HEADER_BYTES, stride: width },
      { offset: HEADER_BYTES + luma, stride: width / 2 },
      { offset: HEADER_BYTES + luma + luma / 4, stride: width / 2 },
    ],
  };
  if (transfer) {
    init.transfer = [data];
  }
  return new VideoFrame(data, init);
}

type Receiver = {
  video: VideoSink;
  audio: AudioSink | null;
  meters: PageMeters;
  slots: () => Map<number, ArrayBuffer> | undefined;
  credit: (token?: string) => void;
};

function route(data: ArrayBuffer, receiver: Receiver): boolean {
  if (data.byteLength < HEADER_BYTES) {
    return false;
  }
  const view = new DataView(data);
  const kind = view.getUint8(0);
  if (kind === AUDIO_KIND) {
    if (receiver.audio !== null && (data.byteLength - HEADER_BYTES) % 8 === 0) {
      receiver.audio.push(data);
    }
    return false;
  }
  if (kind !== VIDEO_KIND && kind !== SHARED_VIDEO_KIND) {
    return false;
  }
  const { meters } = receiver;
  const width = view.getUint16(2, true);
  const height = view.getUint16(4, true);
  const needed = HEADER_BYTES + (width * height * 3) / 2;
  const shared = kind === SHARED_VIDEO_KIND;
  const slot = view.getUint16(6, true);
  const token = shared ? `s${slot}` : CREDIT;
  const source = shared ? receiver.slots()?.get(slot) : data;
  const valid =
    view.getUint8(1) === I420_FORMAT &&
    width > 0 &&
    height > 0 &&
    source !== undefined &&
    (shared ? source.byteLength >= needed && data.byteLength === HEADER_BYTES : data.byteLength === needed);
  if (!valid || source === undefined) {
    receiver.credit(token);
    return false;
  }
  const now = performance.now();
  if (meters.last !== null) {
    record(meters.arrival, now - meters.last);
  }
  meters.first ??= now;
  meters.last = now;
  meters.received += 1;
  if (!receiver.video.ready()) {
    meters.skipped += 1;
    receiver.credit(token);
    return true;
  }
  const timestamp = Number(view.getBigUint64(8, true));
  const frame = i420Frame(source, width, height, timestamp, !shared);
  record(meters.decode, performance.now() - now);
  meters.written += 1;
  if (shared) {
    receiver.credit(token);
    receiver.video.push(frame, () => undefined);
  } else {
    receiver.video.push(frame, () => receiver.credit(token));
  }
  return true;
}

function firstFrame(socket: WebSocket, receiver: Receiver): Promise<void> {
  return new Promise((resolve, reject) => {
    const timer = window.setTimeout(() => reject(new Error("Aucune image reçue de la capture native")), FIRST_FRAME_MS);
    const fail = () => {
      window.clearTimeout(timer);
      reject(new Error("La capture native s'est arrêtée"));
    };
    socket.onerror = fail;
    socket.onclose = fail;
    socket.onmessage = (event: MessageEvent<ArrayBuffer>) => {
      if (route(event.data, receiver)) {
        window.clearTimeout(timer);
        socket.onmessage = (next: MessageEvent<ArrayBuffer>) => void route(next.data, receiver);
        resolve();
      }
    };
  });
}

export async function startNativeShare(
  choice: ShareChoice,
  source: SourceRef,
  onended: () => void,
): Promise<NativeShare> {
  listenForSharedSlots();
  const ticket = readTicket(await invoke("start_native_capture", nativeRequest(choice, source, legacyCaptureEnabled())));
  let socket: WebSocket | null = null;
  let video: VideoSink | null = null;
  let audio: AudioSink | null = null;
  let finished = false;
  const meters: PageMeters = {
    received: 0,
    written: 0,
    skipped: 0,
    decode: meter(),
    arrival: meter(),
    first: null,
    last: null,
  };
  const finish = async (remote: boolean): Promise<void> => {
    if (finished) {
      return;
    }
    finished = true;
    window.removeEventListener("pagehide", unload);
    if (socket !== null) {
      socket.onclose = null;
      socket.onmessage = null;
      socket.close();
    }
    video?.close();
    audio?.close();
    await stopNativeCapture();
    releaseSharedSlots(ticket.port);
    if (remote) {
      onended();
    }
  };
  const unload = () => void finish(false);
  window.addEventListener("pagehide", unload);
  try {
    video = await openVideoSink(ticket.fps);
    audio = choice.audio && ticket.audio !== null ? await audioSink(ticket.audio) : null;
    const opened = new WebSocket(`ws://127.0.0.1:${ticket.port}${ticket.path}?token=${encodeURIComponent(ticket.token)}`);
    opened.binaryType = "arraybuffer";
    socket = opened;
    const credit = (token: string = CREDIT): void => {
      if (opened.readyState === WebSocket.OPEN) {
        opened.send(token);
      }
    };
    await firstFrame(opened, { video, audio, meters, credit, slots: () => sharedSlots.get(ticket.port) });
    opened.onerror = null;
    opened.onclose = () => void finish(true);
  } catch (failure) {
    await finish(false);
    throw failure;
  }
  video.track.contentHint = choice.fps > 30 ? "motion" : "detail";
  const tracks = [video.track];
  if (audio !== null) {
    audio.track.contentHint = "music";
    tracks.push(audio.track);
  }
  const audioIssue = !choice.audio || audio !== null ? null : ticket.audio === null ? (ticket.audioIssue ?? "failed") : "playback";
  return {
    stream: new MediaStream(tracks),
    source,
    ticket,
    audioIssue,
    retarget: (next) =>
      invoke<boolean>("configure_native_capture", { width: next.width, height: next.height, fps: next.fps }).catch(
        () => false,
      ),
    stats: async () => ({
      native: await invoke<NativeCaptureReport | null>("native_capture_stats").catch(() => null),
      page: pageStats(meters),
    }),
    stop: () => finish(false),
  };
}
