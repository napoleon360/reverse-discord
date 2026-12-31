import type { Normalizer } from "./normalizer";
import type {
  Id,
  SfuAnswer,
  SfuPublication,
  SfuSubscription,
  StreamQuality,
  TurnServer,
  VideoSource,
} from "./api";
import type { Processing } from "./audioPrefs";
import type { MediaCipher } from "./mediaCipher";
import type { RelaySession } from "./relay/session";
import { SEALED_CODECS } from "./sealSupport";
import { OutgoingAudio } from "./outgoing";
import { withOpusParams, withoutAudioLevel } from "./sdp";
import {
  PROCESSING_OFF,
  ScreenShareError,
  audioIssueText,
  captureIssue,
  classifyShareFailure,
  displayMediaOptions,
  failureLine,
  failureName,
  keepSoundApart,
  playbackBlocked,
  retriedFailureKind,
  separatesTheCall,
  shouldRetryMinimal,
} from "./shareAudio";
import type { ShareSurface } from "./shareAudio";
import { handoverSettled, newHandover, settleHandovers } from "./handover";
import type { Handover, HeardMedia } from "./handover";
import { whisperReaches } from "./whisper";
import { scaledBitrate } from "./videoSaver";
import { gradeQuality } from "./voiceQuality";
import type { QualityGrade } from "./voiceQuality";
import { PROFILES, instanceCapped, recordUplink } from "./sharePresets";
import type { ShareProfile } from "./sharePresets";
import {
  CODEC_PREFERENCE,
  bestCodec,
  codecMime,
  codecOf,
  codecSupport,
  encoderKind,
  orderedCapabilities,
  supportsSingleLayerModes,
} from "./videoCodecs";
import type { CodecSupport, EncoderKind, VideoCodecName } from "./videoCodecs";

export type { ShareProfile } from "./sharePresets";
export { negotiateSfu } from "./sfuApi";
export { preferredQuality } from "./streamQualityPref";


export type VoiceMode = "sfu" | "p2p";

export type VoiceTransport = "pending" | "direct" | "relay";

export type TransportReport = {
  transport: VoiceTransport;
  relayPeers: Id[];
  videoReady: boolean;
};


export type ProbeToken = { token: string };

export type VoiceActivation = { enabled: boolean; threshold: number; automatic: boolean; ceiling?: number };

export type VideoStats = {
  width: number | null;
  height: number | null;
  fps: number | null;
  kbps: number | null;
  framesDecoded: number | null;
  codec: VideoCodecName | null;
  decoder: string | null;
  lossPercent: number | null;
};

export type LayerStats = {
  rid: string | null;
  width: number | null;
  height: number | null;
  fps: number | null;
  kbps: number | null;
  active: boolean;
  codec: VideoCodecName | null;
  encoder: EncoderKind | null;
  encoderName: string | null;
  limitation: string | null;
};

export type VoiceSignal =
  | { kind: "offer"; sdp: string }
  | { kind: "answer"; sdp: string }
  | {
      kind: "candidate";
      candidate: string;
      sdp_mid: string | null;
      sdp_mline_index: number | null;
    };

export type PeerStatus = "connecting" | "connected" | "failed";

export type QualityLevel = QualityGrade;

export type NetworkQuality = {
  rttMs: number | null;
  lossPercent: number | null;
  jitterMs: number | null;
  level: QualityLevel;
};

export type SfuRequest = {
  token?: string | null;
  session?: string | null;
  sdp?: string | null;
  subscriptions: SfuSubscription[];
  publications?: SfuPublication[];
  codecs?: CodecSupport;
};

export type AudioDevice = { id: string; label: string };

export type AudioDevices = { inputs: AudioDevice[]; outputs: AudioDevice[] };

export type MicrophoneTest = {
  stop: () => void;
  setLoopback: (enabled: boolean) => void;
  setGain: (gain: number) => void;
  setActivation: (activation: VoiceActivation) => void;
  retryGate: () => Promise<boolean>;
};

export type VoiceOptions = {
  mode: VoiceMode;
  selfId: Id;
  token: string | null;
  iceServers: string[];
  turn: TurnServer | null;
  participants: Id[];
  volumes: Record<Id, number>;
  inputDeviceId: string | null;
  outputDeviceId: string | null;
  microphoneEnabled: boolean;
  playbackEnabled: boolean;
  voiceActivation: VoiceActivation;
  processing: Processing;
  inputGain: number;
  outputGain: number;
  streamVolumes: Record<Id, number>;
  relay: RelaySession | null;
  cipher: MediaCipher | null;
  sendSignal: (userId: Id, signal: VoiceSignal) => void;
  onPeerStatus: (userId: Id, status: PeerStatus | null) => void;
  onLinkStatus: (status: PeerStatus) => void;
  onTransport: (report: TransportReport) => void;
  onSending: (sending: boolean) => void;
  onUngated: (ungated: boolean) => void;
  negotiate: (request: SfuRequest) => Promise<SfuAnswer>;
  probeToken: (() => Promise<ProbeToken>) | null;
  onSfuFailure: (failure: unknown) => void;
  onPlaybackBlocked?: (blocked: boolean) => void;
};

export type VolumeBoost = {
  source: MediaStreamAudioSourceNode;
  gain: GainNode;
  normal: Normalizer | null;
};

type Playback = {
  audio: HTMLAudioElement;
  stream: MediaStream | null;
  boost: VolumeBoost | null;
};

type VoicePeer = Playback & {
  connection: RTCPeerConnection;
  pendingCandidates: RTCIceCandidateInit[];
};

type SfuSlot = Playback & {
  transceiver: RTCRtpTransceiver;
  userId: Id | null;
  handover: Handover;
};

type ScreenOutlet = { transceiver: RTCRtpTransceiver };

type Published = { track: MediaStreamTrack; profile: ShareProfile };

type Watch = { userId: Id; source: VideoSource; quality: StreamQuality };

type VideoRoute = "sfu" | "relay";

type Viewing = Watch & { route: VideoRoute | null };

type ByteSample = { bytes: number; at: number };

type VideoSlot = {
  transceiver: RTCRtpTransceiver;
  stream: MediaStream;
  handover: Handover;
  watch: Watch | null;
  sample: ByteSample | null;
};

type Outlet = {
  source: VideoSource;
  transceiver: RTCRtpTransceiver;
  profile: ShareProfile;
  live: boolean;
  samples: Map<string, ByteSample>;
  codec: VideoCodecName | null;
};

type SfuLink = {
  connection: RTCPeerConnection;
  cipher: MediaCipher | null;
  sender: RTCRtpSender;
  slots: SfuSlot[];
  ears: SfuSlot[];
  wanted: Id[];
  videoSlots: VideoSlot[];
  outlets: Outlet[];
  screenOutlet: ScreenOutlet | null;
  probing: boolean;
  renegotiate: boolean;
  session: string | null;
  token: string | null;
  busy: boolean;
  dirty: boolean;
  handovers: number;
  negotiate: (request: SfuRequest) => Promise<SfuAnswer>;
  onFailure: (failure: unknown) => void;
};

type QualitySample = { lost: number; received: number };

export type VoiceConnection = {
  mode: VoiceMode;
  selfId: Id;
  microphone: MediaStream | null;
  outgoing: OutgoingAudio;
  published: Map<VideoSource, Published>;
  screenAudio: MediaStreamTrack | null;
  streamVolumes: Map<Id, number>;
  probeToken: (() => Promise<ProbeToken>) | null;
  prober: () => Promise<boolean>;
  linkOptions: VoiceOptions;
  members: Set<Id>;
  peers: Map<Id, VoicePeer>;
  watchdogs: Map<Id, ReturnType<typeof setTimeout>>;
  attempts: Map<Id, number>;
  sfu: SfuLink | null;
  volumes: Map<Id, number>;
  master: number;
  silenced: Set<Id>;
  hushed: Set<Id>;
  ducks: Map<Id, number>;
  duckGoal: Map<Id, number>;
  duckTimer: ReturnType<typeof setInterval> | null;
  normalizeAll: boolean;
  normalized: Set<Id>;
  context: AudioContext | null;
  outputDeviceId: string | null;
  configuration: RTCConfiguration;
  playback: boolean;
  closed: boolean;
  queue: Promise<void>;
  sample: QualitySample | null;
  cipher: MediaCipher | null;
  relay: RelaySession | null;
  relayOff: (() => void) | null;
  relayTimer: ReturnType<typeof setInterval> | null;
  whisper: Id[];
  joinedAt: number;
  relayGrace: number;
  lostAt: number | null;
  direct: boolean;
  roster: Map<Id, number | null>;
  viewings: Viewing[];
  report: TransportReport;
  sendSignal: (userId: Id, signal: VoiceSignal) => void;
  onPeerStatus: (userId: Id, status: PeerStatus | null) => void;
  onTransport: (report: TransportReport) => void;
};

export type SpeakingMonitor = { stop: () => void };

type SinkTarget = { setSinkId?: (sinkId: string) => Promise<void> };

export const VOLUME_MAX = 2;
const SPEAKING_THRESHOLD = 0.02;
const SPEAKING_HANGOVER_MS = 350;
const SPEAKING_POLL_MS = 80;
const ANALYSER_SIZE = 512;
const LEVEL_POLL_MS = 60;
const LEVEL_GAIN = 4;
const OPUS_MIME = "audio/opus";
const CALL_TIMEOUT_MS = 6_000;
const CALL_ATTEMPTS = 5;
const RELAY_GRACE_MS = 4_000;
const TURN_RELAY_GRACE_MS = 8_000;
const RELAY_ASSESS_MS = 500;
const SIMULCAST_RIDS = ["low", "mid", "high"];
const SCREEN_AUDIO_BITRATE = 96_000;
const STEREO_SEND = { stereo: "1", "sprop-stereo": "1", maxaveragebitrate: String(SCREEN_AUDIO_BITRATE) };
const STEREO_RECEIVE = { stereo: "1" };
const VOICE_SEND = { usedtx: "1" };
const PROBE_CONNECT_MS = 8_000;

export function profileFrameRate(profile: ShareProfile): number {
  return PROFILES[profile].fps;
}

export function profileCeilingKbps(profile: ShareProfile): number {
  return Math.max(...PROFILES[profile].layers.filter((layer) => layer.active).map((layer) => layer.maxBitrate)) / 1000;
}

function mediaDevices(): MediaDevices | null {
  const devices: MediaDevices | undefined = navigator.mediaDevices;
  return devices ?? null;
}

const releases = new WeakMap<MediaStream, () => void>();

export function holdRelease(stream: MediaStream, release: () => void): void {
  releases.set(stream, release);
}

type MicConstraints = { echoCancellation: boolean; noiseSuppression: boolean; autoGainControl: boolean };

async function openRawMicrophone(deviceId: string | null, constraints: MicConstraints): Promise<MediaStream | null> {
  const devices = mediaDevices();
  if (devices === null || typeof devices.getUserMedia !== "function") {
    return null;
  }
  if (deviceId !== null) {
    try {
      return await devices.getUserMedia({
        audio: { ...constraints, deviceId: { exact: deviceId } },
        video: false,
      });
    } catch {
      return openRawMicrophone(null, constraints);
    }
  }
  try {
    return await devices.getUserMedia({ audio: { ...constraints }, video: false });
  } catch {
    return null;
  }
}

export function openUnfilteredMicrophone(deviceId: string | null): Promise<MediaStream | null> {
  return openRawMicrophone(deviceId, { echoCancellation: false, noiseSuppression: false, autoGainControl: false });
}

async function openMicrophone(deviceId: string | null, processing: Processing): Promise<MediaStream | null> {
  const wanted = processing.advancedNoise || processing.aiNoise;
  const local = wanted && typeof AudioWorkletNode === "function";
  const raw = await openRawMicrophone(deviceId, {
    echoCancellation: processing.echoCancellation,
    noiseSuppression: processing.noiseSuppression || (wanted && !local),
    autoGainControl: processing.autoGainControl,
  });
  if (raw === null || !local) {
    return raw;
  }
  try {
    const { denoiseMicrophone } = await import("./noiseSuppression");
    const denoised = await denoiseMicrophone(raw, processing.aiNoise ? "rnnoise" : "advanced");
    if (denoised !== null) {
      releases.set(denoised.stream, denoised.release);
      return denoised.stream;
    }
  } catch {
    await raw.getAudioTracks()[0]?.applyConstraints({ noiseSuppression: true }).catch(() => undefined);
    return raw;
  }
  await raw.getAudioTracks()[0]?.applyConstraints({ noiseSuppression: true }).catch(() => undefined);
  return raw;
}

async function routeTo(target: SinkTarget, deviceId: string | null): Promise<void> {
  if (typeof target.setSinkId !== "function") {
    return;
  }
  try {
    await target.setSinkId(deviceId ?? "");
  } catch {
    return;
  }
}

export function canChooseOutput(): boolean {
  return typeof (HTMLMediaElement.prototype as SinkTarget).setSinkId === "function";
}

function releaseBoost(playback: Playback): void {
  if (playback.boost !== null) {
    playback.boost.normal?.stop();
    playback.boost.source.disconnect();
    playback.boost.gain.disconnect();
    playback.boost = null;
  }
}

let normalizerModule: typeof import("./normalizer") | null = null;
let normalizerLoading: Promise<void> | null = null;

function routeNormal(voice: VoiceConnection, context: AudioContext, boost: VolumeBoost, wanted: boolean): void {
  if (normalizerModule !== null) {
    normalizerModule.routeNormal(context, boost, wanted);
    return;
  }
  if (!wanted) {
    return;
  }
  normalizerLoading ??= import("./normalizer").then(
    (module) => {
      normalizerModule = module;
    },
    () => {
      normalizerLoading = null;
    },
  );
  void normalizerLoading.then(() => {
    if (!voice.closed) {
      setNormalization(voice, voice.normalizeAll, voice.normalized);
    }
  });
}

export function setNormalization(connection: VoiceConnection, all: boolean, users: Iterable<Id>): void {
  connection.normalizeAll = all;
  connection.normalized = new Set(users);
  for (const [owner, playback] of playbacks(connection)) {
    if (owner !== null) {
      applyVolume(connection, owner, playback);
    }
  }
}

export function directVoices(connection: VoiceConnection): Map<Id, HeardMedia> {
  const now = performance.now();
  const voices = new Map<Id, HeardMedia>();
  for (const [owner, playback] of playbacks(connection)) {
    if (owner !== null && playback.stream !== null && playback.stream.getAudioTracks().length > 0) {
      const slot = connection.sfu?.slots.find((candidate) => candidate.userId === owner);
      voices.set(owner, { stream: playback.stream, settled: slot === undefined || handoverSettled(slot.handover, now) });
    }
  }
  const sent = connection.outgoing.stream;
  if (sent !== null && sent.getAudioTracks().length > 0) {
    voices.set(connection.selfId, { stream: sent, settled: true });
  }
  return voices;
}

function relayedFrom(connection: VoiceConnection, userId: Id): boolean {
  return connection.report.transport === "relay" || connection.report.relayPeers.includes(userId);
}

export function heardVoices(connection: VoiceConnection): Map<Id, HeardMedia> {
  const voices = new Map<Id, HeardMedia>();
  for (const [owner, media] of directVoices(connection)) {
    if (owner === connection.selfId || !relayedFrom(connection, owner)) {
      voices.set(owner, media);
    }
  }
  for (const [owner, stream] of connection.relay?.tappedVoices() ?? []) {
    if (relayedFrom(connection, owner)) {
      voices.set(owner, { stream, settled: true });
    }
  }
  return voices;
}

export function watchedScreen(connection: VoiceConnection, userId: Id): { video: HeardMedia | null; sound: HeardMedia | null } {
  const viewing = connection.viewings.find((candidate) => watches(candidate, userId, "screen"));
  if (viewing === undefined || connection.closed) {
    return { video: null, sound: null };
  }
  const now = performance.now();
  if (viewing.route === "relay") {
    const video = connection.relay?.watched(userId, "screen") ?? null;
    const sound = connection.relay?.tappedScreen(userId) ?? null;
    return {
      video: video === null ? null : { stream: video, settled: true },
      sound: sound === null ? null : { stream: sound, settled: true },
    };
  }
  const slot = connection.sfu?.videoSlots.find((candidate) => watches(candidate.watch, userId, "screen"));
  const ear = connection.sfu?.ears.find((candidate) => candidate.userId === userId);
  return {
    video: slot === undefined ? null : { stream: slot.stream, settled: handoverSettled(slot.handover, now) },
    sound:
      ear === undefined || ear.stream === null
        ? null
        : { stream: ear.stream, settled: handoverSettled(ear.handover, now) },
  };
}

function boostContext(voice: VoiceConnection): AudioContext | null {
  if (voice.context !== null) {
    return voice.context;
  }
  if (typeof AudioContext !== "function") {
    return null;
  }
  try {
    voice.context = new AudioContext();
    void routeTo(voice.context as SinkTarget, voice.outputDeviceId);
  } catch {
    voice.context = null;
  }
  return voice.context;
}

function clampVolume(volume: number): number {
  return Number.isFinite(volume) ? Math.min(Math.max(volume, 0), VOLUME_MAX) : 1;
}

function applyVolume(voice: VoiceConnection, userId: Id, playback: Playback): void {
  const volume = voice.silenced.has(userId) || voice.hushed.has(userId)
    ? 0
    : clampVolume(voice.volumes.get(userId) ?? 1) * voice.master * (voice.ducks.get(userId) ?? 1);
  const normal = voice.normalizeAll || voice.normalized.has(userId);
  const context = (volume > 1 || normal) && playback.stream !== null ? boostContext(voice) : null;
  if (context === null || playback.stream === null) {
    releaseBoost(playback);
    playback.audio.volume = Math.min(volume, 1);
    playback.audio.muted = !voice.playback;
    return;
  }
  if (playback.boost === null) {
    const source = context.createMediaStreamSource(playback.stream);
    const gain = context.createGain();
    source.connect(gain);
    gain.connect(context.destination);
    playback.boost = { source, gain, normal: null };
  }
  routeNormal(voice, context, playback.boost, normal);
  playback.boost.gain.gain.value = voice.playback ? volume : 0;
  playback.audio.volume = 1;
  playback.audio.muted = true;
  void context.resume().catch(() => undefined);
}

function createPlayback(voice: VoiceConnection): Playback {
  const audio = new Audio();
  audio.autoplay = true;
  audio.muted = !voice.playback;
  void routeTo(audio as SinkTarget, voice.outputDeviceId);
  return { audio, stream: null, boost: null };
}

function attach(voice: VoiceConnection, userId: Id | null, playback: Playback, track: MediaStreamTrack, stream: MediaStream): void {
  track.enabled = voice.playback;
  if (playback.stream !== stream) {
    releaseBoost(playback);
    playback.stream = stream;
  }
  playback.audio.srcObject = stream;
  if (userId !== null) {
    applyVolume(voice, userId, playback);
  } else {
    playback.audio.muted = true;
  }
  void playback.audio.play().catch((failure: unknown) => noteBlocked(voice, failure));
}

function noteBlocked(voice: VoiceConnection, failure: unknown): void {
  if (playbackBlocked(failure)) {
    voice.linkOptions.onPlaybackBlocked?.(true);
  }
}

function detach(playback: Playback): void {
  releaseBoost(playback);
  playback.stream = null;
  playback.audio.srcObject = null;
}

function releasePeer(peer: VoicePeer): void {
  detach(peer);
  peer.connection.ontrack = null;
  peer.connection.onicecandidate = null;
  peer.connection.onconnectionstatechange = null;
  peer.connection.close();
  peer.pendingCandidates.length = 0;
}

function peerStatus(state: RTCPeerConnectionState): PeerStatus {
  if (state === "connected") {
    return "connected";
  }
  return state === "failed" || state === "closed" ? "failed" : "connecting";
}

function preferOpus(transceiver: RTCRtpTransceiver): void {
  if (typeof transceiver.setCodecPreferences !== "function") {
    return;
  }
  const capabilities = RTCRtpReceiver.getCapabilities?.("audio");
  const opus = capabilities?.codecs.filter((codec) => codec.mimeType.toLowerCase() === OPUS_MIME) ?? [];
  if (opus.length === 0) {
    return;
  }
  try {
    transceiver.setCodecPreferences(opus);
  } catch {
    return;
  }
}

function preferVideo(
  transceiver: RTCRtpTransceiver,
  allowed: readonly VideoCodecName[] = CODEC_PREFERENCE,
  first: VideoCodecName | null = null,
): void {
  if (typeof transceiver.setCodecPreferences !== "function") {
    return;
  }
  const codecs = RTCRtpReceiver.getCapabilities?.("video")?.codecs ?? [];
  const ordered = orderedCapabilities(codecs, allowed, first);
  if (ordered.length === 0) {
    return;
  }
  try {
    transceiver.setCodecPreferences(ordered);
  } catch {
    return;
  }
}

let localSupport: Promise<CodecSupport> | null = null;

async function smoothEncoders(codecs: readonly VideoCodecName[]): Promise<Set<VideoCodecName> | null> {
  const capabilities = (navigator as { mediaCapabilities?: { encodingInfo?: (config: unknown) => Promise<{ supported: boolean; smooth: boolean }> } })
    .mediaCapabilities;
  if (typeof capabilities?.encodingInfo !== "function") {
    return null;
  }
  const smooth = new Set<VideoCodecName>();
  for (const codec of codecs) {
    try {
      const info = await capabilities.encodingInfo({
        type: "webrtc",
        video: { contentType: codecMime(codec), width: 1920, height: 1080, bitrate: 6_000_000, framerate: 30 },
      });
      if (info.supported && info.smooth) {
        smooth.add(codec);
      }
    } catch {
      continue;
    }
  }
  return smooth;
}

export function localCodecs(): Promise<CodecSupport> {
  if (localSupport === null) {
    localSupport = (async () => {
      const sendable = RTCRtpSender.getCapabilities?.("video")?.codecs ?? [];
      const receivable = RTCRtpReceiver.getCapabilities?.("video")?.codecs ?? [];
      const listed = codecSupport(sendable, receivable);
      const smooth = await smoothEncoders(listed.send).catch(() => null);
      return codecSupport(sendable, receivable, smooth);
    })();
  }
  return localSupport;
}

function preferOutletCodec(outlet: Outlet, support: CodecSupport): void {
  preferVideo(outlet.transceiver, support.send.length > 0 ? support.send : ["vp8"], outlet.codec ?? bestCodec(support));
}

let uplinkLimitKbps: number | null = null;

export function measuredUplinkKbps(): number | null {
  return uplinkLimitKbps;
}

export function captureConstraints(profile: ShareProfile, fps: number = PROFILES[profile].fps): MediaTrackConstraints {
  const { width, height } = PROFILES[profile];
  const rate = Math.min(Math.max(Math.round(fps), 1), PROFILES[profile].fps);
  return {
    width: { ideal: width },
    height: { ideal: height },
    frameRate: { ideal: rate, max: rate },
  };
}

let videoSaver = false;

export function saveVideoData(on: boolean): void {
  videoSaver = on;
}

let layerCapKbps: number | null = null;

function capped(bitrate: number): number {
  return instanceCapped(scaledBitrate(bitrate, videoSaver), layerCapKbps);
}

function simulcastEncodings(profile: ShareProfile): RTCRtpEncodingParameters[] {
  const singleLayer = supportsSingleLayerModes(RTCRtpSender.getCapabilities?.("video")?.codecs);
  return PROFILES[profile].layers.map((layer, index) => {
    const encoding: RTCRtpEncodingParameters & { scalabilityMode?: string } = {
      rid: SIMULCAST_RIDS[index],
      active: layer.active,
      scaleResolutionDownBy: layer.scale,
      maxBitrate: capped(layer.maxBitrate),
      maxFramerate: layer.fps,
    };
    if (singleLayer) {
      encoding.scalabilityMode = "L1T1";
    }
    return encoding;
  });
}

export function contentHintFor(source: VideoSource, fps: number): "motion" | "text" {
  return source === "camera" || fps > 30 ? "motion" : "text";
}

export function degradationFor(source: VideoSource, fps: number): RTCDegradationPreference {
  if (source === "camera") {
    return "balanced";
  }
  return fps > 30 ? "maintain-framerate" : "maintain-resolution";
}

async function applyProfile(outlet: Outlet): Promise<void> {
  const sender = outlet.transceiver.sender;
  const parameters = sender.getParameters();
  const plan = PROFILES[outlet.profile];
  const layers = plan.layers;
  if (parameters.encodings.length === 0) {
    return;
  }
  const single = parameters.encodings.length === 1;
  const ceiling = Math.max(...layers.filter((layer) => layer.active).map((layer) => layer.maxBitrate));
  parameters.encodings.forEach((encoding, index) => {
    const layer = layers[Math.min(index, layers.length - 1)];
    encoding.active = outlet.live && (single || layer.active);
    encoding.scaleResolutionDownBy = single ? 1 : layer.scale;
    encoding.maxBitrate = capped(single ? ceiling : layer.maxBitrate);
    encoding.maxFramerate = single ? plan.fps : layer.fps;
  });
  (parameters as RTCRtpSendParameters & { degradationPreference?: RTCDegradationPreference }).degradationPreference =
    degradationFor(outlet.source, plan.fps);
  const track = sender.track;
  if (track !== null && track.kind === "video") {
    track.contentHint = contentHintFor(outlet.source, plan.fps);
  }
  try {
    await sender.setParameters(parameters);
  } catch {
    return;
  }
}

function createPeer(voice: VoiceConnection, userId: Id, initiator: boolean): VoicePeer {
  const previous = voice.peers.get(userId);
  if (previous) {
    releasePeer(previous);
  }
  const connection = new RTCPeerConnection(voice.configuration);
  const peer: VoicePeer = { ...createPlayback(voice), connection, pendingCandidates: [] };
  const current = (): boolean => !voice.closed && voice.peers.get(userId) === peer;

  connection.ontrack = (event: RTCTrackEvent) => {
    const stream = event.streams[0] ?? new MediaStream([event.track]);
    attach(voice, userId, peer, event.track, stream);
  };
  connection.onicecandidate = (event: RTCPeerConnectionIceEvent) => {
    const candidate = event.candidate;
    if (candidate === null || !current()) {
      return;
    }
    voice.sendSignal(userId, {
      kind: "candidate",
      candidate: candidate.candidate,
      sdp_mid: candidate.sdpMid,
      sdp_mline_index: candidate.sdpMLineIndex,
    });
  };
  connection.onconnectionstatechange = () => {
    if (!current()) {
      return;
    }
    if (connection.connectionState === "connected") {
      disarm(voice, userId);
      voice.attempts.delete(userId);
    }
    voice.onPeerStatus(userId, peerStatus(connection.connectionState));
    assess(voice);
  };

  const outgoing = voice.outgoing.stream;
  const tracks = outgoing?.getAudioTracks() ?? [];
  if (outgoing !== null) {
    for (const track of tracks) {
      connection.addTrack(track, outgoing);
    }
    if (!whisperReaches(voice.whisper, userId)) {
      aim(peer, null);
    }
  }
  if (initiator && tracks.length === 0) {
    connection.addTransceiver("audio", { direction: "recvonly" });
  }
  protectPeer(voice, userId, connection);
  voice.peers.set(userId, peer);
  enroll(voice, userId);
  voice.onPeerStatus(userId, "connecting");
  return peer;
}

function protectPeer(voice: VoiceConnection, userId: Id, connection: RTCPeerConnection): void {
  const cipher = voice.cipher;
  if (cipher === null) {
    return;
  }
  for (const { sender, receiver } of connection.getTransceivers()) {
    cipher.protect(sender, "send", "voice", null);
    cipher.protect(receiver, "receive", "voice", userId);
  }
}

function protectLink(link: SfuLink): void {
  const cipher = link.cipher;
  if (cipher === null) {
    return;
  }
  cipher.protect(link.sender, "send", "voice", null);
  for (const outlet of link.outlets) {
    cipher.protect(outlet.transceiver.sender, "send", outlet.source, null);
  }
  if (link.screenOutlet !== null) {
    cipher.protect(link.screenOutlet.transceiver.sender, "send", "screen-audio", null);
  }
  for (const slot of link.slots) {
    cipher.protect(slot.transceiver.receiver, "receive", "voice", slot.userId);
  }
  for (const ear of link.ears) {
    cipher.protect(ear.transceiver.receiver, "receive", "screen-audio", ear.userId);
  }
  for (const slot of link.videoSlots) {
    cipher.protect(slot.transceiver.receiver, "receive", slot.watch?.source ?? "camera", slot.watch?.userId ?? null);
  }
  cipher.guard(link.connection);
}

function sealedOnly(codecs: readonly VideoCodecName[]): VideoCodecName[] {
  return codecs.filter((codec) => (SEALED_CODECS as readonly VideoCodecName[]).includes(codec));
}

function enroll(voice: VoiceConnection, userId: Id): void {
  if (!voice.roster.has(userId)) {
    voice.roster.set(userId, performance.now());
  }
}

async function flushCandidates(peer: VoicePeer): Promise<void> {
  const queued = peer.pendingCandidates.splice(0);
  for (const candidate of queued) {
    await peer.connection.addIceCandidate(candidate);
  }
}

function initiates(voice: VoiceConnection, userId: Id): boolean {
  try {
    return BigInt(voice.selfId) < BigInt(userId);
  } catch {
    return voice.selfId < userId;
  }
}

function disarm(voice: VoiceConnection, userId: Id): void {
  const timer = voice.watchdogs.get(userId);
  if (timer !== undefined) {
    clearTimeout(timer);
    voice.watchdogs.delete(userId);
  }
}

function arm(voice: VoiceConnection, userId: Id, peer: VoicePeer): void {
  disarm(voice, userId);
  voice.watchdogs.set(
    userId,
    setTimeout(() => {
      voice.watchdogs.delete(userId);
      const attempts = voice.attempts.get(userId) ?? 0;
      const stalled =
        !voice.closed &&
        voice.peers.get(userId) === peer &&
        peer.connection.connectionState !== "connected";
      if (stalled && attempts < CALL_ATTEMPTS) {
        voice.attempts.set(userId, attempts + 1);
        void enqueue(voice, userId, () => callPeer(voice, userId));
      }
    }, CALL_TIMEOUT_MS),
  );
}

async function callPeer(voice: VoiceConnection, userId: Id): Promise<void> {
  const peer = createPeer(voice, userId, true);
  const offer = await peer.connection.createOffer();
  await peer.connection.setLocalDescription(offer);
  if (!voice.closed && voice.peers.get(userId) === peer && offer.sdp) {
    voice.sendSignal(userId, { kind: "offer", sdp: offer.sdp });
    arm(voice, userId, peer);
  }
}

function settleRemote(connection: RTCPeerConnection, cipher: MediaCipher | null, type: "offer" | "answer", sdp: string): Promise<void> {
  return connection.setRemoteDescription({ type, sdp: cipher === null ? sdp : withoutAudioLevel(sdp) });
}

async function answerPeer(voice: VoiceConnection, userId: Id, sdp: string): Promise<void> {
  const peer = createPeer(voice, userId, false);
  await settleRemote(peer.connection, voice.cipher, "offer", sdp);
  protectPeer(voice, userId, peer.connection);
  await flushCandidates(peer);
  const answer = await peer.connection.createAnswer();
  await peer.connection.setLocalDescription(answer);
  if (!voice.closed && voice.peers.get(userId) === peer && answer.sdp) {
    voice.sendSignal(userId, { kind: "answer", sdp: answer.sdp });
  }
}

async function applySignal(voice: VoiceConnection, userId: Id, signal: VoiceSignal): Promise<void> {
  if (voice.closed || voice.mode !== "p2p") {
    return;
  }
  if (signal.kind === "offer") {
    await answerPeer(voice, userId, signal.sdp);
    return;
  }
  const peer = voice.peers.get(userId);
  if (!peer) {
    return;
  }
  if (signal.kind === "answer") {
    if (peer.connection.signalingState === "have-local-offer") {
      await settleRemote(peer.connection, voice.cipher, "answer", signal.sdp);
      await flushCandidates(peer);
    }
    return;
  }
  const candidate: RTCIceCandidateInit = {
    candidate: signal.candidate,
    sdpMid: signal.sdp_mid,
    sdpMLineIndex: signal.sdp_mline_index,
  };
  if (peer.connection.remoteDescription === null) {
    peer.pendingCandidates.push(candidate);
  } else {
    await peer.connection.addIceCandidate(candidate);
  }
}

function enqueue(voice: VoiceConnection, userId: Id, task: () => Promise<void>): Promise<void> {
  const settled = voice.queue.then(task).catch(() => {
    if (!voice.closed && voice.peers.has(userId)) {
      voice.onPeerStatus(userId, "failed");
    }
  });
  voice.queue = settled;
  return settled;
}

export function handleVoiceSignal(
  voice: VoiceConnection,
  userId: Id,
  signal: VoiceSignal,
): Promise<void> {
  return enqueue(voice, userId, () => applySignal(voice, userId, signal));
}

function subscriptions(link: SfuLink): SfuSubscription[] {
  const listed: SfuSubscription[] = [];
  for (const slot of link.slots) {
    const mid = slot.transceiver.mid;
    if (slot.userId !== null && mid !== null) {
      listed.push({ mid, user_id: slot.userId });
    }
  }
  for (const slot of link.videoSlots) {
    const mid = slot.transceiver.mid;
    if (slot.watch !== null && mid !== null) {
      listed.push({
        mid,
        user_id: slot.watch.userId,
        source: slot.watch.source,
        quality: slot.watch.quality,
      });
    }
  }
  for (const ear of link.ears) {
    const mid = ear.transceiver.mid;
    if (ear.userId !== null && mid !== null) {
      listed.push({ mid, user_id: ear.userId, source: "screen", track: "audio" });
    }
  }
  return listed;
}

function publications(link: SfuLink): SfuPublication[] {
  const listed: SfuPublication[] = [];
  for (const outlet of link.outlets) {
    const mid = outlet.transceiver.mid;
    if (mid !== null) {
      listed.push({ mid, source: outlet.source, profile: outlet.profile });
    }
  }
  const mid = link.screenOutlet?.transceiver.mid ?? null;
  if (mid !== null) {
    listed.push({ mid, source: "screen", track: "audio" });
  }
  return listed;
}

function streamVolume(voice: VoiceConnection, userId: Id | null): number {
  const volume = userId === null ? 0 : (voice.streamVolumes.get(userId) ?? 1);
  return Number.isFinite(volume) ? Math.min(Math.max(volume, 0), 1) : 1;
}

function applyEar(voice: VoiceConnection, link: SfuLink, ear: SfuSlot): void {
  ear.audio.volume = Math.min(streamVolume(voice, ear.userId) * voice.master, 1);
  ear.audio.muted = !voice.playback || ear.userId === null || link.probing;
  if (!ear.audio.muted && ear.audio.srcObject !== null && ear.audio.paused) {
    void ear.audio.play().catch((failure: unknown) => noteBlocked(voice, failure));
  }
}

function earSlot(voice: VoiceConnection, link: SfuLink): SfuSlot {
  const transceiver = link.connection.addTransceiver("audio", { direction: "recvonly" });
  preferOpus(transceiver);
  const ear: SfuSlot = { ...createPlayback(voice), transceiver, userId: null, handover: newHandover() };
  ear.audio.muted = true;
  link.ears.push(ear);
  return ear;
}

function hearScreen(voice: VoiceConnection, link: SfuLink, userId: Id): boolean {
  if (link.ears.some((ear) => ear.userId === userId)) {
    return false;
  }
  let ear = link.ears.find((candidate) => candidate.userId === null);
  let added = false;
  if (ear === undefined) {
    ear = earSlot(voice, link);
    added = true;
  }
  ear.userId = userId;
  handOver(link, ear.handover);
  applyEar(voice, link, ear);
  return added;
}

function muteScreen(voice: VoiceConnection, link: SfuLink, userId: Id): void {
  for (const ear of link.ears) {
    if (ear.userId === userId) {
      ear.userId = null;
      applyEar(voice, link, ear);
    }
  }
}

function senderMids(link: SfuLink): Set<string> {
  const mid = link.screenOutlet?.transceiver.mid ?? null;
  return new Set(mid === null ? [] : [mid]);
}

function uplinkMids(link: SfuLink): Set<string> {
  const uplink = link.connection.getTransceivers().find((transceiver) => transceiver.sender === link.sender);
  const mid = uplink?.mid ?? null;
  return new Set(mid === null ? [] : [mid]);
}

async function applyScreenAudioBitrate(link: SfuLink): Promise<void> {
  const sender = link.screenOutlet?.transceiver.sender;
  if (sender === undefined) {
    return;
  }
  const parameters = sender.getParameters();
  if (parameters.encodings.length === 0) {
    return;
  }
  for (const encoding of parameters.encodings) {
    encoding.maxBitrate = SCREEN_AUDIO_BITRATE;
  }
  await sender.setParameters(parameters).catch(() => undefined);
}

async function describeLocally(connection: RTCPeerConnection, offer: RTCSessionDescriptionInit): Promise<string | null> {
  const sdp = offer.sdp ?? null;
  if (sdp === null) {
    await connection.setLocalDescription(offer);
    return null;
  }
  const stereo = withOpusParams(sdp, null, STEREO_RECEIVE);
  try {
    await connection.setLocalDescription({ type: "offer", sdp: stereo });
    return stereo;
  } catch {
    await connection.setLocalDescription(offer);
    return sdp;
  }
}

function watches(watch: Watch | null, userId: Id, source: VideoSource): boolean {
  return watch !== null && watch.userId === userId && watch.source === source;
}

function videoSlot(link: SfuLink): VideoSlot {
  const transceiver = link.connection.addTransceiver("video", { direction: "recvonly" });
  preferVideo(transceiver, link.cipher === null ? listedReceivers() : sealedOnly(listedReceivers()));
  const slot: VideoSlot = {
    transceiver,
    stream: new MediaStream([transceiver.receiver.track]),
    handover: newHandover(),
    watch: null,
    sample: null,
  };
  link.videoSlots.push(slot);
  return slot;
}

function receiverSlot(voice: VoiceConnection, link: SfuLink): SfuSlot {
  const transceiver = link.connection.addTransceiver("audio", { direction: "recvonly" });
  preferOpus(transceiver);
  const slot: SfuSlot = { ...createPlayback(voice), transceiver, userId: null, handover: newHandover() };
  link.slots.push(slot);
  return slot;
}

function handOver(link: SfuLink, handover: Handover): void {
  link.handovers += 1;
  handover.turn = link.handovers;
  handover.settledAt = null;
}

function settleSlots(link: SfuLink, asked: number): void {
  settleHandovers(
    [...link.slots, ...link.ears, ...link.videoSlots].map((slot) => slot.handover),
    asked,
    performance.now(),
  );
}

function reconcileSlots(voice: VoiceConnection, link: SfuLink): boolean {
  for (const slot of link.slots) {
    if (slot.userId !== null && !link.wanted.includes(slot.userId)) {
      slot.userId = null;
      releaseBoost(slot);
      slot.audio.muted = true;
    }
  }
  let added = false;
  for (const userId of link.wanted) {
    if (link.slots.some((slot) => slot.userId === userId)) {
      continue;
    }
    let slot = link.slots.find((candidate) => candidate.userId === null);
    if (slot === undefined) {
      slot = receiverSlot(voice, link);
      added = true;
    }
    slot.userId = userId;
    handOver(link, slot.handover);
    applyVolume(voice, userId, slot);
    if (link.probing) {
      silence(slot);
    }
  }
  return added;
}

async function syncOnce(voice: VoiceConnection, link: SfuLink): Promise<void> {
  const added = reconcileSlots(voice, link) || link.renegotiate;
  protectLink(link);
  const asked = link.handovers;
  if (link.session !== null && !added) {
    const answer = await link.negotiate({ session: link.session, subscriptions: subscriptions(link) });
    link.session = answer.session;
    layerCapKbps = answer.limits.layer_kbps;
    settleSlots(link, asked);
    for (const update of answer.codecs) {
      adoptOn(voice, link, update.source, update.codec);
    }
    return;
  }
  link.renegotiate = false;
  const listed = await localCodecs();
  const support: CodecSupport =
    link.cipher === null ? listed : { send: sealedOnly(listed.send), receive: sealedOnly(listed.receive) };
  protectLink(link);
  for (const outlet of link.outlets) {
    preferOutletCodec(outlet, support);
  }
  const offer = await link.connection.createOffer();
  const sdp = await describeLocally(link.connection, offer);
  if (voice.closed || sdp === null) {
    return;
  }
  const request: SfuRequest =
    link.session === null
      ? { token: link.token, sdp, subscriptions: subscriptions(link) }
      : { session: link.session, sdp, subscriptions: subscriptions(link) };
  request.publications = publications(link);
  request.codecs = support;
  const answer = await link.negotiate(request);
  link.token = null;
  link.session = answer.session;
  layerCapKbps = answer.limits.layer_kbps;
  for (const update of answer.codecs) {
    adoptOn(voice, link, update.source, update.codec);
  }
  if (voice.closed || answer.sdp === null) {
    return;
  }
  const remote = withOpusParams(
    withOpusParams(answer.sdp, senderMids(link), STEREO_SEND),
    uplinkMids(link),
    VOICE_SEND,
  );
  await settleRemote(link.connection, link.cipher, "answer", remote);
  settleSlots(link, asked);
  await Promise.all([...link.outlets.map((outlet) => applyProfile(outlet)), applyScreenAudioBitrate(link)]);
}

function listedReceivers(): VideoCodecName[] {
  const listed = codecSupport([], RTCRtpReceiver.getCapabilities?.("video")?.codecs ?? []).receive;
  return listed.length > 0 ? listed : ["vp8"];
}

function adoptOn(voice: VoiceConnection, link: SfuLink, source: VideoSource, codec: VideoCodecName): boolean {
  const outlet = link.outlets.find((candidate) => candidate.source === source);
  if (outlet === undefined || outlet.codec === codec) {
    return false;
  }
  outlet.codec = codec;
  link.renegotiate = true;
  void scheduleSync(voice, link);
  return true;
}

export function adoptCodec(connection: VoiceConnection, payload: Record<string, unknown>): boolean {
  const link = connection.sfu;
  const codec = typeof payload.codec === "string" ? codecOf(`video/${payload.codec}`) : null;
  const source = payload.source === "screen" || payload.source === "camera" ? payload.source : null;
  if (connection.closed || link === null || codec === null || source === null) {
    return false;
  }
  return adoptOn(connection, link, source, codec);
}

function scheduleSync(voice: VoiceConnection, link: SfuLink): Promise<void> {
  link.dirty = true;
  if (link.busy) {
    return Promise.resolve();
  }
  link.busy = true;
  return (async () => {
    try {
      while (link.dirty && !voice.closed && voice.sfu === link) {
        link.dirty = false;
        await syncOnce(voice, link);
      }
    } catch (failure) {
      if (!voice.closed && voice.sfu === link) {
        link.onFailure(failure);
      }
    } finally {
      link.busy = false;
    }
  })();
}

function silence(slot: SfuSlot): void {
  releaseBoost(slot);
  slot.audio.muted = true;
}

function buildLink(voice: VoiceConnection, token: string | null, probing: boolean): SfuLink {
  const options = voice.linkOptions;
  const connection = new RTCPeerConnection(voice.configuration);
  const track = voice.outgoing.track;
  const stream = voice.outgoing.stream;
  const uplink = connection.addTransceiver(track ?? "audio", {
    direction: "sendonly",
    streams: stream !== null ? [stream] : [],
  });
  preferOpus(uplink);
  const link: SfuLink = {
    connection,
    cipher: voice.cipher,
    sender: uplink.sender,
    slots: [],
    ears: [],
    wanted: [...voice.members],
    videoSlots: [],
    outlets: [],
    screenOutlet: null,
    probing,
    renegotiate: false,
    session: null,
    token,
    busy: false,
    dirty: false,
    handovers: 0,
    negotiate: options.negotiate,
    onFailure: options.onSfuFailure,
  };
  connection.ontrack = (event: RTCTrackEvent) => {
    const slot = link.slots.find((candidate) => candidate.transceiver === event.transceiver);
    if (slot !== undefined) {
      attach(voice, slot.userId, slot, event.track, new MediaStream([event.track]));
      if (link.probing) {
        silence(slot);
      }
      return;
    }
    const ear = link.ears.find((candidate) => candidate.transceiver === event.transceiver);
    if (ear !== undefined) {
      attach(voice, null, ear, event.track, new MediaStream([event.track]));
      applyEar(voice, link, ear);
    }
  };
  protectLink(link);
  return link;
}

function watchLink(voice: VoiceConnection, link: SfuLink): void {
  link.connection.onconnectionstatechange = () => {
    if (voice.closed || voice.sfu !== link) {
      return;
    }
    const status = peerStatus(link.connection.connectionState);
    voice.linkOptions.onLinkStatus(status);
    assess(voice);
    if (status === "failed") {
      link.onFailure(new Error("La connexion au relais vocal a échoué"));
    }
  };
}

function openSfu(voice: VoiceConnection, options: VoiceOptions): SfuLink {
  const link = buildLink(voice, options.token, false);
  watchLink(voice, link);
  options.onLinkStatus("connecting");
  return link;
}

function closeLink(link: SfuLink): void {
  link.connection.ontrack = null;
  link.connection.onconnectionstatechange = null;
  for (const slot of [...link.slots, ...link.ears]) {
    detach(slot);
  }
  link.slots.length = 0;
  link.ears.length = 0;
  link.videoSlots.length = 0;
  link.outlets.length = 0;
  link.screenOutlet = null;
  link.connection.close();
}

function dropSfu(voice: VoiceConnection): void {
  const link = voice.sfu;
  voice.sfu = null;
  if (link === null) {
    return;
  }
  closeLink(link);
  for (const viewing of voice.viewings) {
    if (viewing.route === "sfu") {
      viewing.route = null;
    }
  }
}

function addOutlet(link: SfuLink, source: VideoSource, track: MediaStreamTrack, profile: ShareProfile): Outlet {
  const transceiver = link.connection.addTransceiver(track, {
    direction: "sendonly",
    streams: [new MediaStream([track])],
    sendEncodings: simulcastEncodings(profile),
  });
  preferVideo(transceiver, ["vp8"]);
  const outlet: Outlet = { source, transceiver, profile, live: true, samples: new Map(), codec: null };
  link.outlets.push(outlet);
  link.renegotiate = true;
  protectLink(link);
  return outlet;
}

function addScreenOutlet(link: SfuLink, track: MediaStreamTrack): void {
  const transceiver = link.connection.addTransceiver(track, {
    direction: "sendonly",
    streams: [new MediaStream([track])],
  });
  preferOpus(transceiver);
  link.screenOutlet = { transceiver };
  link.renegotiate = true;
  protectLink(link);
}

function connectedWithin(connection: RTCPeerConnection, timeoutMs: number): Promise<boolean> {
  return new Promise((resolve) => {
    const settle = (connected: boolean): void => {
      clearTimeout(timer);
      connection.removeEventListener("connectionstatechange", check);
      resolve(connected);
    };
    const check = (): void => {
      const state = connection.connectionState;
      if (state === "connected") {
        settle(true);
      } else if (state === "failed" || state === "closed") {
        settle(false);
      }
    };
    const timer = setTimeout(() => settle(false), timeoutMs);
    connection.addEventListener("connectionstatechange", check);
    check();
  });
}

function resyncLink(voice: VoiceConnection, link: SfuLink): void {
  link.wanted = [...voice.members];
  for (const [source, published] of voice.published) {
    const outlet = link.outlets.find((candidate) => candidate.source === source);
    if (outlet === undefined) {
      addOutlet(link, source, published.track, published.profile);
    } else if (outlet.transceiver.sender.track !== published.track || outlet.profile !== published.profile) {
      outlet.profile = published.profile;
      outlet.live = true;
      void outlet.transceiver.sender.replaceTrack(published.track).catch(() => undefined);
      link.renegotiate = true;
    }
  }
  for (const outlet of link.outlets) {
    if (outlet.live && !voice.published.has(outlet.source)) {
      outlet.live = false;
      void outlet.transceiver.sender.replaceTrack(null).catch(() => undefined);
      void applyProfile(outlet);
    }
  }
  if (link.screenOutlet === null) {
    if (voice.screenAudio !== null) {
      addScreenOutlet(link, voice.screenAudio);
    }
  } else if (link.screenOutlet.transceiver.sender.track !== voice.screenAudio) {
    void link.screenOutlet.transceiver.sender.replaceTrack(voice.screenAudio).catch(() => undefined);
  }
  void scheduleSync(voice, link);
}

function adoptProbe(voice: VoiceConnection, link: SfuLink): void {
  if (voice.sfu !== null && voice.sfu !== link) {
    dropSfu(voice);
  }
  link.probing = false;
  voice.sfu = link;
  watchLink(voice, link);
  if (link.sender.track !== voice.outgoing.track) {
    void link.sender.replaceTrack(voice.outgoing.track).catch(() => undefined);
  }
  resyncLink(voice, link);
  for (const slot of link.slots) {
    if (slot.userId !== null) {
      applyVolume(voice, slot.userId, slot);
    }
  }
  for (const ear of link.ears) {
    applyEar(voice, link, ear);
  }
  voice.direct = true;
  voice.lostAt = null;
  voice.linkOptions.onLinkStatus("connected");
  assess(voice);
}

async function probeSfu(voice: VoiceConnection): Promise<boolean> {
  const fetchToken = voice.probeToken;
  if (voice.closed || voice.mode !== "sfu" || fetchToken === null || voice.direct) {
    return true;
  }
  let token: string;
  try {
    token = (await fetchToken()).token;
  } catch {
    return false;
  }
  if (voice.closed || voice.direct) {
    return true;
  }
  const link = buildLink(voice, token, true);
  for (const [source, published] of voice.published) {
    addOutlet(link, source, published.track, published.profile);
  }
  if (voice.screenAudio !== null) {
    addScreenOutlet(link, voice.screenAudio);
  }
  try {
    await syncOnce(voice, link);
    const connected = await connectedWithin(link.connection, PROBE_CONNECT_MS);
    if (!connected || voice.closed || voice.direct) {
      closeLink(link);
      return voice.closed || voice.direct;
    }
    adoptProbe(voice, link);
    return true;
  } catch {
    closeLink(link);
    return false;
  }
}

function manageProbe(voice: VoiceConnection, ready: boolean): void {
  const relay = voice.relay;
  if (relay === null) {
    return;
  }
  const wanted = !voice.closed && voice.mode === "sfu" && !voice.direct && ready && voice.probeToken !== null;
  if (wanted) {
    relay.startProbing(voice.prober);
  } else if (relay.probeArmed) {
    relay.stopProbing();
  }
}

function relayReady(voice: VoiceConnection): boolean {
  return voice.relay !== null && voice.relay.ready;
}

function assessSfu(voice: VoiceConnection, now: number): boolean {
  const state = voice.sfu?.connection.connectionState ?? "closed";
  if (state === "connected") {
    voice.lostAt = null;
    return true;
  }
  if (state === "failed" || state === "closed") {
    return false;
  }
  if (state === "disconnected") {
    voice.lostAt ??= now;
    return voice.direct && now - voice.lostAt < voice.relayGrace;
  }
  return voice.direct && now - voice.joinedAt < voice.relayGrace;
}

function assessPeers(voice: VoiceConnection, now: number): Id[] {
  const unreachable: Id[] = [];
  for (const [userId, since] of voice.roster) {
    const state = voice.peers.get(userId)?.connection.connectionState;
    if (state === "connected") {
      voice.roster.set(userId, null);
      continue;
    }
    if (since === null) {
      voice.roster.set(userId, now);
    }
    if (state === "failed" || state === "closed" || now - (since ?? now) >= voice.relayGrace) {
      unreachable.push(userId);
    }
  }
  return unreachable.sort();
}

function relayedPeers(voice: VoiceConnection, unreachable: Id[]): Id[] {
  const relay = voice.relay;
  if (relay === null || !relay.ready) {
    return [];
  }
  const everyone = voice.mode === "sfu" && !voice.direct;
  const heard = relay.hears();
  return [...relay.present]
    .filter(
      (userId) =>
        userId !== voice.selfId &&
        (everyone || relay.relayOnly.has(userId) || unreachable.includes(userId) || heard.includes(userId)),
    )
    .sort();
}

function routeOf(voice: VoiceConnection, userId: Id): VideoRoute | null {
  const relay = voice.relay;
  const linked = voice.mode === "sfu" && voice.sfu !== null;
  if (linked && voice.direct && relay?.relayOnly.has(userId) !== true) {
    return "sfu";
  }
  if (relay !== null && relay.video) {
    return "relay";
  }
  return linked ? "sfu" : null;
}

function setRoute(voice: VoiceConnection, viewing: Viewing, route: VideoRoute | null): void {
  const link = voice.sfu;
  if (viewing.route === "sfu" && link !== null) {
    if (viewing.source === "screen") {
      muteScreen(voice, link, viewing.userId);
    }
    const slot = link.videoSlots.find((candidate) => watches(candidate.watch, viewing.userId, viewing.source));
    if (slot !== undefined) {
      slot.watch = null;
      slot.sample = null;
      void scheduleSync(voice, link);
    }
  } else if (viewing.route === "relay") {
    voice.relay?.unwatch(viewing.userId, viewing.source);
  }
  viewing.route = null;
  if (route === "sfu" && link !== null) {
    let slot = link.videoSlots.find((candidate) => candidate.watch === null);
    if (slot === undefined) {
      slot = videoSlot(link);
      link.renegotiate = true;
    }
    slot.sample = null;
    slot.watch = { userId: viewing.userId, source: viewing.source, quality: viewing.quality };
    handOver(link, slot.handover);
    if (viewing.source === "screen" && hearScreen(voice, link, viewing.userId)) {
      link.renegotiate = true;
    }
    viewing.route = "sfu";
    void scheduleSync(voice, link);
  } else if (route === "relay" && voice.relay !== null) {
    if (voice.relay.watch(viewing.userId, viewing.source) !== null) {
      viewing.route = "relay";
    }
  }
}

function routeViewings(voice: VoiceConnection): boolean {
  let changed = false;
  for (const viewing of voice.viewings) {
    const previous = viewing.route;
    const route = routeOf(voice, viewing.userId);
    if (route !== previous) {
      setRoute(voice, viewing, route);
      changed = changed || viewing.route !== previous;
    }
  }
  return changed;
}

function viewingStream(voice: VoiceConnection, viewing: Viewing): MediaStream | null {
  if (viewing.route === "relay") {
    return voice.relay?.watched(viewing.userId, viewing.source) ?? null;
  }
  if (viewing.route === "sfu") {
    const slot = voice.sfu?.videoSlots.find((candidate) =>
      watches(candidate.watch, viewing.userId, viewing.source),
    );
    return slot?.stream ?? null;
  }
  return null;
}

function sameReport(left: TransportReport, right: TransportReport): boolean {
  return (
    left.transport === right.transport &&
    left.videoReady === right.videoReady &&
    left.relayPeers.length === right.relayPeers.length &&
    left.relayPeers.every((userId, index) => userId === right.relayPeers[index])
  );
}

function assess(voice: VoiceConnection): void {
  if (voice.closed) {
    return;
  }
  const now = performance.now();
  const ready = relayReady(voice);
  let transport: VoiceTransport;
  let unreachable: Id[] = [];
  if (voice.mode === "sfu") {
    voice.direct = assessSfu(voice, now);
    if (voice.sfu?.connection.connectionState === "connected") {
      transport = "direct";
    } else {
      transport = !voice.direct && ready ? "relay" : "pending";
    }
  } else {
    unreachable = assessPeers(voice, now);
    const present = voice.relay?.present;
    const linked = [...voice.roster.values()].some((since) => since === null);
    const relayed = ready && unreachable.some((userId) => present?.has(userId) === true);
    if (voice.roster.size === 0 || linked) {
      transport = "direct";
    } else {
      transport = relayed ? "relay" : "pending";
    }
  }
  voice.relay?.announce(voice.mode === "p2p" || voice.direct, unreachable);
  manageProbe(voice, ready);
  const rerouted = routeViewings(voice);
  const report: TransportReport = {
    transport,
    relayPeers: relayedPeers(voice, unreachable),
    videoReady: carriesVideo(voice),
  };
  if (rerouted || !sameReport(report, voice.report)) {
    voice.report = report;
    voice.onTransport(report);
  }
}

function attachRelay(voice: VoiceConnection): void {
  const relay = voice.relay;
  if (relay !== null) {
    relay.adopt(
      voice,
      voice.outgoing.stream,
      {
        volumes: voice.volumes,
        silenced: voice.silenced,
        enabled: voice.playback,
        outputDeviceId: voice.outputDeviceId,
        master: voice.master,
      },
      voice.streamVolumes,
    );
    voice.relayOff = relay.subscribe(() => assess(voice));
  }
  voice.relayTimer = setInterval(() => assess(voice), RELAY_ASSESS_MS);
  assess(voice);
}

function detachRelay(voice: VoiceConnection): void {
  if (voice.relayTimer !== null) {
    clearInterval(voice.relayTimer);
    voice.relayTimer = null;
  }
  voice.relayOff?.();
  voice.relayOff = null;
  voice.relay?.release(voice);
  voice.viewings.length = 0;
}

export async function joinVoice(options: VoiceOptions): Promise<VoiceConnection> {
  if (typeof RTCPeerConnection !== "function") {
    throw new Error("WebRTC n'est pas disponible dans cet environnement");
  }
  const microphone = await openMicrophone(options.inputDeviceId, options.processing);
  for (const track of microphone?.getAudioTracks() ?? []) {
    track.enabled = options.microphoneEnabled;
  }
  let created: VoiceConnection | null = null;
  const outgoing = new OutgoingAudio(microphone, {
    onTrack: (track, stream) => {
      if (created !== null) {
        swapOutgoing(created, track, stream);
      }
    },
    onSending: (sending) => options.onSending(sending),
    onUngated: (ungated) => options.onUngated(ungated),
  });
  outgoing.setTransmitting(options.microphoneEnabled);
  outgoing.setActivation(
    options.voiceActivation.enabled,
    options.voiceActivation.threshold,
    options.voiceActivation.automatic,
    options.voiceActivation.ceiling,
  );
  outgoing.setGain(options.inputGain);
  outgoing.setOutput(options.outputDeviceId);
  const voice: VoiceConnection = {
    mode: options.mode,
    selfId: options.selfId,
    microphone,
    outgoing,
    published: new Map(),
    screenAudio: null,
    streamVolumes: new Map(Object.entries(options.streamVolumes)),
    probeToken: options.probeToken,
    prober: () => Promise.resolve(false),
    linkOptions: options,
    members: new Set(options.participants.filter((userId) => userId !== options.selfId)),
    peers: new Map(),
    watchdogs: new Map(),
    attempts: new Map(),
    sfu: null,
    volumes: new Map(Object.entries(options.volumes)),
    master: clampVolume(options.outputGain),
    silenced: new Set(),
    hushed: new Set(),
    ducks: new Map(),
    duckGoal: new Map(),
    duckTimer: null,
    normalizeAll: false,
    normalized: new Set(),
    context: null,
    outputDeviceId: options.outputDeviceId,
    configuration: {
      iceServers: [
        ...options.iceServers.map((urls): RTCIceServer => ({ urls })),
        ...(options.turn === null
          ? []
          : [{ urls: options.turn.urls, username: options.turn.username, credential: options.turn.credential }]),
      ],
      bundlePolicy: "max-bundle",
    },
    playback: options.playbackEnabled,
    closed: false,
    queue: Promise.resolve(),
    sample: null,
    cipher: options.cipher,
    relay: options.relay?.sealed === (options.cipher !== null) ? options.relay : null,
    relayOff: null,
    relayTimer: null,
    whisper: [],
    joinedAt: performance.now(),
    relayGrace: options.turn === null ? RELAY_GRACE_MS : TURN_RELAY_GRACE_MS,
    lostAt: null,
    direct: options.relay?.direct ?? true,
    roster: new Map(),
    viewings: [],
    report: { transport: "pending", relayPeers: [], videoReady: false },
    sendSignal: options.sendSignal,
    onPeerStatus: options.onPeerStatus,
    onTransport: options.onTransport,
  };
  if (voice.cipher !== null) {
    voice.relay?.cover(voice.cipher);
  }
  voice.prober = () => probeSfu(voice);
  created = voice;
  if (options.mode === "sfu") {
    const link = openSfu(voice, options);
    voice.sfu = link;
    attachRelay(voice);
    link.dirty = true;
    link.busy = true;
    try {
      while (link.dirty && !voice.closed && voice.sfu === link) {
        link.dirty = false;
        await syncOnce(voice, link);
      }
    } catch (failure) {
      if (voice.closed || !relayReady(voice)) {
        leaveVoice(voice);
        throw failure;
      }
      dropSfu(voice);
      options.onLinkStatus("failed");
      assess(voice);
    } finally {
      link.busy = false;
    }
    return voice;
  }
  for (const userId of options.participants) {
    enroll(voice, userId);
  }
  attachRelay(voice);
  for (const userId of options.participants) {
    if (initiates(voice, userId)) {
      await enqueue(voice, userId, () => callPeer(voice, userId));
    }
  }
  return voice;
}

export function addVoiceParticipant(voice: VoiceConnection, userId: Id, bot = false): void {
  if (voice.closed || userId === voice.selfId) {
    return;
  }
  voice.members.add(userId);
  const link = voice.sfu;
  if (link === null) {
    if (voice.mode !== "p2p" || bot) {
      return;
    }
    enroll(voice, userId);
    if (initiates(voice, userId)) {
      voice.attempts.delete(userId);
      void enqueue(voice, userId, () => callPeer(voice, userId));
    }
    return;
  }
  if (link.wanted.includes(userId)) {
    return;
  }
  link.wanted.push(userId);
  void scheduleSync(voice, link);
}

export function removeVoicePeer(voice: VoiceConnection, userId: Id): void {
  voice.members.delete(userId);
  const link = voice.sfu;
  if (link !== null) {
    link.wanted = link.wanted.filter((known) => known !== userId);
    reconcileSlots(voice, link);
    protectLink(link);
    return;
  }
  disarm(voice, userId);
  voice.attempts.delete(userId);
  const enrolled = voice.roster.delete(userId);
  const peer = voice.peers.get(userId);
  if (peer) {
    voice.peers.delete(userId);
    releasePeer(peer);
    voice.onPeerStatus(userId, null);
  }
  if (enrolled) {
    assess(voice);
  }
}

export function voicePeerIds(voice: VoiceConnection): Id[] {
  if (voice.sfu !== null) {
    return [...voice.sfu.wanted];
  }
  return [...voice.peers.keys()];
}

function playbacks(voice: VoiceConnection): Array<[Id | null, Playback]> {
  if (voice.sfu !== null) {
    return voice.sfu.slots.map((slot) => [slot.userId, slot]);
  }
  return [...voice.peers.entries()];
}

function receivers(voice: VoiceConnection): RTCRtpReceiver[] {
  const listed =
    voice.sfu !== null
      ? voice.sfu.connection.getReceivers()
      : [...voice.peers.values()].flatMap((peer) => peer.connection.getReceivers());
  return listed.filter((receiver) => receiver.track.kind === "audio");
}

export function hasMicrophone(connection: VoiceConnection): boolean {
  return connection.microphone !== null;
}

export function setMicrophoneEnabled(connection: VoiceConnection, enabled: boolean): void {
  for (const track of connection.microphone?.getAudioTracks() ?? []) {
    track.enabled = enabled;
  }
  connection.outgoing.setTransmitting(enabled);
}

export function setVoiceActivation(connection: VoiceConnection, activation: VoiceActivation): void {
  connection.outgoing.setActivation(activation.enabled, activation.threshold, activation.automatic, activation.ceiling);
}

export function retryVoiceGate(connection: VoiceConnection): Promise<boolean> {
  return connection.outgoing.retryGate();
}

export function voiceSensitivity(connection: VoiceConnection): number {
  return connection.outgoing.sensitivity;
}

export function setInputGain(connection: VoiceConnection, gain: number): void {
  connection.outgoing.setGain(gain);
}

export function setOutputGain(connection: VoiceConnection, gain: number): void {
  connection.master = clampVolume(gain);
  for (const [userId, playback] of playbacks(connection)) {
    if (userId !== null) {
      applyVolume(connection, userId, playback);
    }
  }
  const link = connection.sfu;
  for (const ear of link?.ears ?? []) {
    if (link !== null) {
      applyEar(connection, link, ear);
    }
  }
  connection.relay?.setMaster(connection.master);
}

export function setPlaybackEnabled(connection: VoiceConnection, enabled: boolean): void {
  connection.playback = enabled;
  for (const [userId, playback] of playbacks(connection)) {
    if (userId === null) {
      playback.audio.muted = true;
    } else {
      applyVolume(connection, userId, playback);
    }
  }
  const link = connection.sfu;
  for (const ear of link?.ears ?? []) {
    if (link !== null) {
      applyEar(connection, link, ear);
    }
  }
  for (const receiver of receivers(connection)) {
    receiver.track.enabled = enabled;
  }
  connection.relay?.setPlayback(enabled);
}

export async function resumePlayback(connection: VoiceConnection): Promise<boolean> {
  const link = connection.sfu;
  const players = [...(link?.slots ?? []), ...(link?.ears ?? []), ...connection.peers.values()].filter(
    (player) => player.audio.srcObject !== null,
  );
  const started = await Promise.all(
    players.map((player) =>
      player.audio.play().then(
        () => true,
        () => false,
      ),
    ),
  );
  await connection.context?.resume().catch(() => undefined);
  const resumed = started.every(Boolean);
  if (resumed) {
    connection.linkOptions.onPlaybackBlocked?.(false);
  }
  return resumed;
}

export function setStreamVolume(connection: VoiceConnection, userId: Id, volume: number): void {
  const bounded = Number.isFinite(volume) ? Math.min(Math.max(volume, 0), 1) : 1;
  connection.streamVolumes.set(userId, bounded);
  const link = connection.sfu;
  for (const ear of link?.ears ?? []) {
    if (link !== null && ear.userId === userId) {
      applyEar(connection, link, ear);
    }
  }
  connection.relay?.setStreamVolume(userId, bounded);
}

export function setPeerVolume(connection: VoiceConnection, userId: Id, volume: number): void {
  const bounded = clampVolume(volume);
  connection.volumes.set(userId, bounded);
  refreshPeer(connection, userId);
}

export function refreshPeer(connection: VoiceConnection, userId: Id): void {
  for (const [owner, playback] of playbacks(connection)) {
    if (owner === userId) {
      applyVolume(connection, userId, playback);
    }
  }
  connection.relay?.setVolume(
    userId,
    clampVolume(connection.volumes.get(userId) ?? 1) * (connection.ducks.get(userId) ?? 1),
  );
}


function refreshSilence(connection: VoiceConnection, userId: Id): void {
  for (const [owner, playback] of playbacks(connection)) {
    if (owner === userId) {
      applyVolume(connection, userId, playback);
    }
  }
  connection.relay?.setSilenced(userId, connection.silenced.has(userId) || connection.hushed.has(userId));
}

export function setPeerSilenced(connection: VoiceConnection, userId: Id, silenced: boolean): void {
  if (connection.silenced.has(userId) === silenced) {
    return;
  }
  if (silenced) {
    connection.silenced.add(userId);
  } else {
    connection.silenced.delete(userId);
  }
  refreshSilence(connection, userId);
}

export function setPeerHushed(connection: VoiceConnection, userId: Id, hushed: boolean): void {
  if (connection.closed || connection.hushed.has(userId) === hushed) {
    return;
  }
  if (hushed) {
    connection.hushed.add(userId);
  } else {
    connection.hushed.delete(userId);
  }
  refreshSilence(connection, userId);
}

export async function replaceMicrophone(
  connection: VoiceConnection,
  deviceId: string | null,
  processing: Processing,
): Promise<MediaStream | null> {
  const next = await openMicrophone(deviceId, processing);
  if (next === null || connection.closed) {
    stopStream(next);
    return null;
  }
  const track = next.getAudioTracks()[0] ?? null;
  const enabled = connection.microphone?.getAudioTracks()[0]?.enabled ?? true;
  if (track !== null) {
    track.enabled = enabled;
  }
  const previous = connection.microphone;
  connection.microphone = next;
  connection.outgoing.rebind(next);
  stopStream(previous);
  return next;
}

function aim(peer: VoicePeer, track: MediaStreamTrack | null): void {
  for (const sender of peer.connection.getSenders()) {
    if (sender.track === null || sender.track.kind === "audio") {
      void sender.replaceTrack(track).catch(() => undefined);
    }
  }
}

function aimPeers(voice: VoiceConnection, track: MediaStreamTrack | null): void {
  for (const [userId, peer] of voice.peers) {
    aim(peer, whisperReaches(voice.whisper, userId) ? track : null);
  }
}

function swapOutgoing(voice: VoiceConnection, track: MediaStreamTrack | null, stream: MediaStream | null): void {
  if (voice.closed) {
    return;
  }
  if (voice.sfu !== null) {
    void voice.sfu.sender.replaceTrack(track).catch(() => undefined);
  } else {
    aimPeers(voice, track);
  }
  voice.relay?.bindMicrophone(stream);
}

export function setWhisperTargets(connection: VoiceConnection, targets: Id[]): void {
  connection.whisper = [...targets];
  if (connection.sfu === null && !connection.closed) {
    aimPeers(connection, connection.outgoing.track);
  }
}


export function playOutgoingSound(
  connection: VoiceConnection,
  buffer: AudioBuffer,
  volume: number,
  maxSeconds: number,
): Promise<boolean> {
  if (connection.closed) {
    return Promise.resolve(false);
  }
  return connection.outgoing.play(buffer, volume, maxSeconds);
}

export async function setOutputDevice(
  connection: VoiceConnection,
  deviceId: string | null,
): Promise<void> {
  connection.outputDeviceId = deviceId;
  const routes: Array<Promise<void>> = [];
  for (const [, playback] of playbacks(connection)) {
    routes.push(routeTo(playback.audio as SinkTarget, deviceId));
  }
  for (const ear of connection.sfu?.ears ?? []) {
    routes.push(routeTo(ear.audio as SinkTarget, deviceId));
  }
  if (connection.context !== null) {
    routes.push(routeTo(connection.context as SinkTarget, deviceId));
  }
  connection.outgoing.setOutput(deviceId);
  connection.relay?.setOutput(deviceId);
  await Promise.all(routes);
}

function numeric(value: unknown): number | null {
  return typeof value === "number" && Number.isFinite(value) ? value : null;
}

function average(values: number[]): number | null {
  if (values.length === 0) {
    return null;
  }
  return values.reduce((sum, value) => sum + value, 0) / values.length;
}

export function statsLinks(connection: VoiceConnection): RTCPeerConnection[] {
  if (connection.closed) {
    return [];
  }
  const links =
    connection.sfu !== null
      ? [connection.sfu.connection]
      : [...connection.peers.values()].map((peer) => peer.connection);
  return links.filter((link) => link.connectionState === "connected");
}

export function statsPeers(connection: VoiceConnection): Array<{ userId: Id | null; link: RTCPeerConnection }> {
  if (connection.closed) {
    return [];
  }
  const links =
    connection.sfu !== null
      ? [{ userId: null, link: connection.sfu.connection }]
      : [...connection.peers.entries()].map(([userId, peer]) => ({ userId, link: peer.connection }));
  return links.filter((entry) => entry.link.connectionState === "connected");
}

export async function readQuality(connection: VoiceConnection): Promise<NetworkQuality | null> {
  const live = statsLinks(connection);
  if (connection.closed || live.length === 0) {
    return null;
  }
  const pairRtts: number[] = [];
  const reportRtts: number[] = [];
  const jitters: number[] = [];
  let lost = 0;
  let received = 0;
  for (const link of live) {
    const report = await link.getStats();
    report.forEach((stat: Record<string, unknown>) => {
      if (stat.type === "candidate-pair" && stat.nominated === true && stat.state === "succeeded") {
        const rtt = numeric(stat.currentRoundTripTime);
        if (rtt !== null) {
          pairRtts.push(rtt * 1000);
        }
      } else if (stat.type === "remote-inbound-rtp") {
        const rtt = numeric(stat.roundTripTime);
        if (rtt !== null) {
          reportRtts.push(rtt * 1000);
        }
      } else if (stat.type === "inbound-rtp" && stat.kind === "audio") {
        lost += Math.max(numeric(stat.packetsLost) ?? 0, 0);
        received += numeric(stat.packetsReceived) ?? 0;
        const jitter = numeric(stat.jitter);
        if (jitter !== null && (numeric(stat.packetsReceived) ?? 0) > 0) {
          jitters.push(jitter * 1000);
        }
      }
    });
  }
  const previous = connection.sample;
  connection.sample = { lost, received };
  const lostDelta = previous === null ? lost : Math.max(lost - previous.lost, 0);
  const receivedDelta = previous === null ? received : Math.max(received - previous.received, 0);
  const expected = lostDelta + receivedDelta;
  const rttMs = average(pairRtts) ?? average(reportRtts);
  const lossPercent = expected > 0 ? (lostDelta * 100) / expected : null;
  const jitterMs = jitters.length > 0 ? Math.max(...jitters) : null;
  return { rttMs, lossPercent, jitterMs, level: gradeQuality(rttMs, lossPercent, jitterMs) };
}

export async function listAudioDevices(): Promise<AudioDevices> {
  const devices = mediaDevices();
  if (devices === null || typeof devices.enumerateDevices !== "function") {
    return { inputs: [], outputs: [] };
  }
  let listed: MediaDeviceInfo[];
  try {
    listed = await devices.enumerateDevices();
  } catch {
    return { inputs: [], outputs: [] };
  }
  const describe = (device: MediaDeviceInfo, index: number, fallback: string): AudioDevice => ({
    id: device.deviceId,
    label: device.label || `${fallback} ${index + 1}`,
  });
  const inputs = listed.filter((device) => device.kind === "audioinput" && device.deviceId !== "");
  const outputs = listed.filter((device) => device.kind === "audiooutput" && device.deviceId !== "");
  return {
    inputs: inputs.map((device, index) => describe(device, index, "Micro")),
    outputs: outputs.map((device, index) => describe(device, index, "Sortie")),
  };
}

export function watchDevices(onChange: () => void): () => void {
  const devices = mediaDevices();
  if (devices === null || typeof devices.addEventListener !== "function") {
    return () => undefined;
  }
  devices.addEventListener("devicechange", onChange);
  return () => devices.removeEventListener("devicechange", onChange);
}

function rootMeanSquare(samples: Float32Array): number {
  let energy = 0;
  for (const sample of samples) {
    energy += sample * sample;
  }
  return Math.sqrt(energy / samples.length);
}

export async function startMicrophoneTest(options: {
  deviceId: string | null;
  outputDeviceId: string | null;
  loopback: boolean;
  processing: Processing;
  gain: number;
  activation: VoiceActivation;
  onLevel: (level: number, raw: number) => void;
  onSending: (sending: boolean) => void;
  onUngated: (ungated: boolean) => void;
}): Promise<MicrophoneTest | null> {
  if (typeof AudioContext !== "function") {
    return null;
  }
  const stream = await openMicrophone(options.deviceId, options.processing);
  if (stream === null) {
    return null;
  }
  let context: AudioContext;
  try {
    context = new AudioContext();
  } catch {
    stopStream(stream);
    return null;
  }
  await routeTo(context as SinkTarget, options.outputDeviceId);
  const source = context.createMediaStreamSource(stream);
  const volume = context.createGain();
  volume.gain.value = clampVolume(options.gain);
  const analyser = context.createAnalyser();
  analyser.fftSize = ANALYSER_SIZE;
  source.connect(volume);
  volume.connect(analyser);
  let looping = false;
  let heard: MediaStreamAudioSourceNode | null = null;
  const replay = (): void => {
    heard?.disconnect();
    heard = null;
    const sent = outgoing.stream;
    if (looping && sent !== null && sent.getAudioTracks().length > 0) {
      heard = context.createMediaStreamSource(sent);
      heard.connect(context.destination);
    }
  };
  const outgoing = new OutgoingAudio(stream, {
    onTrack: replay,
    onSending: options.onSending,
    onUngated: options.onUngated,
  });
  const setLoopback = (enabled: boolean): void => {
    if (enabled !== looping) {
      looping = enabled;
      replay();
    }
  };
  const setActivation = ({ enabled, threshold, automatic, ceiling }: VoiceActivation): void =>
    outgoing.setActivation(enabled, threshold, automatic, ceiling);
  outgoing.setGain(volume.gain.value);
  setActivation(options.activation);
  setLoopback(options.loopback);
  const samples = new Float32Array(ANALYSER_SIZE);
  const timer = setInterval(() => {
    analyser.getFloatTimeDomainData(samples);
    const raw = rootMeanSquare(samples);
    options.onLevel(Math.min(1, raw * LEVEL_GAIN), raw);
  }, LEVEL_POLL_MS);
  void context.resume().catch(() => undefined);
  let stopped = false;
  return {
    stop: () => {
      if (stopped) {
        return;
      }
      stopped = true;
      clearInterval(timer);
      source.disconnect();
      volume.disconnect();
      heard?.disconnect();
      outgoing.close();
      stopStream(stream);
      void context.close().catch(() => undefined);
      options.onLevel(0, 0);
    },
    setLoopback,
    setGain: (gain: number) => {
      volume.gain.value = clampVolume(gain);
      outgoing.setGain(volume.gain.value);
    },
    setActivation,
    retryGate: () => outgoing.retryGate(),
  };
}

export function watchSpeaking(
  stream: MediaStream | null,
  onChange: (speaking: boolean) => void,
  heard: (level: number) => boolean = (level) => level >= SPEAKING_THRESHOLD,
): SpeakingMonitor | null {
  if (stream === null || typeof AudioContext !== "function") {
    return null;
  }
  if (stream.getAudioTracks().length === 0) {
    return null;
  }
  let context: AudioContext;
  try {
    context = new AudioContext();
  } catch {
    return null;
  }
  const source = context.createMediaStreamSource(stream);
  const analyser = context.createAnalyser();
  analyser.fftSize = ANALYSER_SIZE;
  source.connect(analyser);
  const samples = new Float32Array(ANALYSER_SIZE);
  let speaking = false;
  let quietSince = 0;
  const timer = setInterval(() => {
    const live = stream.getAudioTracks().some((track) => track.enabled);
    let level = 0;
    if (live) {
      analyser.getFloatTimeDomainData(samples);
      level = rootMeanSquare(samples);
    }
    const now = Date.now();
    if (live && heard(level)) {
      quietSince = 0;
      if (!speaking) {
        speaking = true;
        onChange(true);
      }
      return;
    }
    if (!speaking) {
      return;
    }
    if (quietSince === 0) {
      quietSince = now;
    } else if (now - quietSince >= SPEAKING_HANGOVER_MS) {
      speaking = false;
      quietSince = 0;
      onChange(false);
    }
  }, SPEAKING_POLL_MS);
  void context.resume().catch(() => undefined);
  return {
    stop: () => {
      clearInterval(timer);
      source.disconnect();
      void context.close().catch(() => undefined);
      if (speaking) {
        speaking = false;
        onChange(false);
      }
    },
  };
}

export function stopStream(stream: MediaStream | null): void {
  for (const track of stream?.getTracks() ?? []) {
    track.stop();
  }
  const release = stream === null ? undefined : releases.get(stream);
  if (stream !== null && release !== undefined) {
    releases.delete(stream);
    release();
  }
}

export function leaveVoice(connection: VoiceConnection): void {
  connection.closed = true;
  if (connection.duckTimer !== null) {
    clearInterval(connection.duckTimer);
    connection.duckTimer = null;
  }
  for (const timer of connection.watchdogs.values()) {
    clearTimeout(timer);
  }
  connection.watchdogs.clear();
  detachRelay(connection);
  connection.outgoing.close();
  stopStream(connection.microphone);
  for (const peer of connection.peers.values()) {
    releasePeer(peer);
  }
  connection.peers.clear();
  connection.roster.clear();
  dropSfu(connection);
  connection.cipher?.close();
  const context = connection.context;
  connection.context = null;
  if (context !== null) {
    void context.close().catch(() => undefined);
  }
}

export { audioIssueText, isShareError, parseAudioIssue } from "./shareAudio";

function shareError(failure: unknown, withAudio: boolean): unknown {
  const name = failureName(failure);
  return name === "" ? failure : new ScreenShareError(classifyShareFailure(name, withAudio));
}

function retriedShareError(first: unknown, second: unknown, withAudio: boolean): unknown {
  const name = failureName(second);
  return name === "" ? second : new ScreenShareError(retriedFailureKind(failureName(first), name, withAudio));
}

export type CaptureOptions = { surface?: ShareSurface; onRetry?: () => void; onSilence?: (text: string | null) => void };

export async function captureScreen(
  profile: ShareProfile,
  withAudio: boolean = true,
  fps: number = profileFrameRate(profile),
  options: CaptureOptions = {},
): Promise<MediaStream> {
  const devices = mediaDevices();
  if (devices === null || typeof devices.getDisplayMedia !== "function") {
    throw new Error("Le partage d'écran n'est pas disponible dans cet environnement");
  }
  const video = { ...captureConstraints(profile, fps) } as Record<string, unknown>;
  const surface = options.surface ?? "any";
  const separates = separatesTheCall(devices);
  const ask = (attempt: "advanced" | "minimal"): Promise<MediaStream> =>
    devices.getDisplayMedia(displayMediaOptions(video, withAudio, attempt, surface, separates) as DisplayMediaStreamOptions);
  let stream: MediaStream;
  try {
    stream = await ask("advanced");
  } catch (failure) {
    console.warn(failureLine("premier essai", failure));
    if (!shouldRetryMinimal(failureName(failure), withAudio, "advanced")) {
      throw shareError(failure, withAudio);
    }
    options.onRetry?.();
    try {
      stream = await ask("minimal");
    } catch (second) {
      console.warn(failureLine("essai minimal", second));
      throw retriedShareError(failure, second, withAudio);
    }
  }
  for (const track of stream.getVideoTracks()) {
    track.contentHint = contentHintFor("screen", fps);
    track.addEventListener("configurationchange", () => {
      if (keepSoundApart(stream)) {
        options.onSilence?.(audioIssueText("inseparable"));
      }
    });
  }
  keepSoundApart(stream);
  const issue = captureIssue(withAudio, stream, separates);
  options.onSilence?.(issue === null ? null : audioIssueText(issue));
  for (const track of stream.getAudioTracks()) {
    track.contentHint = "music";
    await track.applyConstraints(PROCESSING_OFF).catch(() => undefined);
  }
  return stream;
}

async function openCamera(devices: MediaDevices, deviceId: string | null): Promise<MediaStream> {
  const video = captureConstraints("720p30");
  if (deviceId === null) {
    return devices.getUserMedia({ video, audio: false });
  }
  try {
    return await devices.getUserMedia({ video: { ...video, deviceId: { exact: deviceId } }, audio: false });
  } catch {
    return devices.getUserMedia({ video, audio: false });
  }
}

export async function captureCamera(deviceId: string | null = null): Promise<MediaStream> {
  const devices = mediaDevices();
  if (devices === null || typeof devices.getUserMedia !== "function") {
    throw new Error("La caméra n'est pas disponible dans cet environnement");
  }
  const stream = await openCamera(devices, deviceId);
  for (const track of stream.getVideoTracks()) {
    track.contentHint = "motion";
  }
  return stream;
}

export async function listCameras(): Promise<AudioDevice[]> {
  const devices = mediaDevices();
  if (devices === null || typeof devices.enumerateDevices !== "function") {
    return [];
  }
  try {
    const listed = await devices.enumerateDevices();
    return listed
      .filter((device) => device.kind === "videoinput" && device.deviceId !== "")
      .map((device, index) => ({ id: device.deviceId, label: device.label || `Caméra ${index + 1}` }));
  } catch {
    return [];
  }
}

export function carriesVideo(connection: VoiceConnection): boolean {
  if (connection.closed) {
    return false;
  }
  if (connection.sfu !== null && connection.sfu.connection.connectionState === "connected") {
    return true;
  }
  return relayReady(connection) && connection.relay?.video === true;
}

export function supportsVideo(connection: VoiceConnection): boolean {
  return !connection.closed && (connection.sfu !== null || connection.relay?.video === true);
}

export function fallBackToRelay(connection: VoiceConnection): boolean {
  if (connection.closed || connection.mode !== "sfu" || !relayReady(connection)) {
    return false;
  }
  dropSfu(connection);
  connection.direct = false;
  assess(connection);
  return true;
}

export async function publishVideo(
  connection: VoiceConnection,
  source: VideoSource,
  track: MediaStreamTrack | null,
  profile: ShareProfile,
): Promise<boolean> {
  if (connection.closed) {
    return false;
  }
  if (track === null) {
    connection.published.delete(source);
  } else {
    connection.published.set(source, { track, profile });
  }
  const relayed = connection.relay?.publish(source, track) === true;
  const link = connection.sfu;
  if (link === null) {
    return relayed;
  }
  const outlet = link.outlets.find((candidate) => candidate.source === source);
  if (outlet === undefined) {
    if (track === null) {
      return true;
    }
    addOutlet(link, source, track, profile);
    await scheduleSync(connection, link);
    return true;
  }
  const reprofiled = outlet.profile !== profile;
  outlet.profile = profile;
  outlet.live = track !== null;
  outlet.samples.clear();
  await outlet.transceiver.sender.replaceTrack(track).catch(() => undefined);
  await applyProfile(outlet);
  if (reprofiled) {
    link.renegotiate = true;
    await scheduleSync(connection, link);
  }
  return true;
}

export async function publishScreenAudio(
  connection: VoiceConnection,
  track: MediaStreamTrack | null,
): Promise<boolean> {
  if (connection.closed) {
    return false;
  }
  connection.screenAudio = track;
  const relayed = connection.relay?.publishScreenAudio(track) === true;
  const link = connection.sfu;
  if (link === null) {
    return relayed;
  }
  if (link.screenOutlet === null) {
    if (track === null) {
      return relayed;
    }
    addScreenOutlet(link, track);
    await scheduleSync(connection, link);
    return true;
  }
  await link.screenOutlet.transceiver.sender.replaceTrack(track).catch(() => undefined);
  return true;
}

export function watchVideo(
  connection: VoiceConnection,
  userId: Id,
  source: VideoSource,
  quality: StreamQuality,
): MediaStream | null {
  if (connection.closed || userId === connection.selfId) {
    return null;
  }
  let viewing = connection.viewings.find((candidate) => watches(candidate, userId, source));
  if (viewing === undefined) {
    viewing = { userId, source, quality, route: null };
    connection.viewings.push(viewing);
  }
  viewing.quality = quality;
  const route = routeOf(connection, userId);
  const link = connection.sfu;
  if (viewing.route !== route) {
    setRoute(connection, viewing, route);
  } else if (route === "sfu" && link !== null) {
    const slot = link.videoSlots.find((candidate) => watches(candidate.watch, userId, source));
    if (slot !== undefined) {
      slot.watch = { userId, source, quality };
      void scheduleSync(connection, link);
    }
  }
  const stream = viewingStream(connection, viewing);
  if (stream === null) {
    forgetViewing(connection, viewing);
  }
  return stream;
}

function forgetViewing(connection: VoiceConnection, viewing: Viewing): void {
  connection.viewings = connection.viewings.filter((candidate) => candidate !== viewing);
  setRoute(connection, viewing, null);
}

export function unwatchVideo(connection: VoiceConnection, userId: Id, source: VideoSource): void {
  const viewing = connection.viewings.find((candidate) => watches(candidate, userId, source));
  if (viewing !== undefined) {
    forgetViewing(connection, viewing);
  }
}

export function watchedStream(connection: VoiceConnection, userId: Id, source: VideoSource): MediaStream | null {
  const viewing = connection.viewings.find((candidate) => watches(candidate, userId, source));
  return viewing === undefined || connection.closed ? null : viewingStream(connection, viewing);
}

function codecIn(report: RTCStatsReport, codecId: unknown): VideoCodecName | null {
  if (typeof codecId !== "string") {
    return null;
  }
  const codec = report.get(codecId) as { mimeType?: unknown } | undefined;
  return typeof codec?.mimeType === "string" ? codecOf(codec.mimeType) : null;
}

function kbpsSince(previous: ByteSample | undefined | null, bytes: number, at: number): number | null {
  if (previous === undefined || previous === null || at <= previous.at || bytes < previous.bytes) {
    return null;
  }
  return ((bytes - previous.bytes) * 8) / (at - previous.at);
}

export async function readVideoStats(
  connection: VoiceConnection,
  userId: Id,
  source: VideoSource,
): Promise<VideoStats | null> {
  const viewing = connection.viewings.find((candidate) => watches(candidate, userId, source));
  if (viewing === undefined || connection.closed) {
    return null;
  }
  if (viewing.route === "relay") {
    const flow = connection.relay?.videoStats(userId, source) ?? null;
    if (flow === null) {
      return null;
    }
    return {
      width: flow.width,
      height: flow.height,
      fps: flow.fps,
      kbps: flow.kbps,
      framesDecoded: flow.frames,
      codec: null,
      decoder: null,
      lossPercent: null,
    };
  }
  const slot = connection.sfu?.videoSlots.find((candidate) => watches(candidate.watch, userId, source));
  if (slot === undefined) {
    return null;
  }
  const report = await slot.transceiver.receiver.getStats();
  let found: VideoStats | null = null;
  report.forEach((stat: Record<string, unknown>) => {
    if (stat.type !== "inbound-rtp" || stat.kind !== "video") {
      return;
    }
    const bytes = numeric(stat.bytesReceived) ?? 0;
    const at = numeric(stat.timestamp) ?? Date.now();
    const kbps = kbpsSince(slot.sample, bytes, at);
    slot.sample = { bytes, at };
    const lost = numeric(stat.packetsLost);
    const received = numeric(stat.packetsReceived);
    const expected = (lost ?? 0) + (received ?? 0);
    found = {
      width: numeric(stat.frameWidth),
      height: numeric(stat.frameHeight),
      fps: numeric(stat.framesPerSecond),
      kbps: kbps === null ? null : Math.round(kbps),
      framesDecoded: numeric(stat.framesDecoded),
      codec: codecIn(report, stat.codecId),
      decoder: typeof stat.decoderImplementation === "string" ? stat.decoderImplementation : null,
      lossPercent: lost === null || expected <= 0 ? null : Math.round((Math.max(lost, 0) * 1000) / expected) / 10,
    };
  });
  return found;
}

export async function readPublishStats(
  connection: VoiceConnection,
  source: VideoSource,
): Promise<LayerStats[]> {
  if (connection.closed) {
    return [];
  }
  const outlet = connection.sfu?.outlets.find((candidate) => candidate.source === source);
  if (outlet === undefined) {
    const flow = connection.relay?.publishStats(source) ?? null;
    if (flow === null) {
      return [];
    }
    return [
      {
        rid: null,
        width: flow.width,
        height: flow.height,
        fps: flow.fps,
        kbps: flow.kbps,
        active: true,
        codec: null,
        encoder: null,
        encoderName: null,
        limitation: null,
      },
    ];
  }
  const report = await outlet.transceiver.sender.getStats();
  const layers: LayerStats[] = [];
  let availableKbps: number | null = null;
  report.forEach((stat: Record<string, unknown>) => {
    if (stat.type === "candidate-pair" && stat.nominated === true) {
      const available = numeric(stat.availableOutgoingBitrate);
      availableKbps = available === null ? null : Math.round(available / 1000);
      return;
    }
    if (stat.type !== "outbound-rtp" || stat.kind !== "video") {
      return;
    }
    const rid = typeof stat.rid === "string" ? stat.rid : null;
    const key = rid ?? "";
    const bytes = numeric(stat.bytesSent) ?? 0;
    const at = numeric(stat.timestamp) ?? Date.now();
    const kbps = kbpsSince(outlet.samples.get(key), bytes, at);
    outlet.samples.set(key, { bytes, at });
    layers.push({
      rid,
      width: numeric(stat.frameWidth),
      height: numeric(stat.frameHeight),
      fps: numeric(stat.framesPerSecond),
      kbps: kbps === null ? null : Math.round(kbps),
      active: stat.active !== false,
      codec: codecIn(report, stat.codecId),
      encoder: encoderKind(stat),
      encoderName: typeof stat.encoderImplementation === "string" ? stat.encoderImplementation : null,
      limitation: typeof stat.qualityLimitationReason === "string" ? stat.qualityLimitationReason : null,
    });
  });
  uplinkLimitKbps = recordUplink(uplinkLimitKbps, availableKbps, layers.some((layer) => layer.limitation === "bandwidth"));
  return layers.sort((left, right) => SIMULCAST_RIDS.indexOf(left.rid ?? "") - SIMULCAST_RIDS.indexOf(right.rid ?? ""));
}
