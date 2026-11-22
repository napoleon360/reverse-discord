import { invoke } from "@tauri-apps/api/core";
import { nativeRequest, readSources } from "./screenPicker";
import type { CaptureSources, ShareChoice, SourceRef } from "./screenPicker";

export type NativeAudioMode = "application" | "system_without_rcord" | "system";

export type NativeAudio = { sample_rate: number; channels: number; mode: NativeAudioMode };

export type CaptureTicket = {
  port: number;
  token: string;
  path: string;
  width: number;
  height: number;
  fps: number;
  audio: NativeAudio | null;
};

export type NativeShare = {
  stream: MediaStream;
  ticket: CaptureTicket;
  retarget: (choice: ShareChoice) => Promise<boolean>;
  stop: () => Promise<void>;
};

type VideoSink = {
  track: MediaStreamTrack;
  ready: () => boolean;
  push: (frame: VideoFrame) => void;
  close: () => void;
};

type AudioSink = {
  track: MediaStreamTrack;
  push: (data: ArrayBuffer) => void;
  close: () => void;
};

type TrackGenerator = MediaStreamTrack & { writable: WritableStream<VideoFrame> };

type TrackGeneratorConstructor = new (init: { kind: "video" }) => TrackGenerator;

const HEADER_BYTES = 16;
const VIDEO_KIND = 1;
const AUDIO_KIND = 2;
const I420_FORMAT = 1;
const FIRST_FRAME_MS = 8000;
const WRITE_BACKLOG = 2;
const WORKLET_NAME = "rcord-native-capture";
const COLOR_SPACE: VideoColorSpaceInit = { primaries: "bt709", transfer: "bt709", matrix: "bt709", fullRange: false };

export async function listCaptureSources(): Promise<CaptureSources> {
  return readSources(await invoke("list_capture_sources"));
}

export function stopNativeCapture(): Promise<boolean> {
  return invoke<boolean>("stop_native_capture").catch(() => false);
}

function readTicket(value: unknown): CaptureTicket {
  const record = typeof value === "object" && value !== null ? (value as Record<string, unknown>) : {};
  const count = (entry: unknown): number => (typeof entry === "number" && Number.isFinite(entry) ? entry : 0);
  const audio = typeof record.audio === "object" && record.audio !== null ? (record.audio as Record<string, unknown>) : null;
  const mode = audio?.mode;
  const ticket: CaptureTicket = {
    port: count(record.port),
    token: typeof record.token === "string" ? record.token : "",
    path: typeof record.path === "string" ? record.path : "/capture",
    width: count(record.width),
    height: count(record.height),
    fps: count(record.fps),
    audio:
      audio === null || count(audio.sample_rate) <= 0
        ? null
        : {
            sample_rate: count(audio.sample_rate),
            channels: count(audio.channels),
            mode: mode === "application" || mode === "system_without_rcord" ? mode : "system",
          },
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
    push: (frame) => {
      pending += 1;
      writer.write(frame).then(
        () => {
          pending -= 1;
        },
        () => {
          pending -= 1;
          frame.close();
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
    throw new Error("Le partage natif n'est pas disponible dans cette fenêtre");
  }
  return {
    track,
    ready: () => true,
    push: (frame) => {
      if (canvas.width !== frame.displayWidth || canvas.height !== frame.displayHeight) {
        canvas.width = frame.displayWidth;
        canvas.height = frame.displayHeight;
      }
      context.drawImage(frame, 0, 0);
      frame.close();
    },
    close: () => track.stop(),
  };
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

function route(data: ArrayBuffer, video: VideoSink, audio: AudioSink | null): boolean {
  if (data.byteLength < HEADER_BYTES) {
    return false;
  }
  const view = new DataView(data);
  const kind = view.getUint8(0);
  if (kind === AUDIO_KIND) {
    if (audio !== null && (data.byteLength - HEADER_BYTES) % 8 === 0) {
      audio.push(data);
    }
    return false;
  }
  if (kind !== VIDEO_KIND || view.getUint8(1) !== I420_FORMAT) {
    return false;
  }
  const width = view.getUint16(2, true);
  const height = view.getUint16(4, true);
  if (width === 0 || height === 0 || data.byteLength !== HEADER_BYTES + (width * height * 3) / 2) {
    return false;
  }
  if (!video.ready()) {
    return true;
  }
  const frame = new VideoFrame(new Uint8Array(data, HEADER_BYTES), {
    format: "I420",
    codedWidth: width,
    codedHeight: height,
    timestamp: Number(view.getBigUint64(8, true)),
    colorSpace: COLOR_SPACE,
  });
  video.push(frame);
  return true;
}

function firstFrame(socket: WebSocket, video: VideoSink, audio: AudioSink | null): Promise<void> {
  return new Promise((resolve, reject) => {
    const timer = window.setTimeout(() => reject(new Error("Aucune image reçue de la capture native")), FIRST_FRAME_MS);
    const fail = () => {
      window.clearTimeout(timer);
      reject(new Error("La capture native s'est arrêtée"));
    };
    socket.onerror = fail;
    socket.onclose = fail;
    socket.onmessage = (event: MessageEvent<ArrayBuffer>) => {
      if (route(event.data, video, audio)) {
        window.clearTimeout(timer);
        socket.onmessage = (next: MessageEvent<ArrayBuffer>) => void route(next.data, video, audio);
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
  const ticket = readTicket(await invoke("start_native_capture", nativeRequest(choice, source)));
  let socket: WebSocket | null = null;
  let video: VideoSink | null = null;
  let audio: AudioSink | null = null;
  let finished = false;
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
    if (remote) {
      onended();
    }
  };
  const unload = () => void finish(false);
  window.addEventListener("pagehide", unload);
  try {
    video = generatorSink() ?? canvasSink(ticket.fps);
    audio = choice.audio && ticket.audio !== null ? await audioSink(ticket.audio) : null;
    const opened = new WebSocket(`ws://127.0.0.1:${ticket.port}${ticket.path}?token=${encodeURIComponent(ticket.token)}`);
    opened.binaryType = "arraybuffer";
    socket = opened;
    await firstFrame(opened, video, audio);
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
  return {
    stream: new MediaStream(tracks),
    ticket,
    retarget: (next) =>
      invoke<boolean>("configure_native_capture", { width: next.width, height: next.height, fps: next.fps }).catch(
        () => false,
      ),
    stop: () => finish(false),
  };
}
