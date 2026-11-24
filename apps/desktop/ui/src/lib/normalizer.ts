import { AGC_TICK_MS, SOFT_LIMITER, agcStep, dbToGain, rmsDb } from "./agc";
import type { VolumeBoost } from "./webrtc";

export type Normalizer = {
  input: AudioNode;
  output: AudioNode;
  stop: () => void;
};

const ANALYSER_SIZE = 1024;
const RAMP_SECONDS = 0.05;

export function routeNormal(context: AudioContext, boost: VolumeBoost, wanted: boolean): void {
  if (wanted && boost.normal === null) {
    const normal = createNormalizer(context);
    boost.source.disconnect();
    boost.source.connect(normal.input);
    normal.output.connect(boost.gain);
    boost.normal = normal;
  } else if (!wanted && boost.normal !== null) {
    boost.normal.stop();
    boost.normal = null;
    boost.source.disconnect();
    boost.source.connect(boost.gain);
  }
}

function createNormalizer(context: AudioContext): Normalizer {
  const input = context.createGain();
  const analyser = context.createAnalyser();
  analyser.fftSize = ANALYSER_SIZE;
  const gain = context.createGain();
  const limiter = context.createDynamicsCompressor();
  limiter.threshold.value = SOFT_LIMITER.threshold;
  limiter.knee.value = SOFT_LIMITER.knee;
  limiter.ratio.value = SOFT_LIMITER.ratio;
  limiter.attack.value = SOFT_LIMITER.attack;
  limiter.release.value = SOFT_LIMITER.release;
  input.connect(analyser);
  input.connect(gain);
  gain.connect(limiter);
  const samples = new Float32Array(ANALYSER_SIZE);
  let gainDb = 0;
  let last = performance.now();
  const timer = setInterval(() => {
    analyser.getFloatTimeDomainData(samples);
    const now = performance.now();
    gainDb = agcStep(gainDb, rmsDb(samples), now - last);
    last = now;
    gain.gain.setTargetAtTime(dbToGain(gainDb), context.currentTime, RAMP_SECONDS);
  }, AGC_TICK_MS);
  return {
    input,
    output: limiter,
    stop: () => {
      clearInterval(timer);
      input.disconnect();
      analyser.disconnect();
      gain.disconnect();
      limiter.disconnect();
    },
  };
}
