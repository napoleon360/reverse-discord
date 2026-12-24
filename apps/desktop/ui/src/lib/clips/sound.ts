import type { Id } from "../api";
import type { HeardMedia } from "../handover";
import { ReplayBuffer } from "../voiceReplay";
import { CLIP_SAMPLE_RATE, samplesOf } from "./mix";
import type { Pcm } from "./mix";

export const VOICES_MAX = 10;
const WORKLET_NAME = "rcord-replay-tap";
const CLOCK_SLICE_MS = 10_000;
const LEFT = "sound:left";
const RIGHT = "sound:right";

export type SoundGuard = {
  voice: (userId: Id) => MediaStream | null;
  sound: () => MediaStream | null;
  heard: (userId: Id, samples: Float32Array) => void;
};

type Tap = { stream: MediaStream; nodes: AudioNode[]; ports: MessagePort[] };

export class FrameClock {
  private readonly rate: number;
  private slice = -Infinity;
  private current = Infinity;
  private former = Infinity;

  constructor(rate: number = CLIP_SAMPLE_RATE) {
    this.rate = rate;
  }

  note(endFrame: number, now: number): void {
    const offset = now - (endFrame * 1_000) / this.rate;
    if (now - this.slice >= CLOCK_SLICE_MS) {
      this.former = now - this.slice >= CLOCK_SLICE_MS * 2 ? Infinity : this.current;
      this.current = offset;
      this.slice = now;
      return;
    }
    this.current = Math.min(this.current, offset);
  }

  frameAt(ms: number): number | null {
    const offset = Math.min(this.current, this.former);
    return Number.isFinite(offset) ? Math.round(((ms - offset) * this.rate) / 1_000) : null;
  }
}

export class SoundRecorder {
  readonly buffer: ReplayBuffer;
  private readonly context: AudioContext;
  private readonly sink: GainNode;
  private readonly clock: FrameClock;
  private readonly guard: SoundGuard;
  private readonly voices = new Map<Id, Tap>();
  private sound: Tap | null = null;
  private closed = false;

  private constructor(context: AudioContext, seconds: number, guard: SoundGuard) {
    this.context = context;
    this.guard = guard;
    this.buffer = new ReplayBuffer(context.sampleRate, seconds + 2);
    this.clock = new FrameClock(context.sampleRate);
    this.sink = context.createGain();
    this.sink.gain.value = 0;
    this.sink.connect(context.destination);
  }

  static async open(seconds: number, guard: SoundGuard): Promise<SoundRecorder> {
    const context = new AudioContext({ sampleRate: CLIP_SAMPLE_RATE, latencyHint: "playback" });
    try {
      await context.audioWorklet.addModule(new URL("../replay-worklet.js?no-inline", import.meta.url));
    } catch (failure) {
      void context.close().catch(() => undefined);
      throw failure;
    }
    void context.resume().catch(() => undefined);
    return new SoundRecorder(context, seconds, guard);
  }

  sync(voices: ReadonlyMap<Id, HeardMedia>, sound: HeardMedia | null): void {
    if (this.closed) {
      return;
    }
    for (const [userId, tap] of [...this.voices]) {
      if (voices.get(userId)?.stream !== tap.stream) {
        this.release(tap);
        this.voices.delete(userId);
      }
    }
    for (const [userId, media] of voices) {
      if (media.settled && !this.voices.has(userId) && this.voices.size < VOICES_MAX) {
        this.voices.set(userId, this.listen(media.stream, [userId], (samples) => this.guard.heard(userId, samples)));
      }
    }
    if (this.sound !== null && this.sound.stream !== sound?.stream) {
      this.release(this.sound);
      this.sound = null;
    }
    if (this.sound === null && sound !== null && sound.settled) {
      this.sound = this.listen(sound.stream, [LEFT, RIGHT], () => undefined);
    }
    void this.context.resume().catch(() => undefined);
  }

  forgetVoice(userId: Id): void {
    const tap = this.voices.get(userId);
    if (tap !== undefined) {
      this.release(tap);
      this.voices.delete(userId);
    }
    if (this.buffer.has(userId) || tap !== undefined) {
      this.buffer.purge(userId);
    }
  }

  forgetSound(): void {
    if (this.sound !== null) {
      this.release(this.sound);
      this.sound = null;
    }
    this.buffer.purge(LEFT);
    this.buffer.purge(RIGHT);
  }

  heldVoices(): Id[] {
    return this.buffer.sources().filter((source) => source !== LEFT && source !== RIGHT);
  }

  holdsSound(): boolean {
    return this.buffer.has(LEFT);
  }

  cutVoice(userId: Id, startMs: number, durationMs: number): Int16Array {
    const frame = this.clock.frameAt(startMs);
    return frame === null ? new Int16Array(0) : this.buffer.cut(userId, frame, samplesOf(durationMs, this.context.sampleRate));
  }

  cutSound(startMs: number, durationMs: number): Pcm {
    return { left: this.cutVoice(LEFT, startMs, durationMs), right: this.cutVoice(RIGHT, startMs, durationMs) };
  }

  close(): void {
    if (this.closed) {
      return;
    }
    this.closed = true;
    for (const userId of [...this.voices.keys()]) {
      this.forgetVoice(userId);
    }
    this.forgetSound();
    this.buffer.clear();
    this.sink.disconnect();
    void this.context.close().catch(() => undefined);
  }

  private allowed(source: string): MediaStream | null {
    return source === LEFT || source === RIGHT ? this.guard.sound() : this.guard.voice(source);
  }

  private listen(stream: MediaStream, sources: readonly string[], heard: (samples: Float32Array) => void): Tap {
    const input = this.context.createMediaStreamSource(stream);
    const nodes: AudioNode[] = [input];
    const ports: MessagePort[] = [];
    let feed: AudioNode = input;
    if (sources.length > 1) {
      const spread = this.context.createGain();
      spread.channelCount = sources.length;
      spread.channelCountMode = "explicit";
      spread.channelInterpretation = "speakers";
      const splitter = this.context.createChannelSplitter(sources.length);
      input.connect(spread);
      spread.connect(splitter);
      nodes.push(spread, splitter);
      feed = splitter;
    }
    sources.forEach((source, channel) => {
      const node = new AudioWorkletNode(this.context, WORKLET_NAME, {
        numberOfInputs: 1,
        numberOfOutputs: 1,
        outputChannelCount: [1],
      });
      const epoch = this.buffer.epoch(source);
      node.port.onmessage = (event: MessageEvent<{ frame: number; samples: Float32Array }>) => {
        const { frame, samples } = event.data;
        this.clock.note(frame + samples.length, performance.now());
        if (this.closed || this.allowed(source) !== stream) {
          return;
        }
        if (this.buffer.write(source, epoch, frame, samples)) {
          heard(samples);
        }
      };
      feed.connect(node, sources.length > 1 ? channel : 0);
      node.connect(this.sink);
      nodes.push(node);
      ports.push(node.port);
    });
    return { stream, nodes, ports };
  }

  private release(tap: Tap): void {
    for (const port of tap.ports) {
      port.onmessage = null;
    }
    for (const node of tap.nodes) {
      node.disconnect();
    }
  }
}
