export const REPLAY_SECONDS = 30;
export const REPLAY_SAMPLE_RATE = 48_000;
export const WAV_HEADER_BYTES = 44;

export type ReplayMix = { sampleRate: number; samples: Float32Array; sources: string[] };

type Track = { data: Int16Array; first: number; end: number };

function toPcm(value: number): number {
  const clamped = Math.max(-1, Math.min(1, value));
  return clamped < 0 ? Math.round(clamped * 0x8000) : Math.round(clamped * 0x7fff);
}

export class ReplayBuffer {
  readonly sampleRate: number;
  readonly capacity: number;
  private readonly tracks = new Map<string, Track>();
  private readonly epochs = new Map<string, number>();

  constructor(sampleRate: number = REPLAY_SAMPLE_RATE, seconds: number = REPLAY_SECONDS) {
    this.sampleRate = sampleRate;
    this.capacity = Math.max(1, Math.round(sampleRate * seconds));
  }

  epoch(source: string): number {
    return this.epochs.get(source) ?? 0;
  }

  sources(): string[] {
    return [...this.tracks.keys()];
  }

  has(source: string): boolean {
    return this.tracks.has(source);
  }

  write(source: string, epoch: number, frame: number, samples: ArrayLike<number>): boolean {
    if (epoch !== this.epoch(source) || samples.length === 0 || !Number.isFinite(frame) || frame < 0) {
      return false;
    }
    const start = Math.floor(frame);
    let track = this.tracks.get(source);
    if (track === undefined) {
      track = { data: new Int16Array(this.capacity), first: start, end: start };
      this.tracks.set(source, track);
    }
    const stop = start + samples.length;
    if (stop <= track.end) {
      return false;
    }
    if (start > track.end) {
      const gap = Math.min(start - track.end, this.capacity);
      for (let offset = 0; offset < gap; offset += 1) {
        track.data[(start - gap + offset) % this.capacity] = 0;
      }
    }
    const skip = Math.max(0, track.end - start);
    for (let index = skip; index < samples.length; index += 1) {
      track.data[(start + index) % this.capacity] = toPcm(samples[index] ?? 0);
    }
    track.end = stop;
    track.first = Math.max(track.first, stop - this.capacity);
    return true;
  }

  purge(source: string): number {
    const track = this.tracks.get(source);
    if (track !== undefined) {
      track.data.fill(0);
      this.tracks.delete(source);
    }
    const next = this.epoch(source) + 1;
    this.epochs.set(source, next);
    return next;
  }

  cut(source: string, start: number, length: number): Int16Array {
    const out = new Int16Array(Math.max(0, length));
    const track = this.tracks.get(source);
    if (track === undefined) {
      return out;
    }
    const from = Math.max(start, track.first, track.end - this.capacity);
    const until = Math.min(start + length, track.end);
    for (let frame = from; frame < until; frame += 1) {
      out[frame - start] = track.data[frame % this.capacity] ?? 0;
    }
    return out;
  }

  clear(): void {
    for (const source of [...this.tracks.keys()]) {
      this.purge(source);
    }
  }

  mix(): ReplayMix {
    let end = 0;
    for (const track of this.tracks.values()) {
      end = Math.max(end, track.end);
    }
    let start = end;
    for (const track of this.tracks.values()) {
      start = Math.min(start, Math.max(track.first, end - this.capacity));
    }
    const length = Math.max(0, end - start);
    const samples = new Float32Array(length);
    for (const track of this.tracks.values()) {
      const from = Math.max(track.first, start, track.end - this.capacity);
      for (let frame = from; frame < track.end; frame += 1) {
        samples[frame - start] = (samples[frame - start] ?? 0) + (track.data[frame % this.capacity] ?? 0) / 0x8000;
      }
    }
    let peak = 0;
    for (const value of samples) {
      peak = Math.max(peak, Math.abs(value));
    }
    if (peak > 1) {
      for (let index = 0; index < samples.length; index += 1) {
        samples[index] = (samples[index] ?? 0) / peak;
      }
    }
    return { sampleRate: this.sampleRate, samples, sources: this.sources() };
  }
}

export function encodeWav(samples: ArrayLike<number>, sampleRate: number): Uint8Array<ArrayBuffer> {
  const dataBytes = samples.length * 2;
  const bytes = new Uint8Array(WAV_HEADER_BYTES + dataBytes);
  const view = new DataView(bytes.buffer);
  const text = (offset: number, value: string): void => {
    for (let index = 0; index < value.length; index += 1) {
      view.setUint8(offset + index, value.charCodeAt(index));
    }
  };
  text(0, "RIFF");
  view.setUint32(4, 36 + dataBytes, true);
  text(8, "WAVE");
  text(12, "fmt ");
  view.setUint32(16, 16, true);
  view.setUint16(20, 1, true);
  view.setUint16(22, 1, true);
  view.setUint32(24, sampleRate, true);
  view.setUint32(28, sampleRate * 2, true);
  view.setUint16(32, 2, true);
  view.setUint16(34, 16, true);
  text(36, "data");
  view.setUint32(40, dataBytes, true);
  for (let index = 0; index < samples.length; index += 1) {
    view.setInt16(WAV_HEADER_BYTES + index * 2, toPcm(samples[index] ?? 0), true);
  }
  return bytes;
}

export function replayFileName(at: Date): string {
  const pad = (value: number): string => String(value).padStart(2, "0");
  return `replay-${at.getFullYear()}-${pad(at.getMonth() + 1)}-${pad(at.getDate())}-${pad(at.getHours())}${pad(at.getMinutes())}${pad(at.getSeconds())}.wav`;
}
