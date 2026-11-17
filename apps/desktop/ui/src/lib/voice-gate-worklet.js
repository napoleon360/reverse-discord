const WINDOW_SECONDS = 0.02;
const QUANTUM = 128;

class VoiceGateProcessor extends AudioWorkletProcessor {
  constructor() {
    super();
    this.window = Math.max(QUANTUM, Math.round(sampleRate * WINDOW_SECONDS));
    this.energy = 0;
    this.count = 0;
    this.active = true;
    this.port.onmessage = (event) => {
      this.active = event.data === true;
      this.energy = 0;
      this.count = 0;
    };
  }

  flush() {
    if (this.count >= this.window) {
      this.port.postMessage(Math.sqrt(this.energy / this.count));
      this.energy = 0;
      this.count = 0;
    }
  }

  process(inputs) {
    if (!this.active) {
      return true;
    }
    const channel = inputs[0] ? inputs[0][0] : undefined;
    if (channel === undefined) {
      this.count += QUANTUM;
      this.flush();
      return true;
    }
    for (let index = 0; index < channel.length; index += 1) {
      const sample = channel[index];
      this.energy += sample * sample;
      this.count += 1;
      if (this.count >= this.window) {
        this.flush();
      }
    }
    return true;
  }
}

registerProcessor("rcord-voice-gate", VoiceGateProcessor);
