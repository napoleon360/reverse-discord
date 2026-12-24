export type VideoChunk = { key: boolean; at: number; data: Uint8Array };

export const RING_BYTES_MAX = 64 * 1024 * 1024;

export class VideoRing {
  readonly spanMs: number;
  readonly maxBytes: number;
  private chunks: VideoChunk[] = [];
  private held = 0;

  constructor(seconds: number, maxBytes: number = RING_BYTES_MAX) {
    this.spanMs = seconds * 1_000;
    this.maxBytes = maxBytes;
  }

  get bytes(): number {
    return this.held;
  }

  get size(): number {
    return this.chunks.length;
  }

  coveredMs(now: number): number {
    const first = this.chunks[0];
    return first === undefined ? 0 : Math.max(0, now - first.at);
  }

  push(chunk: VideoChunk): boolean {
    const last = this.chunks[this.chunks.length - 1];
    if ((last === undefined && !chunk.key) || (last !== undefined && chunk.at <= last.at)) {
      return false;
    }
    this.chunks.push(chunk);
    this.held += chunk.data.byteLength;
    this.trim(chunk.at);
    return this.chunks.length > 0;
  }

  trim(now: number): void {
    for (;;) {
      const next = this.chunks.findIndex((chunk, index) => index > 0 && chunk.key);
      const heavy = this.held > this.maxBytes;
      if (next === -1) {
        if (heavy) {
          this.clear();
        }
        return;
      }
      const expired = (this.chunks[next]?.at ?? now) <= now - this.spanMs;
      if (!expired && !heavy) {
        return;
      }
      for (const chunk of this.chunks.splice(0, next)) {
        this.held -= chunk.data.byteLength;
      }
    }
  }

  since(from: number): VideoChunk[] {
    const start = this.chunks.findIndex((chunk) => chunk.key && chunk.at >= from);
    return start === -1 ? [] : this.chunks.slice(start);
  }

  clear(): void {
    for (const chunk of this.chunks) {
      chunk.data.fill(0);
    }
    this.chunks = [];
    this.held = 0;
  }
}
