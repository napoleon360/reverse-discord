import { relayedCodec, unnamedCodec } from "./frameCrypto";
import type { FrameCodec, MediaKind } from "./frameCrypto";
import { FrameVault } from "./frameVault";
import type { EpochKeys, Opened, VaultCounts } from "./frameVault";

export type CipherOrder =
  | { type: "install"; keys: EpochKeys }
  | { type: "forget"; id: number }
  | { type: "grant"; id: number | null; lasts: number | null }
  | { type: "assign"; line: number; kind: MediaKind; user: string | null }
  | { type: "seal"; ticket: number; kind: MediaKind; bytes: Uint8Array }
  | { type: "open"; ticket: number; kind: MediaKind; user: string; bytes: Uint8Array }
  | { type: "ping" };

export type CipherNews =
  | { type: "ready" }
  | { type: "exhausted" }
  | { type: "pong" }
  | { type: "sealed"; ticket: number; bytes: Uint8Array | null }
  | { type: "opened"; ticket: number; opened: Opened }
  | { type: "counts"; counts: VaultCounts };

export type CipherLine = { line: number; side: "send" | "receive" };

type Assigned = { kind: MediaKind; user: string | null };

type EncodedFrame = {
  data: ArrayBuffer;
  type?: string;
  getMetadata(): { mimeType?: string };
};

type Transformer = {
  options: CipherLine;
  readable: ReadableStream<EncodedFrame>;
  writable: WritableStream<EncodedFrame>;
  sendKeyFrameRequest?: () => Promise<unknown>;
};

type CipherScope = {
  onmessage: ((event: MessageEvent<CipherOrder>) => void) | null;
  onrtctransform: ((event: { transformer: Transformer }) => void) | null;
  postMessage(message: CipherNews, transfer?: Transferable[]): void;
};

const COUNTS_MS = 1_000;
const KEYFRAME_MS = 1_000;
const CODECS: Record<string, FrameCodec> = {
  "audio/opus": "opus",
  "video/vp8": "vp8",
  "video/vp9": "vp9",
  "video/h264": "h264",
};

const scope = globalThis as unknown as CipherScope;
const lines = new Map<number, Assigned>();
const vault = new FrameVault(
  () => scope.postMessage({ type: "exhausted" }),
  () => performance.now(),
);
let told = "";

function codecOf(frame: EncodedFrame, kind: MediaKind): FrameCodec | null {
  const named = frame.getMetadata().mimeType?.toLowerCase();
  return named === undefined ? unnamedCodec(kind, new Uint8Array(frame.data)) : (CODECS[named] ?? null);
}

async function send(transformer: Transformer): Promise<void> {
  const { line } = transformer.options;
  await transformer.readable
    .pipeThrough(
      new TransformStream<EncodedFrame, EncodedFrame>({
        async transform(frame, controller) {
          const assigned = lines.get(line);
          const codec = assigned === undefined ? null : codecOf(frame, assigned.kind);
          const bytes = new Uint8Array(frame.data);
          const sealed =
            assigned === undefined || codec === null ? null : await vault.seal(assigned.kind, codec, bytes);
          if (sealed !== null) {
            frame.data = sealed.buffer;
            controller.enqueue(frame);
          }
        },
      }),
    )
    .pipeTo(transformer.writable);
}

async function receive(transformer: Transformer): Promise<void> {
  const { line } = transformer.options;
  let asked = 0;
  let broken = false;
  await transformer.readable
    .pipeThrough(
      new TransformStream<EncodedFrame, EncodedFrame>({
        async transform(frame, controller) {
          const assigned = lines.get(line);
          if (assigned === undefined || frame.data.byteLength === 0) {
            return;
          }
          const opened = await vault.open(assigned.kind, assigned.user, new Uint8Array(frame.data));
          if ("bytes" in opened) {
            broken = broken && frame.type === "delta";
            frame.data = opened.bytes.buffer;
            controller.enqueue(frame);
          } else if (opened.refused !== "replayed" && opened.refused !== "foreign") {
            broken = frame.type !== undefined;
          }
          const now = Date.now();
          if (broken && now - asked >= KEYFRAME_MS) {
            asked = now;
            void transformer.sendKeyFrameRequest?.().catch(() => undefined);
          }
        },
      }),
    )
    .pipeTo(transformer.writable);
}

async function seal(ticket: number, kind: MediaKind, frame: Uint8Array): Promise<void> {
  const bytes = await vault.seal(kind, relayedCodec(kind), frame).catch(() => null);
  scope.postMessage({ type: "sealed", ticket, bytes }, bytes === null ? [] : [bytes.buffer]);
}

async function open(ticket: number, kind: MediaKind, user: string, frame: Uint8Array): Promise<void> {
  const opened = await vault.open(kind, user, frame).catch((): Opened => ({ refused: "broken" }));
  scope.postMessage({ type: "opened", ticket, opened }, "bytes" in opened ? [opened.bytes.buffer] : []);
}

scope.onrtctransform = ({ transformer }) => {
  const flow = transformer.options.side === "send" ? send(transformer) : receive(transformer);
  void flow.catch(() => undefined);
};

scope.onmessage = ({ data }) => {
  if (data.type === "install") {
    void vault.install(data.keys);
  } else if (data.type === "forget") {
    vault.forget(data.id);
  } else if (data.type === "grant") {
    vault.grant(data.id, data.lasts);
  } else if (data.type === "seal") {
    void seal(data.ticket, data.kind, data.bytes);
  } else if (data.type === "open") {
    void open(data.ticket, data.kind, data.user, data.bytes);
  } else if (data.type === "ping") {
    scope.postMessage({ type: "pong" });
  } else {
    lines.set(data.line, { kind: data.kind, user: data.user });
  }
};

setInterval(() => {
  const counts = JSON.stringify(vault.counts);
  if (counts !== told) {
    told = counts;
    scope.postMessage({ type: "counts", counts: { ...vault.counts } });
  }
}, COUNTS_MS);

scope.postMessage({ type: "ready" });
