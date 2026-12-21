import { ImageSegmenter } from "@mediapipe/tasks-vision";
import type { MPMask } from "@mediapipe/tasks-vision";
import type { SegmentReply, SegmentRequest } from "./segmentProtocol";

type Scope = {
  onmessage: ((event: MessageEvent<SegmentRequest>) => void) | null;
  postMessage: (message: SegmentReply, transfer?: Transferable[]) => void;
};

const scope = self as unknown as Scope;
const report = console.error.bind(console);
console.error = (...parts: unknown[]) => {
  if (typeof parts[0] === "string" && /^(INFO|I\d{4}|W\d{4}):?\s/.test(parts[0])) {
    console.debug(...parts);
    return;
  }
  report(...parts);
};
let segmenter: ImageSegmenter | null = null;
let lastStamp = 0;

function reply(message: SegmentReply, transfer: Transferable[] = []): void {
  scope.postMessage(message, transfer);
}

async function open(request: Extract<SegmentRequest, { type: "open" }>): Promise<void> {
  try {
    segmenter = await ImageSegmenter.createFromOptions(
      { wasmLoaderPath: request.loader, wasmBinaryPath: request.binary },
      {
        baseOptions: { modelAssetPath: request.model, delegate: "CPU" },
        runningMode: "VIDEO",
        outputConfidenceMasks: true,
        outputCategoryMask: false,
      },
    );
    reply({ type: "ready" });
  } catch (error) {
    reply({ type: "failed", reason: error instanceof Error ? error.name : "open" });
  }
}

function confidence(masks: MPMask[] | undefined): MPMask | null {
  if (masks === undefined || masks.length === 0) {
    return null;
  }
  return masks.length > 1 ? masks[1] : masks[0];
}

function segment(request: Extract<SegmentRequest, { type: "frame" }>): void {
  const frame = request.frame;
  if (segmenter === null) {
    frame.close();
    reply({ type: "skipped", serial: request.serial });
    return;
  }
  const started = performance.now();
  const stamp = Math.max(lastStamp + 1, Math.round(request.stamp));
  lastStamp = stamp;
  try {
    const result = segmenter.segmentForVideo(frame, stamp);
    const mask = confidence(result.confidenceMasks);
    if (mask === null) {
      result.close();
      reply({ type: "skipped", serial: request.serial });
      return;
    }
    const values = Float32Array.from(mask.getAsFloat32Array());
    const width = mask.width;
    const height = mask.height;
    result.close();
    reply(
      { type: "mask", serial: request.serial, width, height, values, spentMs: performance.now() - started },
      [values.buffer],
    );
  } catch (error) {
    reply({ type: "failed", reason: error instanceof Error ? error.name : "segment" });
  } finally {
    frame.close();
  }
}

scope.onmessage = (event) => {
  const request = event.data;
  if (request.type === "open") {
    void open(request);
  } else if (request.type === "frame") {
    segment(request);
  } else if (request.type === "close") {
    segmenter?.close();
    segmenter = null;
  }
};
