export const DENOISE_PROCESSOR = "rcord-denoise";
export const FRAME = 512;
export const HOP = 256;
export const LATENCY = FRAME;

const BINS = FRAME / 2 + 1;
const SMOOTHING = 0.7;
const NOISE_FALL = 0.2;
const NOISE_RISE = 1.004;
const OVER_SUBTRACTION = 1.6;
const PRIOR_WEIGHT = 0.96;
const FLOOR_GAIN = 0.1;
const WARMUP_FRAMES = 12;
const IMPULSE_JUMP = 8;
const IMPULSE_FLATNESS = 0.4;
const IMPULSE_GAIN = 0.25;
const IMPULSE_HOLD = 2;
const TINY = 1e-12;

function rootHann(size) {
  const window = new Float32Array(size);
  for (let index = 0; index < size; index += 1) {
    window[index] = Math.sqrt(0.5 - 0.5 * Math.cos((2 * Math.PI * index) / size));
  }
  return window;
}

export class Fft {
  constructor(size) {
    this.size = size;
    this.reversed = new Uint32Array(size);
    const bits = Math.round(Math.log2(size));
    for (let index = 0; index < size; index += 1) {
      let value = 0;
      for (let bit = 0; bit < bits; bit += 1) {
        value = (value << 1) | ((index >> bit) & 1);
      }
      this.reversed[index] = value;
    }
    this.cos = new Float64Array(size / 2);
    this.sin = new Float64Array(size / 2);
    for (let index = 0; index < size / 2; index += 1) {
      this.cos[index] = Math.cos((2 * Math.PI * index) / size);
      this.sin[index] = Math.sin((2 * Math.PI * index) / size);
    }
  }

  transform(re, im, inverse) {
    const size = this.size;
    for (let index = 0; index < size; index += 1) {
      const target = this.reversed[index];
      if (target > index) {
        const realSwap = re[index];
        re[index] = re[target];
        re[target] = realSwap;
        const imagSwap = im[index];
        im[index] = im[target];
        im[target] = imagSwap;
      }
    }
    const sign = inverse ? 1 : -1;
    for (let span = 2; span <= size; span *= 2) {
      const half = span / 2;
      const step = size / span;
      for (let start = 0; start < size; start += span) {
        for (let offset = 0; offset < half; offset += 1) {
          const twiddleRe = this.cos[offset * step];
          const twiddleIm = sign * this.sin[offset * step];
          const even = start + offset;
          const odd = even + half;
          const oddRe = re[odd] * twiddleRe - im[odd] * twiddleIm;
          const oddIm = re[odd] * twiddleIm + im[odd] * twiddleRe;
          re[odd] = re[even] - oddRe;
          im[odd] = im[even] - oddIm;
          re[even] += oddRe;
          im[even] += oddIm;
        }
      }
    }
    if (inverse) {
      for (let index = 0; index < size; index += 1) {
        re[index] /= size;
        im[index] /= size;
      }
    }
  }
}

export class SpectralDenoiser {
  constructor(sampleRate, options = {}) {
    this.sampleRate = sampleRate;
    this.enabled = options.enabled !== false;
    this.floorGain = typeof options.floorGain === "number" ? options.floorGain : FLOOR_GAIN;
    this.window = rootHann(FRAME);
    this.fft = new Fft(FRAME);
    this.frame = new Float32Array(FRAME);
    this.pending = new Float32Array(HOP);
    this.pendingCount = 0;
    this.accumulator = new Float32Array(FRAME);
    this.queue = new Float32Array(FRAME * 4);
    this.queueStart = 0;
    this.queueLength = HOP;
    this.re = new Float64Array(FRAME);
    this.im = new Float64Array(FRAME);
    this.smoothed = new Float64Array(BINS);
    this.noise = new Float64Array(BINS);
    this.gains = new Float64Array(BINS).fill(1);
    this.posterior = new Float64Array(BINS).fill(1);
    this.power = new Float64Array(BINS);
    this.frames = 0;
    this.lastEnergy = 0;
    this.impulseHold = 0;
    this.highStart = Math.max(1, Math.floor((1000 * FRAME) / sampleRate));
    this.highEnd = Math.min(BINS - 1, Math.ceil((8000 * FRAME) / sampleRate));
  }

  process(input, output) {
    let written = 0;
    for (let index = 0; index < input.length; index += 1) {
      this.pending[this.pendingCount] = input[index];
      this.pendingCount += 1;
      if (this.pendingCount === HOP) {
        this.pendingCount = 0;
        this.advance();
      }
      output[written] = this.take();
      written += 1;
    }
  }

  take() {
    if (this.queueLength === 0) {
      return 0;
    }
    const value = this.queue[this.queueStart];
    this.queueStart = (this.queueStart + 1) % this.queue.length;
    this.queueLength -= 1;
    return value;
  }

  push(value) {
    if (this.queueLength === this.queue.length) {
      this.take();
    }
    this.queue[(this.queueStart + this.queueLength) % this.queue.length] = value;
    this.queueLength += 1;
  }

  advance() {
    this.frame.copyWithin(0, HOP);
    this.frame.set(this.pending, FRAME - HOP);
    for (let index = 0; index < FRAME; index += 1) {
      this.re[index] = this.frame[index] * this.window[index];
      this.im[index] = 0;
    }
    this.fft.transform(this.re, this.im, false);
    if (this.enabled) {
      this.shape();
    }
    this.fft.transform(this.re, this.im, true);
    for (let index = 0; index < FRAME; index += 1) {
      this.accumulator[index] += this.re[index] * this.window[index];
    }
    for (let index = 0; index < HOP; index += 1) {
      this.push(this.accumulator[index]);
    }
    this.accumulator.copyWithin(0, HOP);
    this.accumulator.fill(0, FRAME - HOP);
  }

  impulsive(power) {
    let energy = 0;
    let logSum = 0;
    let linearSum = 0;
    let counted = 0;
    for (let bin = 0; bin < BINS; bin += 1) {
      energy += power[bin];
    }
    for (let bin = this.highStart; bin <= this.highEnd; bin += 1) {
      logSum += Math.log(power[bin] + TINY);
      linearSum += power[bin];
      counted += 1;
    }
    const flatness = counted === 0 ? 0 : Math.exp(logSum / counted) / (linearSum / counted + TINY);
    const jumped = this.lastEnergy > TINY && energy > this.lastEnergy * IMPULSE_JUMP;
    this.lastEnergy = energy;
    return jumped && flatness > IMPULSE_FLATNESS;
  }

  shape() {
    const power = this.power;
    for (let bin = 0; bin < BINS; bin += 1) {
      power[bin] = this.re[bin] * this.re[bin] + this.im[bin] * this.im[bin];
    }
    this.frames += 1;
    const warming = this.frames <= WARMUP_FRAMES;
    for (let bin = 0; bin < BINS; bin += 1) {
      const smoothed = warming && this.frames === 1 ? power[bin] : SMOOTHING * this.smoothed[bin] + (1 - SMOOTHING) * power[bin];
      this.smoothed[bin] = smoothed;
      if (warming) {
        this.noise[bin] += (smoothed - this.noise[bin]) / this.frames;
      } else if (smoothed < this.noise[bin]) {
        this.noise[bin] += NOISE_FALL * (smoothed - this.noise[bin]);
      } else {
        this.noise[bin] = Math.min(this.noise[bin] * NOISE_RISE, smoothed);
      }
    }
    if (this.impulsive(power)) {
      this.impulseHold = IMPULSE_HOLD;
    }
    const impulse = this.impulseHold > 0 ? IMPULSE_GAIN : 1;
    if (this.impulseHold > 0) {
      this.impulseHold -= 1;
    }
    for (let bin = 0; bin < BINS; bin += 1) {
      const noise = OVER_SUBTRACTION * this.noise[bin] + TINY;
      const posterior = power[bin] / noise;
      const prior =
        PRIOR_WEIGHT * this.gains[bin] * this.gains[bin] * this.posterior[bin] +
        (1 - PRIOR_WEIGHT) * Math.max(posterior - 1, 0);
      const wiener = prior / (1 + prior);
      const gain = Math.max(wiener, this.floorGain) * impulse;
      this.gains[bin] = gain;
      this.posterior[bin] = posterior;
      this.re[bin] *= gain;
      this.im[bin] *= gain;
      if (bin > 0 && bin < FRAME / 2) {
        this.re[FRAME - bin] *= gain;
        this.im[FRAME - bin] *= gain;
      }
    }
  }
}

export const RNNOISE_FRAME = 480;
export const RNNOISE_RATE = 48_000;
export const RNNOISE_QUANTUM = 128;
export const RNNOISE_PRIMING = 448;
export const RNNOISE_LATENCY = RNNOISE_PRIMING + RNNOISE_FRAME;
const RNNOISE_RING = 4096;
const VOICE_REPORT_FRAMES = 10;

export class RnnoiseChain {
  constructor(exports) {
    this.api = exports;
    this.handle = exports.rcord_denoise_create();
    if (!this.handle) {
      throw new Error("rnnoise state refused");
    }
    this.pending = new Float32Array(RNNOISE_FRAME);
    this.pendingCount = 0;
    this.ring = new Float32Array(RNNOISE_RING);
    this.ringStart = 0;
    this.ringLength = RNNOISE_PRIMING;
    this.voice = 0;
    this.frames = 0;
    this.underruns = 0;
    this.inputView = null;
    this.outputView = null;
  }

  views() {
    const buffer = this.api.memory.buffer;
    if (this.inputView === null || this.inputView.buffer !== buffer) {
      this.inputView = new Float32Array(buffer, this.api.rcord_denoise_input(this.handle), RNNOISE_FRAME);
      this.outputView = new Float32Array(buffer, this.api.rcord_denoise_output(this.handle), RNNOISE_FRAME);
    }
  }

  frame() {
    this.views();
    this.inputView.set(this.pending);
    const voice = this.api.rcord_denoise_process(this.handle);
    this.views();
    this.voice = voice >= 0 ? voice : 0;
    this.frames += 1;
    for (let index = 0; index < RNNOISE_FRAME; index += 1) {
      if (this.ringLength === RNNOISE_RING) {
        this.ringStart = (this.ringStart + 1) % RNNOISE_RING;
        this.ringLength -= 1;
      }
      this.ring[(this.ringStart + this.ringLength) % RNNOISE_RING] = this.outputView[index];
      this.ringLength += 1;
    }
  }

  process(input, output) {
    for (let index = 0; index < input.length; index += 1) {
      this.pending[this.pendingCount] = input[index];
      this.pendingCount += 1;
      if (this.pendingCount === RNNOISE_FRAME) {
        this.pendingCount = 0;
        this.frame();
      }
    }
    for (let index = 0; index < output.length; index += 1) {
      if (this.ringLength === 0) {
        output[index] = 0;
        this.underruns += 1;
        continue;
      }
      output[index] = this.ring[this.ringStart];
      this.ringStart = (this.ringStart + 1) % RNNOISE_RING;
      this.ringLength -= 1;
    }
  }

  release() {
    if (this.handle) {
      this.api.rcord_denoise_free(this.handle);
      this.handle = 0;
    }
  }
}

export function rnnoiseFrom(module, rate) {
  if (rate !== RNNOISE_RATE) {
    return { chain: null, reason: "rate" };
  }
  try {
    const instance = new WebAssembly.Instance(module, {});
    return { chain: new RnnoiseChain(instance.exports), reason: null };
  } catch {
    return { chain: null, reason: "instance" };
  }
}

const Processor = typeof AudioWorkletProcessor === "function" ? AudioWorkletProcessor : class {};

class DenoiseProcessor extends Processor {
  constructor() {
    super();
    this.denoiser = new SpectralDenoiser(sampleRate);
    this.rnnoise = null;
    this.reported = 0;
    this.silence = new Float32Array(128);
    this.port.onmessage = (event) => {
      const data = event.data;
      if (typeof data !== "object" || data === null) {
        return;
      }
      if (typeof data.enabled === "boolean") {
        this.denoiser.enabled = data.enabled;
      }
      if (data.type === "module" && data.module instanceof WebAssembly.Module) {
        const { chain, reason } = rnnoiseFrom(data.module, sampleRate);
        if (chain === null) {
          this.port.postMessage({ type: "fallback", reason });
          return;
        }
        this.rnnoise?.release();
        this.rnnoise = chain;
        this.port.postMessage({ type: "ready", latency: RNNOISE_LATENCY / sampleRate });
      }
      if (data.type === "spectral") {
        this.rnnoise?.release();
        this.rnnoise = null;
      }
    };
  }

  process(inputs, outputs) {
    const output = outputs[0] ? outputs[0][0] : undefined;
    if (output === undefined) {
      return true;
    }
    const input = inputs[0] && inputs[0][0] ? inputs[0][0] : this.silence.subarray(0, output.length);
    if (this.rnnoise === null) {
      this.denoiser.process(input, output);
    } else {
      this.rnnoise.process(input, output);
      if (this.rnnoise.frames - this.reported >= VOICE_REPORT_FRAMES) {
        this.reported = this.rnnoise.frames;
        this.port.postMessage({ type: "voice", value: this.rnnoise.voice });
      }
    }
    for (let channel = 1; channel < outputs[0].length; channel += 1) {
      outputs[0][channel].set(output);
    }
    return true;
  }
}

if (typeof registerProcessor === "function") {
  registerProcessor(DENOISE_PROCESSOR, DenoiseProcessor);
}
