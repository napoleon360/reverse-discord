const FRAME_SAMPLES = 960;
const TARGET_RATE = 48000;

class RelayCaptureProcessor extends AudioWorkletProcessor {
  constructor() {
    super();
    this.frame = new Float32Array(FRAME_SAMPLES);
    this.filled = 0;
    this.step = sampleRate / TARGET_RATE;
    this.position = 0;
    this.previous = 0;
    this.active = true;
    this.port.onmessage = (event) => {
      this.active = event.data === true;
      if (!this.active) {
        this.filled = 0;
        this.position = 0;
        this.previous = 0;
      }
    };
  }

  push(sample) {
    this.frame[this.filled] = sample;
    this.filled += 1;
    if (this.filled === FRAME_SAMPLES) {
      const full = this.frame;
      this.frame = new Float32Array(FRAME_SAMPLES);
      this.filled = 0;
      this.port.postMessage(full, [full.buffer]);
    }
  }

  process(inputs) {
    const channel = inputs[0] ? inputs[0][0] : undefined;
    if (!this.active || channel === undefined) {
      return true;
    }
    if (this.step === 1) {
      for (let index = 0; index < channel.length; index += 1) {
        this.push(channel[index]);
      }
      return true;
    }
    for (let index = 0; index < channel.length; index += 1) {
      const sample = channel[index];
      while (this.position < 1) {
        this.push(this.previous + (sample - this.previous) * this.position);
        this.position += this.step;
      }
      this.position -= 1;
      this.previous = sample;
    }
    return true;
  }
}

registerProcessor("rcord-relay-capture", RelayCaptureProcessor);
