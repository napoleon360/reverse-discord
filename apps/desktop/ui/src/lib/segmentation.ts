import { BudgetWatch, FRAME_BUDGET_MS } from "./cameraBudget";
import type { BudgetLoad, BudgetVerdict } from "./cameraBudget";
import type { SegmentReply, SegmentRequest } from "./segmentProtocol";

export const SEGMENT_WIDTH = 256;
export const SEGMENT_HEIGHT = 144;
const OPEN_TIMEOUT_MS = 20_000;
export const STALL_MS = 3000;

export type SegmentMask = { values: Float32Array; width: number; height: number };

export type SegmenterEvents = {
  onReady: () => void;
  onFailed: (reason: string) => void;
  onMask: (mask: SegmentMask, verdict: BudgetVerdict, load: BudgetLoad | null) => void;
};

function assetUrls(): { loader: string; binary: string; model: string } {
  return {
    loader: new URL("../../node_modules/@mediapipe/tasks-vision/wasm/vision_wasm_internal.js", import.meta.url).href,
    binary: new URL("../../node_modules/@mediapipe/tasks-vision/wasm/vision_wasm_internal.wasm", import.meta.url).href,
    model: new URL("./camera/selfie_segmenter_landscape.tflite", import.meta.url).href,
  };
}

export class Segmenter {
  private readonly worker: Worker;
  private readonly events: SegmenterEvents;
  readonly budget = new BudgetWatch(FRAME_BUDGET_MS);
  private ready = false;
  private closed = false;
  private serial = 0;
  private inFlight: { serial: number; sentAt: number } | null = null;
  private lastSent = 0;
  private lastMask: number | null = null;
  private readonly openTimer: ReturnType<typeof setTimeout>;

  constructor(events: SegmenterEvents) {
    this.events = events;
    this.worker = new Worker(new URL("./segmentWorker.ts", import.meta.url));
    this.worker.onmessage = (event: MessageEvent<SegmentReply>) => this.receive(event.data);
    this.worker.onerror = (event) => {
      event.preventDefault();
      this.fail("worker");
    };
    this.openTimer = setTimeout(() => {
      if (!this.ready) {
        this.fail("timeout");
      }
    }, OPEN_TIMEOUT_MS);
    this.send({ type: "open", ...assetUrls() });
  }

  private send(message: SegmentRequest, transfer: Transferable[] = []): void {
    this.worker.postMessage(message, transfer);
  }

  private fail(reason: string): void {
    if (this.closed) {
      return;
    }
    this.close();
    this.events.onFailed(reason);
  }

  private receive(reply: SegmentReply): void {
    if (this.closed) {
      return;
    }
    if (reply.type === "ready") {
      clearTimeout(this.openTimer);
      this.ready = true;
      this.lastMask = performance.now();
      this.events.onReady();
      return;
    }
    if (reply.type === "failed") {
      this.fail(reply.reason);
      return;
    }
    if (this.inFlight === null || reply.serial !== this.inFlight.serial) {
      return;
    }
    const now = performance.now();
    const spent = now - this.inFlight.sentAt;
    this.inFlight = null;
    if (reply.type === "mask") {
      this.lastMask = now;
      const verdict = this.budget.record(spent, now);
      this.events.onMask({ values: reply.values, width: reply.width, height: reply.height }, verdict, this.budget.load());
    }
  }

  get live(): boolean {
    return this.ready && !this.closed;
  }

  offer(source: CanvasImageSource, now: number): BudgetVerdict {
    if (!this.live) {
      return "ok";
    }
    if (this.lastMask !== null && now - this.lastMask > STALL_MS) {
      this.fail("stalled");
      return "ok";
    }
    if (this.inFlight !== null) {
      return this.budget.stalled(this.inFlight.sentAt, now) === "fallback" ? "fallback" : "ok";
    }
    if (now - this.lastSent < FRAME_BUDGET_MS || typeof createImageBitmap !== "function") {
      return "ok";
    }
    this.lastSent = now;
    this.serial += 1;
    const serial = this.serial;
    this.inFlight = { serial, sentAt: now };
    void createImageBitmap(source as ImageBitmapSource, {
      resizeWidth: SEGMENT_WIDTH,
      resizeHeight: SEGMENT_HEIGHT,
      resizeQuality: "low",
    })
      .then((frame) => {
        if (this.closed) {
          frame.close();
          return;
        }
        this.send({ type: "frame", serial, stamp: now, frame }, [frame]);
      })
      .catch(() => {
        if (this.inFlight?.serial === serial) {
          this.inFlight = null;
        }
      });
    return "ok";
  }

  close(): void {
    if (this.closed) {
      return;
    }
    this.closed = true;
    clearTimeout(this.openTimer);
    try {
      this.worker.postMessage({ type: "close" } satisfies SegmentRequest);
    } catch {
      this.worker.terminate();
      return;
    }
    setTimeout(() => this.worker.terminate(), 500);
  }
}
