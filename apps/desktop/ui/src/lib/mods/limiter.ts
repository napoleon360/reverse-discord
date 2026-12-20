export const CEILING_DBTP = -1;
export const CEILING = 10 ** (CEILING_DBTP / 20);
export const LOOKAHEAD_S = 0.0015;
export const RELEASE_S = 0.08;
export const LOUDNESS_TARGET_DB = -20;
export const LOUDNESS_BLOCK_S = 0.05;
export const LOUDNESS_FLOOR_DB = -60;
export const LOUDNESS_RELATIVE_DB = 20;
export const GAIN_MIN_DB = -24;
export const GAIN_MAX_DB = 12;

export type LimitReport = { peakBefore: number; peakAfter: number; reductionDb: number };

function interpolated(x: Float32Array, i: number, t: number): number {
  const p0 = x[i - 1] ?? x[i];
  const p1 = x[i];
  const p2 = x[i + 1] ?? x[i];
  const p3 = x[i + 2] ?? p2;
  const t2 = t * t;
  const t3 = t2 * t;
  return 0.5 * (2 * p1 + (-p0 + p2) * t + (2 * p0 - 5 * p1 + 4 * p2 - p3) * t2 + (-p0 + 3 * p1 - 3 * p2 + p3) * t3);
}

function localPeak(x: Float32Array, i: number): number {
  let peak = Math.abs(x[i]);
  if (i + 1 < x.length) {
    for (const t of [0.25, 0.5, 0.75]) {
      peak = Math.max(peak, Math.abs(interpolated(x, i, t)));
    }
  }
  if (i > 0) {
    for (const t of [0.25, 0.5, 0.75]) {
      peak = Math.max(peak, Math.abs(interpolated(x, i - 1, t)));
    }
  }
  return peak;
}

export function truePeak(channels: readonly Float32Array[]): number {
  let peak = 0;
  for (const x of channels) {
    for (let i = 0; i < x.length; i += 1) {
      peak = Math.max(peak, Math.abs(x[i]));
      if (i + 1 < x.length) {
        for (const t of [0.25, 0.5, 0.75]) {
          peak = Math.max(peak, Math.abs(interpolated(x, i, t)));
        }
      }
    }
  }
  return peak;
}

export function dbOf(linear: number): number {
  return linear > 0 ? 20 * Math.log10(linear) : Number.NEGATIVE_INFINITY;
}

export function applyGain(channels: readonly Float32Array[], gainDb: number): void {
  if (gainDb === 0) {
    return;
  }
  const factor = 10 ** (gainDb / 20);
  for (const x of channels) {
    for (let i = 0; i < x.length; i += 1) {
      x[i] *= factor;
    }
  }
}

export function limitChannels(channels: readonly Float32Array[], sampleRate: number, ceiling = CEILING): LimitReport {
  const length = channels.reduce((most, x) => Math.max(most, x.length), 0);
  const peakBefore = truePeak(channels);
  if (length === 0 || peakBefore <= ceiling) {
    return { peakBefore, peakAfter: peakBefore, reductionDb: 0 };
  }
  const need = new Float32Array(length).fill(1);
  for (const x of channels) {
    for (let i = 0; i < x.length; i += 1) {
      const peak = localPeak(x, i);
      if (peak > ceiling) {
        need[i] = Math.min(need[i], ceiling / peak);
      }
    }
  }
  const ahead = Math.max(1, Math.ceil(LOOKAHEAD_S * sampleRate));
  const attackStep = 1 / ahead;
  const releaseStep = 1 / Math.max(1, RELEASE_S * sampleRate);
  const gain = new Float32Array(length);
  let next = 1;
  for (let i = length - 1; i >= 0; i -= 1) {
    next = Math.min(need[i], next + attackStep);
    gain[i] = next;
  }
  let previous = gain[0];
  let lowest = 1;
  for (let i = 0; i < length; i += 1) {
    previous = Math.min(gain[i], previous + releaseStep);
    gain[i] = previous;
    lowest = Math.min(lowest, previous);
  }
  for (const x of channels) {
    for (let i = 0; i < x.length; i += 1) {
      x[i] *= gain[i];
    }
  }
  let peakAfter = truePeak(channels);
  if (peakAfter > ceiling) {
    const trim = ceiling / peakAfter;
    for (const x of channels) {
      for (let i = 0; i < x.length; i += 1) {
        x[i] *= trim;
      }
    }
    lowest *= trim;
    peakAfter = truePeak(channels);
  }
  return { peakBefore, peakAfter, reductionDb: -dbOf(lowest) };
}

export function loudnessDb(channels: readonly Float32Array[], sampleRate: number): number | null {
  const length = channels.reduce((most, x) => Math.max(most, x.length), 0);
  const block = Math.max(1, Math.round(LOUDNESS_BLOCK_S * sampleRate));
  const powers: number[] = [];
  for (let start = 0; start < length; start += block) {
    const end = Math.min(length, start + block);
    let sum = 0;
    let count = 0;
    for (const x of channels) {
      for (let i = start; i < Math.min(end, x.length); i += 1) {
        sum += x[i] * x[i];
        count += 1;
      }
    }
    if (count > 0) {
      powers.push(sum / count);
    }
  }
  const floor = 10 ** (LOUDNESS_FLOOR_DB / 10);
  const loud = powers.filter((power) => power > floor);
  if (loud.length === 0) {
    return null;
  }
  const mean = loud.reduce((sum, power) => sum + power, 0) / loud.length;
  const gate = mean * 10 ** (-LOUDNESS_RELATIVE_DB / 10);
  const kept = loud.filter((power) => power >= gate);
  const level = kept.reduce((sum, power) => sum + power, 0) / kept.length;
  return 10 * Math.log10(level);
}

export function normalizingGain(measuredDb: number | null, targetDb = LOUDNESS_TARGET_DB): number {
  if (measuredDb === null || !Number.isFinite(measuredDb)) {
    return 0;
  }
  const gain = targetDb - measuredDb;
  return Math.round(Math.min(GAIN_MAX_DB, Math.max(GAIN_MIN_DB, gain)) * 10) / 10;
}
