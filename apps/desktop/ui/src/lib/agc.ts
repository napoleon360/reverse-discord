export type AgcOptions = {
  targetDb: number;
  maxBoostDb: number;
  maxCutDb: number;
  gateDb: number;
  attackMs: number;
  releaseMs: number;
};

export type LimiterSettings = {
  threshold: number;
  knee: number;
  ratio: number;
  attack: number;
  release: number;
};

export const AGC_DEFAULTS: AgcOptions = {
  targetDb: -20,
  maxBoostDb: 15,
  maxCutDb: -12,
  gateDb: -55,
  attackMs: 250,
  releaseMs: 1500,
};

export const SOFT_LIMITER: LimiterSettings = {
  threshold: -6,
  knee: 6,
  ratio: 8,
  attack: 0.003,
  release: 0.15,
};

export const AGC_TICK_MS = 50;
export const SILENCE_DB = -120;

export function rmsDb(samples: ArrayLike<number>): number {
  if (samples.length === 0) {
    return SILENCE_DB;
  }
  let sum = 0;
  for (let index = 0; index < samples.length; index += 1) {
    const value = samples[index] ?? 0;
    sum += value * value;
  }
  const rms = Math.sqrt(sum / samples.length);
  return rms <= 0 ? SILENCE_DB : Math.max(SILENCE_DB, 20 * Math.log10(rms));
}

export function dbToGain(db: number): number {
  return 10 ** (db / 20);
}

export function agcStep(gainDb: number, levelDb: number, elapsedMs: number, options: AgcOptions = AGC_DEFAULTS): number {
  if (!Number.isFinite(levelDb) || levelDb < options.gateDb || elapsedMs <= 0) {
    return gainDb;
  }
  const desired = Math.min(Math.max(options.targetDb - levelDb, options.maxCutDb), options.maxBoostDb);
  const constant = desired < gainDb ? options.attackMs : options.releaseMs;
  const blend = 1 - Math.exp(-elapsedMs / constant);
  return gainDb + (desired - gainDb) * blend;
}
