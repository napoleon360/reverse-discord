const FRAME_SAMPLES = 960;
const TARGET_RATE = 48000;

class RelayCaptureProcessor extends AudioWorkletProcessor {
  constructor(options) {
    super();
    const requested = options && options.processorOptions ? options.processorOptions.channels : 1;
    this.channels = requested === 2 ? 2 : 1;
    this.frame = new Float32Array(FRAME_SAMPLES * this.channels);
    this.filled = 0;
    this.step = sampleRate / TARGET_RATE;
    this.position = 0;
    this.previous = new Float32Array(this.channels);
    this.next = new Float32Array(this.channels);
    this.current = new Float32Array(this.channels);
    this.active = true;
    this.port.onmessage = (event) => {
      this.active = event.data === true;
      if (!this.active) {
        this.filled = 0;
        this.position = 0;
        this.previous.fill(0);
      }
    };
  }

  push(values) {
    for (let channel = 0; channel < this.channels; channel += 1) {
      this.frame[channel * FRAME_SAMPLES + this.filled] = values[channel];
    }
    this.filled += 1;
    if (this.filled === FRAME_SAMPLES) {
      const full = this.frame;
      this.frame = new Float32Array(FRAME_SAMPLES * this.channels);
      this.filled = 0;
      this.port.postMessage(full, [full.buffer]);
    }
  }

  read(input, channel, index) {
    const plane = input[channel] || input[0];
    return plane[index];
  }

  process(inputs) {
    const input = inputs[0];
    if (!this.active || input === undefined || input.length === 0) {
      return true;
    }
    const length = input[0].length;
    if (this.step === 1) {
      for (let index = 0; index < length; index += 1) {
        for (let channel = 0; channel < this.channels; channel += 1) {
          this.current[channel] = this.read(input, channel, index);
        }
        this.push(this.current);
      }
      return true;
    }
    for (let index = 0; index < length; index += 1) {
      for (let channel = 0; channel < this.channels; channel += 1) {
        this.next[channel] = this.read(input, channel, index);
      }
      while (this.position < 1) {
        for (let channel = 0; channel < this.channels; channel += 1) {
          const before = this.previous[channel];
          this.current[channel] = before + (this.next[channel] - before) * this.position;
        }
        this.push(this.current);
        this.position += this.step;
      }
      this.position -= 1;
      for (let channel = 0; channel < this.channels; channel += 1) {
        this.previous[channel] = this.next[channel];
      }
    }
    return true;
  }
}

registerProcessor("rcord-relay-capture", RelayCaptureProcessor);
