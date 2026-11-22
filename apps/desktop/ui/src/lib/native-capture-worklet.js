const CAPACITY_SECONDS = 1;
const MAX_LAG_SECONDS = 0.2;

class NativeCaptureProcessor extends AudioWorkletProcessor {
  constructor() {
    super();
    this.capacity = Math.ceil(sampleRate * CAPACITY_SECONDS);
    this.maxLag = Math.ceil(sampleRate * MAX_LAG_SECONDS);
    this.left = new Float32Array(this.capacity);
    this.right = new Float32Array(this.capacity);
    this.head = 0;
    this.tail = 0;
    this.size = 0;
    this.port.onmessage = (event) => this.enqueue(event.data);
  }

  enqueue(samples) {
    if (!(samples instanceof Float32Array)) {
      return;
    }
    const frames = samples.length >> 1;
    for (let index = 0; index < frames; index += 1) {
      this.left[this.tail] = samples[2 * index];
      this.right[this.tail] = samples[2 * index + 1];
      this.tail = (this.tail + 1) % this.capacity;
      if (this.size < this.capacity) {
        this.size += 1;
      } else {
        this.head = (this.head + 1) % this.capacity;
      }
    }
    while (this.size > this.maxLag) {
      this.head = (this.head + 1) % this.capacity;
      this.size -= 1;
    }
  }

  process(_inputs, outputs) {
    const output = outputs[0];
    if (output === undefined || output.length === 0) {
      return true;
    }
    const left = output[0];
    const right = output[1] || null;
    for (let index = 0; index < left.length; index += 1) {
      if (this.size > 0) {
        left[index] = this.left[this.head];
        if (right !== null) {
          right[index] = this.right[this.head];
        }
        this.head = (this.head + 1) % this.capacity;
        this.size -= 1;
      } else {
        left[index] = 0;
        if (right !== null) {
          right[index] = 0;
        }
      }
    }
    return true;
  }
}

registerProcessor("rcord-native-capture", NativeCaptureProcessor);
