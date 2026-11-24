const CHUNK_FRAMES = 2048;

class ReplayTap extends AudioWorkletProcessor {
  constructor() {
    super();
    this.blocks = [];
    this.length = 0;
    this.first = 0;
  }

  process(inputs) {
    const input = inputs[0];
    if (input !== undefined && input.length > 0 && input[0] !== undefined) {
      const left = input[0];
      const right = input.length > 1 ? input[1] : null;
      const block = new Float32Array(left.length);
      for (let index = 0; index < left.length; index += 1) {
        block[index] = right === null ? left[index] : (left[index] + right[index]) / 2;
      }
      if (this.blocks.length === 0) {
        this.first = currentFrame;
      }
      this.blocks.push(block);
      this.length += block.length;
      if (this.length >= CHUNK_FRAMES) {
        const samples = new Float32Array(this.length);
        let offset = 0;
        for (const part of this.blocks) {
          samples.set(part, offset);
          offset += part.length;
        }
        this.port.postMessage({ frame: this.first, samples }, [samples.buffer]);
        this.blocks = [];
        this.length = 0;
      }
    }
    return true;
  }
}

registerProcessor("rcord-replay-tap", ReplayTap);
