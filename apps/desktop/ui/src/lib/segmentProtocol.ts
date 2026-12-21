export type SegmentRequest =
  | { type: "open"; loader: string; binary: string; model: string }
  | { type: "frame"; serial: number; stamp: number; frame: ImageBitmap }
  | { type: "close" };

export type SegmentReply =
  | { type: "ready" }
  | { type: "failed"; reason: string }
  | { type: "skipped"; serial: number }
  | { type: "mask"; serial: number; width: number; height: number; values: Float32Array; spentMs: number };
