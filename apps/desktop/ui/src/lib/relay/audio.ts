import type { Id } from "../api";
import { AUDIO_SAMPLE_RATE, OPUS_ENCODER_CONFIG, opusDecoderConfig } from "./support";

const FRAME_SAMPLES = 960;
const FRAME_US = 20_000;
const STAMP_GAP_US = 100_000;
const JITTER_SECONDS = 0.06;
const LATE_SECONDS = 0.005;
const DRIFT_SECONDS = 0.4;
const DECODE_BACKLOG = 25;
const FAULT_LIMIT = 5;
const WORKLET_NAME = "rcord-relay-capture";

type SinkTarget = { setSinkId?: (sinkId: string) => Promise<void> };

type CaptureGraph = {
  context: AudioContext;
  node: AudioWorkletNode;
  source: MediaStreamAudioSourceNode | null;
  stream: MediaStream | null;
};

type Voice = {
  decoder: AudioDecoder | null;
  bus: GainNode;
  gain: GainNode;
  tap: MediaStreamAudioDestinationNode | null;
  nextTime: number;
  sources: Set<AudioBufferSourceNode>;
};

export type CaptureOptions = { channels: number; config: AudioEncoderConfig };

const MONO_CAPTURE: CaptureOptions = { channels: 1, config: OPUS_ENCODER_CONFIG };

export type PlaybackSettings = {
  volumes: Map<Id, number>;
  silenced: Set<Id>;
  enabled: boolean;
  outputDeviceId: string | null;
  master: number;
};

function openContext(nativeRate: boolean): AudioContext | null {
  if (!nativeRate) {
    try {
      return new AudioContext({ sampleRate: AUDIO_SAMPLE_RATE });
    } catch {
      return openContext(true);
    }
  }
  try {
    return new AudioContext();
  } catch {
    return null;
  }
}

function liveTrack(stream: MediaStream | null): MediaStreamTrack | null {
  const track = stream?.getAudioTracks()[0];
  return track !== undefined && track.readyState === "live" ? track : null;
}

export class RelayCapture {
  private readonly emit: (timestampUs: number, payload: Uint8Array) => void;
  private readonly channels: number;
  private readonly config: AudioEncoderConfig;
  private stream: MediaStream | null = null;
  private wanted = false;
  private closed = false;
  private building = false;
  private nativeRate = false;
  private graph: CaptureGraph | null = null;
  private encoder: AudioEncoder | null = null;
  private nextStampUs = 0;
  private faults = 0;

  constructor(emit: (timestampUs: number, payload: Uint8Array) => void, options: CaptureOptions = MONO_CAPTURE) {
    this.emit = emit;
    this.channels = options.channels === 2 ? 2 : 1;
    this.config = options.config;
  }

  bind(stream: MediaStream | null): void {
    this.stream = stream;
    this.sync();
  }

  setWanted(wanted: boolean): void {
    this.wanted = wanted;
    this.sync();
  }

  close(): void {
    this.closed = true;
    this.stream = null;
    this.release();
  }

  private running(): boolean {
    return !this.closed && this.wanted && this.faults < FAULT_LIMIT && liveTrack(this.stream) !== null;
  }

  private sync(): void {
    const running = this.running();
    const graph = this.graph;
    if (graph === null) {
      if (running && !this.building) {
        void this.build();
      }
      return;
    }
    if (graph.stream !== this.stream) {
      graph.source?.disconnect();
      graph.source = null;
      graph.stream = this.stream;
      if (liveTrack(this.stream) !== null && this.stream !== null) {
        try {
          graph.source = graph.context.createMediaStreamSource(this.stream);
          graph.source.connect(graph.node);
        } catch {
          if (this.nativeRate) {
            this.faults = FAULT_LIMIT;
          }
          this.nativeRate = true;
          this.release();
          this.sync();
          return;
        }
      }
    }
    graph.node.port.postMessage(running);
    if (running) {
      void graph.context.resume().catch(() => undefined);
    } else {
      void graph.context.suspend().catch(() => undefined);
    }
  }

  private async build(): Promise<void> {
    this.building = true;
    const context = openContext(this.nativeRate);
    let node: AudioWorkletNode | null = null;
    if (context !== null) {
      try {
        await context.audioWorklet.addModule(new URL("./capture-worklet.js?no-inline", import.meta.url));
        node = new AudioWorkletNode(context, WORKLET_NAME, {
          numberOfInputs: 1,
          numberOfOutputs: 0,
          channelCount: this.channels,
          channelCountMode: "explicit",
          channelInterpretation: "speakers",
          processorOptions: { channels: this.channels },
        });
      } catch {
        node = null;
      }
    }
    this.building = false;
    if (context === null || node === null || this.closed) {
      if (context !== null) {
        void context.close().catch(() => undefined);
      }
      if (!this.closed) {
        this.faults = FAULT_LIMIT;
      }
      return;
    }
    node.port.onmessage = (event: MessageEvent) => this.frame(event.data);
    this.graph = { context, node, source: null, stream: null };
    this.sync();
  }

  private release(): void {
    const graph = this.graph;
    this.graph = null;
    if (graph !== null) {
      graph.node.port.onmessage = null;
      graph.source?.disconnect();
      void graph.context.close().catch(() => undefined);
    }
    this.dropEncoder();
  }

  private dropEncoder(): void {
    const encoder = this.encoder;
    this.encoder = null;
    if (encoder !== null && encoder.state !== "closed") {
      encoder.close();
    }
  }

  private ensureEncoder(): AudioEncoder | null {
    if (this.encoder !== null && this.encoder.state === "configured") {
      return this.encoder;
    }
    this.dropEncoder();
    try {
      const encoder = new AudioEncoder({
        output: (chunk: EncodedAudioChunk) => {
          const payload = new Uint8Array(chunk.byteLength);
          chunk.copyTo(payload);
          this.faults = 0;
          this.emit(chunk.timestamp, payload);
        },
        error: () => {
          this.faults += 1;
          if (this.encoder === encoder) {
            this.encoder = null;
          }
        },
      });
      encoder.configure(this.config);
      this.encoder = encoder;
    } catch {
      this.faults += 1;
      this.encoder = null;
    }
    return this.encoder;
  }

  private frame(samples: unknown): void {
    if (!(samples instanceof Float32Array) || samples.length !== FRAME_SAMPLES * this.channels || !this.running()) {
      return;
    }
    if (liveTrack(this.stream)?.enabled !== true) {
      return;
    }
    const encoder = this.ensureEncoder();
    if (encoder === null) {
      return;
    }
    const nowUs = performance.now() * 1000;
    if (nowUs - this.nextStampUs > STAMP_GAP_US) {
      this.nextStampUs = nowUs;
    }
    const timestamp = Math.round(this.nextStampUs);
    this.nextStampUs += FRAME_US;
    const data = new AudioData({
      format: "f32-planar",
      sampleRate: AUDIO_SAMPLE_RATE,
      numberOfFrames: FRAME_SAMPLES,
      numberOfChannels: this.channels,
      timestamp,
      data: samples as Float32Array<ArrayBuffer>,
    });
    try {
      encoder.encode(data);
    } catch {
      this.faults += 1;
      this.dropEncoder();
    }
    data.close();
  }
}

export class RelayPlayback {
  private readonly decoderConfig: AudioDecoderConfig;
  private context: AudioContext | null = null;
  private readonly voices = new Map<Id, Voice>();
  private volumes = new Map<Id, number>();
  private silenced = new Set<Id>();
  private master = 1;
  private enabled = true;
  private outputDeviceId: string | null = null;
  private closed = false;

  constructor(channels: number = 1) {
    this.decoderConfig = opusDecoderConfig(channels === 2 ? 2 : 1);
  }

  configure(settings: PlaybackSettings): void {
    this.volumes = new Map(settings.volumes);
    this.silenced = new Set(settings.silenced);
    this.master = settings.master;
    this.outputDeviceId = settings.outputDeviceId;
    this.route();
    this.setEnabled(settings.enabled);
    for (const [userId, voice] of this.voices) {
      this.applyGain(userId, voice);
    }
  }

  setVolume(userId: Id, volume: number): void {
    this.volumes.set(userId, volume);
    this.refresh(userId);
  }

  setMaster(master: number): void {
    this.master = master;
    for (const [userId, voice] of this.voices) {
      this.applyGain(userId, voice);
    }
  }

  setSilenced(userId: Id, silenced: boolean): void {
    if (silenced) {
      this.silenced.add(userId);
    } else {
      this.silenced.delete(userId);
    }
    this.refresh(userId);
  }

  setEnabled(enabled: boolean): void {
    this.enabled = enabled;
    if (!enabled) {
      for (const voice of this.voices.values()) {
        this.flush(voice);
      }
    }
  }

  setOutput(deviceId: string | null): void {
    this.outputDeviceId = deviceId;
    this.route();
  }

  retain(present: Set<Id>): void {
    for (const [userId, voice] of this.voices) {
      if (!present.has(userId)) {
        this.voices.delete(userId);
        this.dismiss(voice);
      }
    }
  }

  push(sender: Id, timestampUs: number, payload: Uint8Array): void {
    if (this.closed || !this.enabled) {
      return;
    }
    const voice = this.voice(sender);
    if (voice === null) {
      return;
    }
    let decoder = voice.decoder;
    if (decoder === null || decoder.state !== "configured") {
      decoder = this.decoder(sender, voice);
      voice.decoder = decoder;
    }
    if (decoder === null) {
      return;
    }
    try {
      if (decoder.decodeQueueSize > DECODE_BACKLOG) {
        decoder.reset();
        decoder.configure(this.decoderConfig);
      }
      decoder.decode(new EncodedAudioChunk({ type: "key", timestamp: timestampUs, data: payload }));
    } catch {
      voice.decoder = null;
      if (decoder.state !== "closed") {
        decoder.close();
      }
    }
  }

  taps(): Map<Id, MediaStream> {
    const tapped = new Map<Id, MediaStream>();
    const context = this.context;
    if (context === null || this.closed) {
      return tapped;
    }
    for (const [userId, voice] of this.voices) {
      if (voice.tap === null) {
        voice.tap = context.createMediaStreamDestination();
        voice.bus.connect(voice.tap);
      }
      tapped.set(userId, voice.tap.stream);
    }
    return tapped;
  }

  close(): void {
    this.closed = true;
    for (const voice of this.voices.values()) {
      this.dismiss(voice);
    }
    this.voices.clear();
    const context = this.context;
    this.context = null;
    if (context !== null) {
      void context.close().catch(() => undefined);
    }
  }

  private route(): void {
    const target = this.context as SinkTarget | null;
    if (target !== null && typeof target.setSinkId === "function") {
      void target.setSinkId(this.outputDeviceId ?? "").catch(() => undefined);
    }
  }

  private refresh(userId: Id): void {
    const voice = this.voices.get(userId);
    if (voice !== undefined) {
      this.applyGain(userId, voice);
    }
  }

  private applyGain(userId: Id, voice: Voice): void {
    voice.gain.gain.value = this.silenced.has(userId) ? 0 : (this.volumes.get(userId) ?? 1) * this.master;
  }

  private voice(sender: Id): Voice | null {
    const existing = this.voices.get(sender);
    if (existing !== undefined) {
      return existing;
    }
    if (this.context === null) {
      this.context = openContext(false);
      this.route();
    }
    const context = this.context;
    if (context === null) {
      return null;
    }
    const bus = context.createGain();
    const gain = context.createGain();
    bus.connect(gain);
    gain.connect(context.destination);
    const voice: Voice = { decoder: null, bus, gain, tap: null, nextTime: 0, sources: new Set() };
    this.applyGain(sender, voice);
    this.voices.set(sender, voice);
    return voice;
  }

  private decoder(sender: Id, voice: Voice): AudioDecoder | null {
    try {
      const decoder = new AudioDecoder({
        output: (data: AudioData) => this.play(sender, voice, data),
        error: () => {
          if (voice.decoder === decoder) {
            voice.decoder = null;
          }
        },
      });
      decoder.configure(this.decoderConfig);
      return decoder;
    } catch {
      return null;
    }
  }

  private play(sender: Id, voice: Voice, data: AudioData): void {
    const context = this.context;
    const frames = data.numberOfFrames;
    if (context === null || this.closed || !this.enabled || frames === 0 || this.voices.get(sender) !== voice) {
      data.close();
      return;
    }
    const channels = Math.min(Math.max(data.numberOfChannels, 1), 2);
    const rate = data.sampleRate;
    const planes: Float32Array<ArrayBuffer>[] = [];
    try {
      for (let plane = 0; plane < channels; plane += 1) {
        const samples = new Float32Array(frames);
        data.copyTo(samples, { planeIndex: plane, format: "f32-planar" });
        planes.push(samples);
      }
    } catch {
      data.close();
      return;
    }
    data.close();
    const buffer = context.createBuffer(channels, frames, rate);
    planes.forEach((samples, plane) => buffer.copyToChannel(samples, plane));
    const now = context.currentTime;
    if (voice.nextTime < now + LATE_SECONDS) {
      voice.nextTime = now + JITTER_SECONDS;
    } else if (voice.nextTime - now > DRIFT_SECONDS) {
      this.flush(voice);
      voice.nextTime = now + JITTER_SECONDS;
    }
    const source = context.createBufferSource();
    source.buffer = buffer;
    source.connect(voice.bus);
    source.onended = () => {
      voice.sources.delete(source);
      source.disconnect();
    };
    voice.sources.add(source);
    source.start(voice.nextTime);
    voice.nextTime += buffer.duration;
    if (context.state === "suspended") {
      void context.resume().catch(() => undefined);
    }
  }

  private flush(voice: Voice): void {
    for (const source of voice.sources) {
      source.onended = null;
      try {
        source.stop();
      } catch {
        voice.sources.delete(source);
      }
      source.disconnect();
    }
    voice.sources.clear();
    voice.nextTime = 0;
  }

  private dismiss(voice: Voice): void {
    this.flush(voice);
    const decoder = voice.decoder;
    voice.decoder = null;
    if (decoder !== null && decoder.state !== "closed") {
      decoder.close();
    }
    voice.bus.disconnect();
    voice.gain.disconnect();
    for (const track of voice.tap?.stream.getTracks() ?? []) {
      track.stop();
    }
  }
}
