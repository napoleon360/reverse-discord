import { registerHooks } from "node:module";
import { mock } from "node:test";
import { get } from "svelte/store";
import type { HeardMedia } from "../../src/lib/handover.ts";
import type { AppState, VoicePresence } from "../../src/lib/store.ts";
import type { VideoChunk } from "../../src/lib/clips/ring.ts";
import { FakeStorage } from "./dom.ts";

export type Mark = number;

type Sent = { method: string; path: string; body: unknown };

export type FakeStream = MediaStream & { mark: Mark; stopped: boolean };

type Room = { closed: boolean; cipher: null; voices: Map<string, HeardMedia>; screens: Map<string, { video: HeardMedia | null; sound: HeardMedia | null }> };

const script = (source: string): string => `data:text/javascript,${encodeURIComponent(source)}`;

const WEBRTC = script(
  "export const heardVoices = (room) => room.voices; export const directVoices = heardVoices; export const watchedScreen = (room, userId) => room.screens.get(userId) ?? { video: null, sound: null }; export const setNormalization = () => undefined;",
);

const CAPTURE = script("export const startNativeShare = (choice, source, onended) => globalThis.rcordRig.capture(choice, source, onended); export const audioIssueText = String;");

const SESSION = (real: string): string =>
  script(
    `export * from ${JSON.stringify(real)}; export const beginBroadcast = async (source, capture, profile, adopt) => { const stream = await globalThis.rcordRig.broadcast(source, capture); if (stream !== null) { adopt(stream); } return stream !== null; };`,
  );

type Agreements = { voices: string[]; shares: string[]; channelId?: string; nonce?: string };

type Rig = {
  agreements: (known: Agreements) => Agreements | null;
  capture: (choice: unknown, source: unknown, onended: () => void) => Promise<unknown>;
  broadcast: (source: string, capture: (media: unknown) => Promise<MediaStream>) => Promise<MediaStream | null>;
};

export const rig: Rig = {
  agreements: (known) => known,
  capture: () => Promise.reject(new Error("no capture")),
  broadcast: () => Promise.resolve(null),
};

let clock = 1_000_000;
const nodes = new Set<FakeWorklet>();
const readers = new Set<{ stream: FakeStream; push: (frame: FakeFrame) => void }>();
export const encoders: FakeEncoder[] = [];
export const sent: Sent[] = [];
export const answers: { status: number }[] = [];

class FakeNode {
  readonly inputs: FakeNode[] = [];
  source: FakeStream | null = null;
  gain = { value: 1 };
  channelCount = 1;
  channelCountMode = "max";
  channelInterpretation = "speakers";

  connect(target: FakeNode): FakeNode {
    target.inputs.push(this);
    return target;
  }

  disconnect(): void {
    this.source = null;
    this.inputs.length = 0;
    if (this instanceof FakeWorklet) {
      nodes.delete(this);
    }
  }

  origin(): FakeStream | null {
    return this.source ?? this.inputs[0]?.origin() ?? null;
  }
}

class FakeWorklet extends FakeNode {
  readonly port: { onmessage: ((event: { data: unknown }) => void) | null } = { onmessage: null };

  constructor() {
    super();
    nodes.add(this);
  }
}

class FakeContext {
  readonly sampleRate: number;
  readonly destination = new FakeNode();
  readonly audioWorklet = { addModule: () => Promise.resolve() };

  constructor(options: { sampleRate: number }) {
    this.sampleRate = options.sampleRate;
  }

  createGain(): FakeNode {
    return new FakeNode();
  }

  createChannelSplitter(): FakeNode {
    return new FakeNode();
  }

  createMediaStreamSource(stream: FakeStream): FakeNode {
    const node = new FakeNode();
    node.source = stream;
    return node;
  }

  resume(): Promise<void> {
    return Promise.resolve();
  }

  close(): Promise<void> {
    return Promise.resolve();
  }
}

class FakeFrame {
  readonly displayWidth = 1_280;
  readonly displayHeight = 720;
  readonly mark: Mark;
  readonly timestamp: number;

  constructor(source: { mark: Mark }, options: { timestamp: number }) {
    this.mark = source.mark;
    this.timestamp = options.timestamp;
  }

  close(): void {
    return undefined;
  }
}

class FakeCanvas {
  width: number;
  height: number;
  mark: Mark = 0;

  constructor(width: number, height: number) {
    this.width = width;
    this.height = height;
  }

  getContext(): unknown {
    return {
      drawImage: (frame: FakeFrame) => {
        this.mark = frame.mark;
      },
      fillRect: () => undefined,
      clearRect: () => {
        this.mark = 0;
      },
    };
  }
}

class FakeEncoder {
  static held = false;
  state = "unconfigured";
  encodeQueueSize = 0;
  private readonly output: (chunk: unknown) => void;
  private readonly waiting: (() => void)[] = [];

  static isConfigSupported(): Promise<{ supported: boolean }> {
    return Promise.resolve({ supported: true });
  }

  constructor(init: { output: (chunk: unknown) => void }) {
    this.output = init.output;
    encoders.push(this);
  }

  configure(): void {
    this.state = "configured";
  }

  encode(frame: FakeFrame, options: { keyFrame?: boolean } = {}): void {
    const { mark, timestamp } = frame;
    const emit = (): void =>
      this.output({
        type: options.keyFrame === true ? "key" : "delta",
        timestamp,
        byteLength: 64,
        copyTo: (target: Uint8Array) => target.fill(mark),
      });
    if (FakeEncoder.held) {
      this.waiting.push(emit);
    } else {
      emit();
    }
  }

  release(): void {
    this.waiting.splice(0).forEach((emit) => emit());
  }

  close(): void {
    this.state = "closed";
  }
}

class FakeProcessor {
  readonly readable: { getReader: () => { read: () => Promise<{ done: boolean; value?: FakeFrame }>; cancel: () => Promise<void> } };

  constructor(init: { track: { stream: FakeStream } }) {
    const queue: FakeFrame[] = [];
    let wake: (() => void) | null = null;
    let over = false;
    const entry = {
      stream: init.track.stream,
      push: (frame: FakeFrame) => {
        queue.push(frame);
        wake?.();
      },
    };
    readers.add(entry);
    this.readable = {
      getReader: () => ({
        read: async () => {
          while (queue.length === 0 && !over) {
            await new Promise<void>((resolve) => {
              wake = resolve;
            });
          }
          const value = queue.shift();
          return value === undefined ? { done: true } : { done: false, value };
        },
        cancel: async () => {
          over = true;
          readers.delete(entry);
          wake?.();
        },
      }),
    };
  }
}

export function holdEncoders(held: boolean): void {
  FakeEncoder.held = held;
  if (!held) {
    encoders.forEach((encoder) => encoder.release());
  }
}

export function stream(mark: Mark, options: { sound?: boolean; surface?: string } = {}): FakeStream {
  const made = { mark, stopped: false } as FakeStream;
  const track = { readyState: "live", stream: made, getSettings: () => ({ displaySurface: options.surface ?? "browser" }), getCaptureHandle: () => null, addEventListener: () => undefined };
  return Object.assign(made, {
    getVideoTracks: () => [track],
    getAudioTracks: () => (options.sound === true ? [{}] : []),
  }) as unknown as FakeStream;
}

export async function settle(): Promise<void> {
  for (let turn = 0; turn < 12; turn += 1) {
    await Promise.resolve();
  }
}

export async function pass(ms: number, step = 50): Promise<void> {
  for (let spent = 0; spent < ms; spent += step) {
    clock += step;
    const frames = Math.round((step * 48_000) / 1_000);
    const first = Math.round(((clock - step) * 48_000) / 1_000);
    for (const node of [...nodes]) {
      const source = node.origin();
      if (source !== null && !source.stopped) {
        node.port.onmessage?.({ data: { frame: first, samples: new Float32Array(frames).fill(source.mark / 256) } });
      }
    }
    for (const reader of [...readers]) {
      if (!reader.stream.stopped) {
        reader.push(new FakeFrame(reader.stream, { timestamp: clock * 1_000 }));
      }
    }
    mock.timers.tick(step);
    await settle();
  }
}

export function marksOf(video: readonly VideoChunk[]): Set<Mark> {
  return new Set(video.flatMap((chunk) => [...new Set(chunk.data)]));
}

export function room(): Room {
  return { closed: false, cipher: null, voices: new Map(), screens: new Map() };
}

export function presence(patch: Partial<VoicePresence> = {}): VoicePresence {
  return {
    guildId: "7",
    channelId: "70",
    muted: false,
    deafened: false,
    serverMuted: false,
    serverDeafened: false,
    streaming: false,
    video: false,
    since: null,
    ...patch,
  };
}

export async function openRig(): Promise<{
  control: typeof import("../../src/lib/clips/control.ts");
  store: typeof import("../../src/lib/store.ts");
  prefs: typeof import("../../src/lib/activityPrefs.ts");
  state: typeof import("../../src/lib/clipState.ts");
  toasts: typeof import("../../src/lib/panels.ts");
  late: typeof import("../../src/lib/lateActions.ts");
  addons: typeof import("../../src/lib/voiceAddons.ts");
  session: typeof import("../../src/lib/voiceSession.ts");
}> {
  Object.assign(globalThis, { rcordRig: rig });
  const doubles: [string, string, string][] = [
    ["../webrtc", "/clips/control.ts", WEBRTC],
    ["./webrtc", "/voiceAddons.ts", WEBRTC],
    ["./webrtc", "/replayControl.ts", WEBRTC],
    ["./desktopCapture", "/lateActions.ts", CAPTURE],
    ["./voiceSession", "/lateActions.ts", SESSION(new URL("../../src/lib/voiceSession.ts", import.meta.url).href)],
  ];
  registerHooks({
    resolve(specifier, context, next) {
      const double = doubles.find(([wanted, parent]) => specifier === wanted && context.parentURL?.endsWith(parent) === true);
      if (double !== undefined) {
        return { url: double[2], format: "module", shortCircuit: true };
      }
      if (specifier.startsWith(".") && !/\.[a-z]+$/.test(specifier) && context.parentURL?.includes("/src/lib/") === true) {
        return next(`${specifier}.ts`, context);
      }
      return next(specifier, context);
    },
  });
  mock.timers.enable({ apis: ["setTimeout", "setInterval", "Date"], now: clock });
  const define = (name: string, value: unknown): void => {
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value });
  };
  define("performance", { now: () => clock });
  define("localStorage", new FakeStorage());
  define("AudioContext", FakeContext);
  define("AudioWorkletNode", FakeWorklet);
  define("MediaStreamTrackProcessor", FakeProcessor);
  define("VideoEncoder", FakeEncoder);
  define("VideoDecoder", FakeEncoder);
  define("AudioEncoder", FakeEncoder);
  define("AudioData", class {});
  define("VideoFrame", FakeFrame);
  define("OffscreenCanvas", FakeCanvas);
  define("fetch", (url: string, init: { method: string; body?: string }) => {
    const path = new URL(url, "https://example.org").pathname;
    sent.push({ method: init.method, path, body: init.body === undefined ? null : JSON.parse(init.body) });
    if (path.endsWith("/voice/agreements")) {
      queueMicrotask(() => answerAgreements((sent.at(-1)?.body as { nonce: string }).nonce));
    }
    const answer = answers.shift() ?? { status: 200 };
    return Promise.resolve(new Response("{}", { status: answer.status, headers: { "content-type": "application/json" } }));
  });
  const [control, store, prefs, state, toasts, late, addons, session] = await Promise.all([
    import("../../src/lib/clips/control.ts"),
    import("../../src/lib/store.ts"),
    import("../../src/lib/activityPrefs.ts"),
    import("../../src/lib/clipState.ts"),
    import("../../src/lib/panels.ts"),
    import("../../src/lib/lateActions.ts"),
    import("../../src/lib/voiceAddons.ts"),
    import("../../src/lib/voiceSession.ts"),
  ]);
  const answerAgreements = (nonce: string): void => {
    const { voice, voiceStates } = get(store.app);
    const agreeing = (consents: (presence: VoicePresence) => boolean): string[] =>
      Object.entries(voiceStates).flatMap(([userId, presence]) => (presence.channelId === voice.channelId && consents(presence) ? [userId] : []));
    const told = rig.agreements({
      voices: agreeing((presence) => presence.allowReplay === true),
      shares: agreeing((presence) => presence.allowClips === true),
    });
    if (told !== null) {
      toasts.relayDispatch("VOICE_AGREEMENTS", {
        channel_id: told.channelId ?? voice.channelId,
        nonce: told.nonce ?? nonce,
        voice_replay: told.voices,
        stream_clips: told.shares,
      });
    }
  };
  return { control, store, prefs, state, toasts, late, addons, session };
}

export type { AppState, Room };
