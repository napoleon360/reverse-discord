import {
  CLOSED_GATE,
  GATE_STALE_MS,
  IDLE_DETECTOR,
  autoThreshold,
  detectorSensitivity,
  isFresh,
  restDetector,
  stepDetector,
  stepGate,
  trackFloor,
  transmits,
} from "./voiceGate";
import type { DetectorState, GateState } from "./voiceGate";

const GATE_WORKLET = "rcord-voice-gate";
const WATCHDOG_MS = GATE_STALE_MS;
const SOUND_GRACE_MS = 150;
const GAIN_MAX = 2;

type SinkTarget = { setSinkId?: (sinkId: string) => Promise<void> };

type Graph = {
  context: AudioContext;
  source: MediaStreamAudioSourceNode | null;
  gate: AudioWorkletNode | null;
  micGain: GainNode | null;
  destination: MediaStreamAudioDestinationNode | null;
  monitor: GainNode;
};

export type OutgoingHandlers = {
  onTrack: (track: MediaStreamTrack | null, stream: MediaStream | null) => void;
  onSending: (sending: boolean) => void;
};

function cloned(microphone: MediaStream | null): MediaStream | null {
  const track = microphone?.getAudioTracks()[0];
  if (track === undefined) {
    return null;
  }
  try {
    return new MediaStream([track.clone()]);
  } catch {
    return null;
  }
}

function stopAll(stream: MediaStream | null): void {
  for (const track of stream?.getTracks() ?? []) {
    track.stop();
  }
}

function sourceOf(context: AudioContext, microphone: MediaStream | null): MediaStreamAudioSourceNode | null {
  if (microphone === null || microphone.getAudioTracks().length === 0) {
    return null;
  }
  try {
    return context.createMediaStreamSource(microphone);
  } catch {
    return null;
  }
}

export class OutgoingAudio {
  private microphone: MediaStream | null;
  private clone: MediaStream | null;
  private graph: Graph | null = null;
  private building: Promise<Graph | null> | null = null;
  private gateState: GateState = CLOSED_GATE;
  private lastLevelAt: number | null = null;
  private transmitting = true;
  private activation = false;
  private threshold = 0.02;
  private automatic = false;
  private ceiling: number | null = null;
  private floor: number | null = null;
  private detector: DetectorState = IDLE_DETECTOR;
  private gain = 1;
  private playing = 0;
  private sending: boolean | null = null;
  private outputDeviceId: string | null = null;
  private watchdog: ReturnType<typeof setInterval> | null = null;
  private closed = false;
  private readonly handlers: OutgoingHandlers;

  constructor(microphone: MediaStream | null, handlers: OutgoingHandlers) {
    this.microphone = microphone;
    this.handlers = handlers;
    this.clone = cloned(microphone);
  }

  get stream(): MediaStream | null {
    return this.graph?.destination?.stream ?? this.clone;
  }

  get track(): MediaStreamTrack | null {
    return this.stream?.getAudioTracks()[0] ?? null;
  }

  setTransmitting(transmitting: boolean): void {
    this.transmitting = transmitting;
    this.apply();
  }

  get sensitivity(): number {
    if (this.ceiling !== null) {
      return detectorSensitivity(this.detector, this.ceiling);
    }
    return this.automatic ? autoThreshold(this.floor) : this.threshold;
  }

  setGain(gain: number): void {
    this.gain = Number.isFinite(gain) ? Math.min(Math.max(gain, 0), GAIN_MAX) : 1;
    const node = this.graph?.micGain ?? null;
    if (node !== null) {
      node.gain.value = this.gain;
    } else if (this.gain !== 1) {
      void this.ensureMixer();
    }
  }

  setActivation(
    enabled: boolean,
    threshold: number,
    automatic: boolean = false,
    ceiling: number | null = null,
  ): void {
    this.activation = enabled;
    this.threshold = Number.isFinite(threshold) ? Math.min(Math.max(threshold, 0), 1) : 0.02;
    if (automatic !== this.automatic || ceiling !== this.ceiling) {
      this.automatic = automatic;
      this.ceiling = ceiling;
      this.floor = null;
      this.gateState = CLOSED_GATE;
      this.detector = IDLE_DETECTOR;
    }
    if (enabled) {
      void this.ensureGraph().then((graph) => graph?.gate?.port.postMessage(this.activation));
      this.startWatchdog();
    } else {
      this.graph?.gate?.port.postMessage(false);
      this.stopWatchdog();
      this.gateState = CLOSED_GATE;
      this.detector = restDetector(this.detector);
      this.lastLevelAt = null;
    }
    this.apply();
  }

  setOutput(deviceId: string | null): void {
    this.outputDeviceId = deviceId;
    const target = this.graph?.context as SinkTarget | undefined;
    if (target !== undefined && typeof target.setSinkId === "function") {
      void target.setSinkId(deviceId ?? "").catch(() => undefined);
    }
  }

  rebind(microphone: MediaStream | null): void {
    if (this.closed) {
      return;
    }
    this.microphone = microphone;
    this.detector = IDLE_DETECTOR;
    const graph = this.graph;
    if (graph !== null) {
      graph.source?.disconnect();
      graph.source = sourceOf(graph.context, microphone);
      if (graph.source !== null) {
        if (graph.gate !== null) {
          graph.source.connect(graph.gate);
        }
        if (graph.micGain !== null) {
          graph.source.connect(graph.micGain);
        }
      }
    }
    if (graph?.destination === null || graph?.destination === undefined) {
      stopAll(this.clone);
      this.clone = cloned(microphone);
      this.handlers.onTrack(this.track, this.stream);
    }
    this.apply();
  }

  async play(buffer: AudioBuffer, volume: number, maxSeconds: number): Promise<boolean> {
    const graph = await this.ensureMixer();
    if (graph === null || graph.destination === null || this.closed) {
      return false;
    }
    await graph.context.resume().catch(() => undefined);
    const source = graph.context.createBufferSource();
    source.buffer = buffer;
    const gain = graph.context.createGain();
    gain.gain.value = Number.isFinite(volume) ? Math.min(Math.max(volume, 0), 1) : 1;
    source.connect(gain);
    gain.connect(graph.destination);
    gain.connect(graph.monitor);
    this.playing += 1;
    this.apply();
    const length = Math.max(0, Math.min(buffer.duration, maxSeconds));
    return new Promise((resolve) => {
      let done = false;
      const finish = (): void => {
        if (done) {
          return;
        }
        done = true;
        clearTimeout(timer);
        source.onended = null;
        source.disconnect();
        gain.disconnect();
        this.playing = Math.max(0, this.playing - 1);
        this.apply();
        resolve(true);
      };
      const timer = setTimeout(() => {
        try {
          source.stop();
        } catch {
          source.disconnect();
        }
        finish();
      }, length * 1000 + SOUND_GRACE_MS);
      source.onended = finish;
      try {
        source.start(0, 0, length);
      } catch {
        finish();
      }
    });
  }

  close(): void {
    if (this.closed) {
      return;
    }
    this.closed = true;
    this.stopWatchdog();
    stopAll(this.clone);
    this.clone = null;
    const graph = this.graph;
    this.graph = null;
    if (graph !== null) {
      if (graph.gate !== null) {
        graph.gate.port.onmessage = null;
      }
      graph.source?.disconnect();
      stopAll(graph.destination?.stream ?? null);
      void graph.context.close().catch(() => undefined);
    }
  }

  private startWatchdog(): void {
    if (this.watchdog === null) {
      this.watchdog = setInterval(() => this.apply(), WATCHDOG_MS);
    }
  }

  private stopWatchdog(): void {
    if (this.watchdog !== null) {
      clearInterval(this.watchdog);
      this.watchdog = null;
    }
  }

  private level(value: unknown): void {
    if (typeof value !== "number" || this.closed || !this.activation) {
      return;
    }
    const now = performance.now();
    const level = value * this.gain;
    this.lastLevelAt = now;
    if (this.ceiling !== null) {
      this.detector = this.transmitting
        ? stepDetector(this.detector, level, this.ceiling, now)
        : restDetector(this.detector);
    } else {
      if (this.automatic) {
        this.floor = trackFloor(this.floor, level);
      }
      this.gateState = stepGate(this.gateState, level, this.sensitivity, now);
    }
    this.apply();
  }

  private apply(): void {
    if (this.closed) {
      return;
    }
    const now = performance.now();
    const gated = this.activation && (this.graph?.gate ?? null) !== null;
    const sending = transmits({
      transmitting: this.transmitting,
      activation: gated,
      gateOpen: this.ceiling !== null ? this.detector.open : this.gateState.open,
      fresh: isFresh(this.lastLevelAt, now),
      playing: this.playing > 0,
    });
    const track = this.track;
    if (track !== null && track.enabled !== sending) {
      track.enabled = sending;
    }
    if (sending !== this.sending) {
      this.sending = sending;
      this.handlers.onSending(sending);
    }
  }

  private ensureGraph(): Promise<Graph | null> {
    if (this.graph !== null) {
      return Promise.resolve(this.graph);
    }
    if (this.building === null) {
      this.building = this.build().finally(() => {
        this.building = null;
      });
    }
    return this.building;
  }

  private async build(): Promise<Graph | null> {
    if (typeof AudioContext !== "function" || this.closed) {
      return null;
    }
    let context: AudioContext;
    try {
      context = new AudioContext({ latencyHint: "interactive" });
    } catch {
      return null;
    }
    let gate: AudioWorkletNode | null = null;
    try {
      await context.audioWorklet.addModule(new URL("./voice-gate-worklet.js?no-inline", import.meta.url));
      gate = new AudioWorkletNode(context, GATE_WORKLET, {
        numberOfInputs: 1,
        numberOfOutputs: 0,
        channelCount: 1,
        channelCountMode: "explicit",
        channelInterpretation: "speakers",
      });
    } catch {
      gate = null;
    }
    if (this.closed) {
      void context.close().catch(() => undefined);
      return null;
    }
    const monitor = context.createGain();
    monitor.connect(context.destination);
    const source = sourceOf(context, this.microphone);
    if (gate !== null) {
      gate.port.onmessage = (event: MessageEvent) => this.level(event.data);
      gate.port.postMessage(this.activation);
      source?.connect(gate);
    }
    this.graph = { context, source, gate, micGain: null, destination: null, monitor };
    this.setOutput(this.outputDeviceId);
    void context.resume().catch(() => undefined);
    this.apply();
    return this.graph;
  }

  private async ensureMixer(): Promise<Graph | null> {
    const graph = await this.ensureGraph();
    if (graph === null || this.closed) {
      return null;
    }
    if (graph.destination !== null) {
      return graph;
    }
    const destination = graph.context.createMediaStreamDestination();
    const micGain = graph.context.createGain();
    micGain.gain.value = this.gain;
    graph.source?.connect(micGain);
    micGain.connect(destination);
    graph.micGain = micGain;
    graph.destination = destination;
    stopAll(this.clone);
    this.clone = null;
    this.handlers.onTrack(this.track, this.stream);
    this.sending = null;
    this.apply();
    return graph;
  }
}
