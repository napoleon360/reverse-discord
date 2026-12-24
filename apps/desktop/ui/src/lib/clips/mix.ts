export const CLIP_SAMPLE_RATE = 48_000;
export const LEVEL_FLOOR = 0.004;

export type Pcm = { left: Int16Array; right: Int16Array };

export type Mixed = { left: Float32Array<ArrayBuffer>; right: Float32Array<ArrayBuffer> };

export function samplesOf(ms: number, rate: number = CLIP_SAMPLE_RATE): number {
  return Math.max(0, Math.round((ms * rate) / 1_000));
}

export function mixTracks(
  tracks: readonly { pcm: Pcm; gain: number }[],
  start: number,
  length: number,
): Mixed {
  const left = new Float32Array(length);
  const right = new Float32Array(length);
  for (const { pcm, gain } of tracks) {
    const scale = gain / 0x8000;
    const until = Math.min(length, pcm.left.length - start);
    for (let index = Math.max(0, -start); index < until; index += 1) {
      left[index] = (left[index] ?? 0) + (pcm.left[start + index] ?? 0) * scale;
      right[index] = (right[index] ?? 0) + (pcm.right[start + index] ?? 0) * scale;
    }
  }
  let peak = 1;
  for (let index = 0; index < length; index += 1) {
    peak = Math.max(peak, Math.abs(left[index] ?? 0), Math.abs(right[index] ?? 0));
  }
  if (peak > 1) {
    for (let index = 0; index < length; index += 1) {
      left[index] = (left[index] ?? 0) / peak;
      right[index] = (right[index] ?? 0) / peak;
    }
  }
  return { left, right };
}

export function audible(samples: Int16Array): boolean {
  const floor = LEVEL_FLOOR * 0x8000;
  let loud = 0;
  for (let index = 0; index < samples.length; index += 8) {
    if (Math.abs(samples[index] ?? 0) > floor) {
      loud += 1;
      if (loud > 60) {
        return true;
      }
    }
  }
  return false;
}

export function levels(mixed: Mixed, bars: number): number[] {
  const length = mixed.left.length;
  if (length === 0 || bars <= 0) {
    return [];
  }
  const step = length / bars;
  return Array.from({ length: bars }, (_, bar) => {
    const from = Math.floor(bar * step);
    const to = Math.max(from + 1, Math.floor((bar + 1) * step));
    let sum = 0;
    let counted = 0;
    for (let index = from; index < to; index += 4) {
      const value = Math.max(Math.abs(mixed.left[index] ?? 0), Math.abs(mixed.right[index] ?? 0));
      sum += value * value;
      counted += 1;
    }
    return Math.min(1, Math.sqrt(sum / counted) * 3);
  });
}
