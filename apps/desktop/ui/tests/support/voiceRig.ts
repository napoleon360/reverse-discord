import { readFileSync } from "node:fs";
import { registerHooks } from "node:module";
import { mock } from "node:test";
import { get } from "svelte/store";
import { FakeStorage } from "./dom.ts";

type Track = { kind: string; readyState: "live" | "ended"; stop: () => void; end: () => void; addEventListener: EventTarget["addEventListener"] };

export type Capture = MediaStream & { live: () => boolean; end: () => void };

export type Step = "seat" | "answer" | "joining" | "capture" | "agreement" | "request" | "publication" | "sound";

type Published = { place: string; source: string; live: boolean };

type Request = { method: string; path: string; body: Record<string, unknown> | null; status: number };

const script = (source: string): string => `data:text/javascript,${encodeURIComponent(source)}`;

const names = [...readFileSync(new URL("../../src/lib/webrtc.ts", import.meta.url), "utf8").matchAll(/^export (?:async )?function (\w+)/gm)].map(([, name]) => name);

const MEDIA = script(names.map((name) => `export const ${name} = (...input) => globalThis.rcordVoice.media.${name}?.(...input);`).join("\n"));

const DOUBLES: [string, string, string][] = [
  ["./webrtc", "/store.ts", MEDIA],
  ["./relay/session", "/store.ts", script("export class RelaySession { wake() {} close() {} }")],
  ["./transfers", "/store.ts", script("export const abandonTransfers = () => globalThis.rcordVoice.abandon?.();")],
  ["./voiceAddons", "/voiceSession.ts", script("export const attachVoice = () => undefined;")],
  ["./unsealedGate", "/voiceSession.ts", script("export const askUnsealed = (id) => globalThis.rcordVoice.ask(id);")],
  ["./voiceSeal", "/voiceSession.ts", script("export const openCipher = async (id, onBroken) => ({ broken: onBroken, close() {} });")],
  ["./voiceMls", "/voiceSession.ts", script("export const startMls = () => undefined, stopMls = () => undefined;")],
  ["./audio/soundLoader", "/store.ts", script("export const playSound = (id) => globalThis.rcordVoice.sounds.push(id) > 0; export const installAudioUnlock = () => undefined, previewSound = async () => true, setCalmSounds = () => undefined, startLoop = () => undefined, stopLoop = () => undefined;")],
  ["./voiceAddons", "/lateActions.ts", script('export const releaseShare = () => globalThis.rcordVoice.reach("agreement");')],
  ["./streamPreview", "/lateActions.ts", script("export const startPreviewPublisher = () => () => undefined;")],
  ["./desktopCapture", "/lateActions.ts", script("export const startNativeShare = (choice, source, onended) => globalThis.rcordVoice.native(onended); export const audioIssueText = String;")],
];

export const published: Published[] = [];
export const captures: Capture[] = [];
export const requests: Request[] = [];
export const sounds: string[] = [];
export const asked: string[] = [];

const held = new Map<Step, { reached: () => void; release: Promise<void> }>();

export type Hold = { reached: Promise<void>; release: () => void };

export function hold(step: Step): Hold {
  const reached = Promise.withResolvers<void>();
  const release = Promise.withResolvers<void>();
  held.set(step, { reached: reached.resolve, release: release.promise });
  return { reached: reached.promise, release: release.resolve };
}

async function reach(step: Step): Promise<void> {
  const stop = held.get(step);
  held.delete(step);
  if (stop !== undefined) {
    stop.reached();
    await stop.release;
  }
}

function track(kind: string): Track {
  const target = new EventTarget();
  const made: Track = {
    kind,
    readyState: "live",
    stop: () => void (made.readyState = "ended"),
    end: () => {
      made.readyState = "ended";
      target.dispatchEvent(new Event("ended"));
    },
    addEventListener: target.addEventListener.bind(target),
  };
  return made;
}

function capture(...kinds: string[]): Capture {
  const tracks = kinds.map(track);
  const made = {
    getTracks: () => tracks,
    getVideoTracks: () => tracks.filter((entry) => entry.kind === "video"),
    getAudioTracks: () => tracks.filter((entry) => entry.kind === "audio"),
    live: () => tracks.some((entry) => entry.readyState === "live"),
    end: () => tracks.forEach((entry) => entry.end()),
  } as unknown as Capture;
  captures.push(made);
  return made;
}

function stopped(stream: MediaStream | null): void {
  stream?.getTracks().forEach((entry) => entry.stop());
}

type Connection = { mode: string; closed: boolean; place: string; microphone: null; fail: (failure: Error) => void };

export const connections: Connection[] = [];
export const silence: { tell: (text: string) => void } = { tell: () => undefined };

let place = "";
let seat: string | null = null;
let wayBack: string | null = null;

export const link: { status: string; gateway: boolean } = { status: "connected", gateway: true };

export const server: { relays: boolean; spawns: string | null; closes: string | null; interrupts: Promise<void> | null; encrypts: boolean; agrees: boolean } = { relays: false, spawns: null, closes: null, interrupts: null, encrypts: false, agrees: false };

const media = {
  joinVoice: async (options: { onSfuFailure: Connection["fail"]; onLinkStatus: (status: string) => void }): Promise<Connection> => {
    const connection = { mode: "sfu", closed: false, place, microphone: null, fail: options.onSfuFailure };
    connections.push(connection);
    await reach("joining");
    if (seat !== connection.place && !server.relays) {
      connection.closed = true;
      throw new Error("the relay refuses a person without a seat");
    }
    options.onLinkStatus(link.status);
    return connection;
  },
  leaveVoice: (connection: Connection) => void (connection.closed = true),
  hasMicrophone: () => true,
  supportsVideo: () => true,
  voicePeerIds: () => [],
  readQuality: async () => null,
  watchSpeaking: () => null,
  stopStream: stopped,
  captureScreen: async (...[, , , options]: [unknown, unknown, unknown, { onSilence?: (text: string) => void }?]) => {
    silence.tell = (text) => options?.onSilence?.(text);
    await reach("capture");
    return capture("video", "audio");
  },
  captureCamera: async () => {
    await reach("capture");
    return capture("video");
  },
  publishVideo: async (connection: Connection, source: string, picture: Track | null) => {
    if (connection.closed) {
      return false;
    }
    published.push({ place: connection.place, source, live: picture?.readyState === "live" });
    if (picture !== null) {
      await reach("publication");
    }
    return true;
  },
  publishScreenAudio: async (connection: Connection, sound: Track | null) => {
    if (connection.closed) {
      return false;
    }
    published.push({ place: connection.place, source: "sound", live: sound?.readyState === "live" });
    if (sound !== null) {
      await reach("sound");
    }
    return true;
  },
};

async function native(onended: () => void): Promise<unknown> {
  await reach("capture");
  const stream = capture("video", "audio");
  stream.getVideoTracks()[0]?.addEventListener("ended", onended);
  return { stream, source: { kind: "window", id: "1" }, ticket: { isolated: true, audio: null }, audioIssue: null, stop: async () => stopped(stream) };
}

class Socket {
  static readonly OPEN = 1;
  static last: Socket | null = null;
  readonly readyState = 1;
  onmessage: ((event: { data: string }) => void) | null = null;
  onclose: ((event: { code: number }) => void) | null = null;

  constructor() {
    Socket.last = this;
  }

  send(frame: string): void {
    if (link.gateway && JSON.parse(frame).op === 1) {
      this.onmessage?.({ data: JSON.stringify({ op: 11 }) });
    }
  }

  close(): void {
    this.onclose?.({ code: 1_000 });
  }
}

export function decide(channelId: string | null): void {
  seat = channelId;
  wayBack = channelId;
}

export async function reconnect(meanwhile: () => void = () => undefined): Promise<void> {
  const cut = Socket.last;
  cut?.onclose?.({ code: 1_006 });
  for (let second = 0; second < 60 && Socket.last === cut; second += 1) {
    mock.timers.tick(1_000);
    await turns(3);
  }
  meanwhile();
  dispatch("RESUMED", {});
  await turns();
}

export function dispatch(event: string, payload: Record<string, unknown>): void {
  if (event === "VOICE_STATE_UPDATE" && payload.user_id === "1") {
    decide(payload.channel_id === null ? null : String(payload.channel_id));
  } else if (event === "VOICE_RIGHTS_UPDATE" && payload.status === "ended") {
    decide(null);
  } else if (event === "VOICE_RIGHTS_UPDATE" && payload.status === "suspended") {
    seat = null;
  }
  Socket.last?.onmessage?.({ data: JSON.stringify({ op: 0, t: event, s: null, d: payload }) });
}

type Refusal = { refused: number; code: number; message: string };

const refusal = (refused: number, code: number, message: string): Refusal => ({ refused, code, message });

const isRefusal = (told: unknown): told is Refusal => typeof told === "object" && told !== null && "refused" in told;

async function answer(method: string, path: string, body: Record<string, unknown> | null): Promise<unknown> {
  if (path.endsWith("/voice/join")) {
    if (body?.returning === true && server.interrupts !== null) {
      await server.interrupts;
      return refusal(503, 50005, "voice rights cannot be read");
    }
    if (body?.returning === true && wayBack === null) {
      return refusal(409, 40159, "this voice seat was ended");
    }
    if (body?.channel_id === server.closes) {
      return refusal(403, 50013, "missing permissions");
    }
    const direct = body?.dm_id;
    const guild = direct === undefined ? "7" : null;
    place = body?.returning === true && wayBack !== null ? wayBack : (server.spawns ?? String(direct ?? body?.channel_id));
    await reach("seat");
    dispatch("VOICE_STATE_UPDATE", { user_id: "1", guild_id: guild, dm_id: direct, channel_id: place });
    await reach("answer");
    return { guild_id: guild, channel_id: place, mode: "sfu", token: "t", endpoint: null, ssrc: 1, participants: [], ice_servers: [], encrypted: server.encrypts };
  }
  if (path.endsWith("/voice/leave")) {
    decide(null);
  }
  if (path.endsWith("/voice/state")) {
    if (seat === null) {
      return refusal(400, 0, "join a voice channel first");
    }
    if (body?.self_stream === true || body?.self_video === true) {
      await reach("request");
    }
  }
  return method === "GET" ? [] : {};
}

export async function turns(count = 30): Promise<void> {
  for (let turn = 0; turn < count; turn += 1) {
    await new Promise((resolve) => setImmediate(resolve));
  }
}

export const tabs = new Set<Tab>();

export class Tab {
  onmessage: ((event: { data: unknown }) => void) | null = null;
  readonly heard: unknown[] = [];

  constructor() {
    tabs.add(this);
  }

  postMessage(data: unknown): void {
    for (const tab of [...tabs].filter((entry) => entry !== this)) {
      tab.heard.push(data);
      tab.onmessage?.({ data });
    }
  }

  close(): void {
    tabs.delete(this);
  }
}

export async function openVoiceRig(): Promise<{
  store: typeof import("../../src/lib/store.ts");
  late: typeof import("../../src/lib/lateActions.ts");
  shared: typeof import("../../src/lib/sharedActions.ts");
  session: typeof import("../../src/lib/voiceSession.ts");
}> {
  const ask = async (channelId: string): Promise<boolean> => {
    asked.push(channelId);
    return server.agrees;
  };
  Object.assign(globalThis, { rcordVoice: { media, native, reach, sounds, ask } });
  registerHooks({
    resolve(specifier, context, next) {
      const double = DOUBLES.find(([wanted, parent]) => specifier === wanted && context.parentURL?.endsWith(parent) === true);
      if (double !== undefined) {
        return { url: double[2], format: "module", shortCircuit: true };
      }
      if (specifier.startsWith(".") && !/\.[a-z]+$/.test(specifier) && context.parentURL?.includes("/src/lib/") === true) {
        return next(`${specifier}.ts`, context);
      }
      return next(specifier, context);
    },
  });
  mock.timers.enable({ apis: ["setTimeout", "setInterval"] });
  const define = (name: string, value: unknown): void => {
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value });
  };
  define("localStorage", new FakeStorage());
  define("WebSocket", Socket);
  define("RTCPeerConnection", class {});
  define("BroadcastChannel", Tab);
  define("fetch", async (url: string, init: { method?: string; body?: string } = {}) => {
    const { pathname } = new URL(url, "https://example.org");
    const method = init.method ?? "GET";
    const body = init.body === undefined ? null : JSON.parse(init.body);
    const entry: Request = { method, path: pathname, body, status: 0 };
    requests.push(entry);
    const told = await answer(method, pathname, body);
    entry.status = isRefusal(told) ? told.refused : 200;
    return new Response(JSON.stringify(told), {
      status: entry.status,
      headers: { "content-type": "application/json" },
    });
  });
  const [store, late, shared, session, api] = await Promise.all([
    import("../../src/lib/store.ts"),
    import("../../src/lib/lateActions.ts"),
    import("../../src/lib/sharedActions.ts"),
    import("../../src/lib/voiceSession.ts"),
    import("../../src/lib/api.ts"),
  ]);
  api.configure({ baseUrl: "https://example.org", token: "t" });
  return { store, late, shared, session };
}

export async function enter(store: typeof import("../../src/lib/store.ts"), channelId: string): Promise<void> {
  const { app } = store;
  if (get(app).user === null) {
    await store.startSession("t", { id: "1", username: "alice" } as never);
    dispatch("READY", { session_id: "s", user: { id: "1", username: "alice" } });
    await turns();
  }
  app.update((state) => ({ ...state, activeGuildId: "7", voiceChannelId: channelId }));
  await store.connectVoice();
  await turns();
}
