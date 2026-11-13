import type { Id, VideoSource } from "../api";
import { RelayCapture, RelayPlayback } from "./audio";
import type { PlaybackSettings } from "./audio";
import { RelayLink } from "./client";
import { KIND_AUDIO, NO_DEMAND, WATCH_MAX, sourceOf, streamKey } from "./protocol";
import type { RelayDemand, RelayFrame } from "./protocol";
import { detectRelaySupport, knownRelaySupport } from "./support";
import { RelayVideoReceiver, RelayVideoSender } from "./video";
import type { FlowStats } from "./video";

const HEARD_WINDOW_MS = 2_500;

type Viewing = { userId: Id; source: VideoSource; receiver: RelayVideoReceiver };

export class RelaySession {
  private readonly link: RelayLink;
  private readonly capture: RelayCapture;
  private readonly playback = new RelayPlayback();
  private readonly listeners = new Set<() => void>();
  private readonly senders = new Map<VideoSource, RelayVideoSender>();
  private readonly viewings = new Map<string, Viewing>();
  private readonly heard = new Map<Id, number>();
  private members = new Set<Id>();
  private relayed = new Set<Id>();
  private demand: RelayDemand = NO_DEMAND;
  private owner: object | null = null;
  private announced = true;
  private usable = false;
  private videoCapable: boolean;
  private closed = false;

  constructor(url: string, token: string) {
    this.videoCapable = knownRelaySupport()?.video ?? false;
    this.link = new RelayLink(url, token, {
      onReady: () => this.resumed(),
      onDown: () => this.suspended(),
      onPeers: (present, relayOnly) => this.listed(present, relayOnly),
      onDemand: (demand) => this.demanded(demand),
      onFrame: (frame) => this.received(frame),
    });
    this.capture = new RelayCapture((timestampUs, payload) => {
      this.link.sendMedia(KIND_AUDIO, false, timestampUs, payload);
    });
    void detectRelaySupport().then((support) => {
      if (this.closed) {
        return;
      }
      this.videoCapable = support.video;
      this.usable = support.audio;
      if (support.audio) {
        this.link.connect();
      }
      this.notify();
    });
  }

  get ready(): boolean {
    return this.link.ready;
  }

  get video(): boolean {
    return this.videoCapable;
  }

  get direct(): boolean {
    return this.announced;
  }

  get present(): ReadonlySet<Id> {
    return this.members;
  }

  get relayOnly(): ReadonlySet<Id> {
    return this.relayed;
  }

  subscribe(listener: () => void): () => void {
    this.listeners.add(listener);
    return () => {
      this.listeners.delete(listener);
    };
  }

  wake(): void {
    if (this.usable) {
      this.link.wake();
    }
  }

  announce(webrtc: boolean, unreachable: Id[]): void {
    this.announced = webrtc;
    this.link.setStatus(webrtc, unreachable);
  }

  adopt(owner: object, microphone: MediaStream | null, settings: PlaybackSettings): void {
    if (this.closed) {
      return;
    }
    if (this.owner !== owner) {
      this.dismissViewings();
    }
    this.owner = owner;
    this.capture.bind(microphone);
    this.playback.configure(settings);
  }

  release(owner: object): void {
    if (this.owner !== owner) {
      return;
    }
    this.owner = null;
    this.capture.bind(null);
    this.dismissViewings();
  }

  bindMicrophone(microphone: MediaStream | null): void {
    this.capture.bind(microphone);
  }

  setVolume(userId: Id, volume: number): void {
    this.playback.setVolume(userId, volume);
  }

  setSilenced(userId: Id, silenced: boolean): void {
    this.playback.setSilenced(userId, silenced);
  }

  setPlayback(enabled: boolean): void {
    this.playback.setEnabled(enabled);
  }

  setOutput(deviceId: string | null): void {
    this.playback.setOutput(deviceId);
  }

  hears(): Id[] {
    const now = performance.now();
    const recent: Id[] = [];
    for (const [userId, at] of this.heard) {
      if (now - at < HEARD_WINDOW_MS) {
        recent.push(userId);
      } else {
        this.heard.delete(userId);
      }
    }
    return recent;
  }

  publish(source: VideoSource, track: MediaStreamTrack | null): boolean {
    const existing = this.senders.get(source);
    if (track === null || !this.videoCapable || this.closed) {
      existing?.close();
      this.senders.delete(source);
      return false;
    }
    if (existing !== undefined) {
      existing.replaceTrack(track);
      return true;
    }
    const sender = new RelayVideoSender(source, track, this.link);
    this.senders.set(source, sender);
    sender.setDemand(this.demand[source], false);
    return true;
  }

  publishStats(source: VideoSource): FlowStats | null {
    return this.senders.get(source)?.stats() ?? null;
  }

  watch(userId: Id, source: VideoSource): MediaStream | null {
    if (!this.videoCapable || this.closed) {
      return null;
    }
    const key = streamKey(userId, source);
    const existing = this.viewings.get(key);
    if (existing !== undefined) {
      return existing.receiver.stream;
    }
    if (this.viewings.size >= WATCH_MAX) {
      return null;
    }
    const receiver = new RelayVideoReceiver(() => this.link.requestKeyframe(userId, source));
    this.viewings.set(key, { userId, source, receiver });
    this.syncWatch();
    return receiver.stream;
  }

  unwatch(userId: Id, source: VideoSource): void {
    const key = streamKey(userId, source);
    const viewing = this.viewings.get(key);
    if (viewing === undefined) {
      return;
    }
    this.viewings.delete(key);
    viewing.receiver.close();
    this.syncWatch();
  }

  watched(userId: Id, source: VideoSource): MediaStream | null {
    return this.viewings.get(streamKey(userId, source))?.receiver.stream ?? null;
  }

  videoStats(userId: Id, source: VideoSource): FlowStats | null {
    return this.viewings.get(streamKey(userId, source))?.receiver.stats() ?? null;
  }

  close(): void {
    if (this.closed) {
      return;
    }
    this.closed = true;
    this.owner = null;
    this.listeners.clear();
    this.link.close();
    this.capture.close();
    this.playback.close();
    for (const sender of this.senders.values()) {
      sender.close();
    }
    this.senders.clear();
    for (const viewing of this.viewings.values()) {
      viewing.receiver.close();
    }
    this.viewings.clear();
  }

  private notify(): void {
    for (const listener of [...this.listeners]) {
      listener();
    }
  }

  private syncWatch(): void {
    this.link.setWatch(
      [...this.viewings.values()].map((viewing) => ({ user_id: viewing.userId, source: viewing.source })),
    );
  }

  private dismissViewings(): void {
    if (this.viewings.size === 0) {
      return;
    }
    for (const viewing of this.viewings.values()) {
      viewing.receiver.close();
    }
    this.viewings.clear();
    this.syncWatch();
  }

  private applyDemand(keyframes: VideoSource[]): void {
    this.capture.setWanted(this.demand.audio);
    for (const [source, sender] of this.senders) {
      sender.setDemand(this.demand[source], keyframes.includes(source));
    }
  }

  private resumed(): void {
    for (const viewing of this.viewings.values()) {
      viewing.receiver.restart();
    }
    this.notify();
  }

  private suspended(): void {
    this.demand = NO_DEMAND;
    this.applyDemand([]);
    this.notify();
  }

  private listed(present: Id[], relayOnly: Id[]): void {
    this.members = new Set(present);
    this.relayed = new Set(relayOnly);
    this.playback.retain(this.members);
    for (const userId of this.heard.keys()) {
      if (!this.members.has(userId)) {
        this.heard.delete(userId);
      }
    }
    this.notify();
  }

  private demanded(demand: RelayDemand): void {
    this.demand = { ...demand, keyframe: [] };
    this.applyDemand(demand.keyframe);
  }

  private received(frame: RelayFrame): void {
    if (frame.kind === KIND_AUDIO) {
      this.heard.set(frame.sender, performance.now());
      this.playback.push(frame.sender, frame.timestampUs, frame.payload);
      return;
    }
    const source = sourceOf(frame.kind);
    if (source !== null) {
      this.viewings.get(streamKey(frame.sender, source))?.receiver.push(frame);
    }
  }
}
