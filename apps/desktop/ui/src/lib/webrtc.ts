import type {
  Id,
  SfuAnswer,
  SfuPublication,
  SfuSubscription,
  StreamQuality,
  VideoSource,
} from "./api";

export type VoiceMode = "sfu" | "p2p";

export type ShareProfile = "720p30" | "1080p30";

export type VideoStats = {
  width: number | null;
  height: number | null;
  fps: number | null;
  kbps: number | null;
  framesDecoded: number | null;
};

export type LayerStats = {
  rid: string | null;
  width: number | null;
  height: number | null;
  fps: number | null;
  kbps: number | null;
  active: boolean;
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

export type QualityLevel = "good" | "fair" | "poor";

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
};

export type AudioDevice = { id: string; label: string };

export type AudioDevices = { inputs: AudioDevice[]; outputs: AudioDevice[] };

export type MicrophoneTest = {
  stop: () => void;
  setLoopback: (enabled: boolean) => void;
};

export type VoiceOptions = {
  mode: VoiceMode;
  selfId: Id;
  token: string | null;
  iceServers: string[];
  participants: Id[];
  volumes: Record<Id, number>;
  inputDeviceId: string | null;
  outputDeviceId: string | null;
  microphoneEnabled: boolean;
  sendSignal: (userId: Id, signal: VoiceSignal) => void;
  onPeerStatus: (userId: Id, status: PeerStatus | null) => void;
  onLinkStatus: (status: PeerStatus) => void;
  negotiate: (request: SfuRequest) => Promise<SfuAnswer>;
  onSfuFailure: (failure: unknown) => void;
};

type VolumeBoost = {
  source: MediaStreamAudioSourceNode;
  gain: GainNode;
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
};

type Watch = { userId: Id; source: VideoSource; quality: StreamQuality };

type ByteSample = { bytes: number; at: number };

type VideoSlot = {
  transceiver: RTCRtpTransceiver;
  stream: MediaStream;
  watch: Watch | null;
  sample: ByteSample | null;
};

type Outlet = {
  source: VideoSource;
  transceiver: RTCRtpTransceiver;
  profile: ShareProfile;
  live: boolean;
  samples: Map<string, ByteSample>;
};

type SfuLink = {
  connection: RTCPeerConnection;
  sender: RTCRtpSender;
  slots: SfuSlot[];
  wanted: Id[];
  videoSlots: VideoSlot[];
  outlets: Outlet[];
  renegotiate: boolean;
  session: string | null;
  token: string | null;
  busy: boolean;
  dirty: boolean;
  negotiate: (request: SfuRequest) => Promise<SfuAnswer>;
  onFailure: (failure: unknown) => void;
};

type QualitySample = { lost: number; received: number };

export type VoiceConnection = {
  mode: VoiceMode;
  selfId: Id;
  microphone: MediaStream | null;
  peers: Map<Id, VoicePeer>;
  watchdogs: Map<Id, ReturnType<typeof setTimeout>>;
  attempts: Map<Id, number>;
  sfu: SfuLink | null;
  volumes: Map<Id, number>;
  silenced: Set<Id>;
  context: AudioContext | null;
  outputDeviceId: string | null;
  configuration: RTCConfiguration;
  playback: boolean;
  closed: boolean;
  queue: Promise<void>;
  sample: QualitySample | null;
  sendSignal: (userId: Id, signal: VoiceSignal) => void;
  onPeerStatus: (userId: Id, status: PeerStatus | null) => void;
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
const GOOD_RTT_MS = 150;
const POOR_RTT_MS = 400;
const GOOD_LOSS_PERCENT = 2;
const POOR_LOSS_PERCENT = 8;
const GOOD_JITTER_MS = 30;
const POOR_JITTER_MS = 80;
const CALL_TIMEOUT_MS = 6_000;
const CALL_ATTEMPTS = 5;
const VIDEO_CODECS = ["video/vp8", "video/h264", "video/rtx"];
const SIMULCAST_RIDS = ["low", "mid", "high"];
const VIDEO_FRAME_RATE = 30;

type LayerPlan = { scale: number; maxBitrate: number; active: boolean };

const PROFILES: Record<ShareProfile, { width: number; height: number; layers: LayerPlan[] }> = {
  "1080p30": {
    width: 1920,
    height: 1080,
    layers: [
      { scale: 3, maxBitrate: 300_000, active: true },
      { scale: 1.5, maxBitrate: 2_500_000, active: true },
      { scale: 1, maxBitrate: 6_000_000, active: true },
    ],
  },
  "720p30": {
    width: 1280,
    height: 720,
    layers: [
      { scale: 2, maxBitrate: 300_000, active: true },
      { scale: 1, maxBitrate: 2_500_000, active: true },
      { scale: 1, maxBitrate: 2_500_000, active: false },
    ],
  },
};

const VOICE_PROCESSING: MediaTrackConstraints = {
  echoCancellation: true,
  noiseSuppression: true,
  autoGainControl: true,
};

function mediaDevices(): MediaDevices | null {
  const devices: MediaDevices | undefined = navigator.mediaDevices;
  return devices ?? null;
}

async function openMicrophone(deviceId: string | null): Promise<MediaStream | null> {
  const devices = mediaDevices();
  if (devices === null || typeof devices.getUserMedia !== "function") {
    return null;
  }
  if (deviceId !== null) {
    try {
      return await devices.getUserMedia({
        audio: { ...VOICE_PROCESSING, deviceId: { exact: deviceId } },
        video: false,
      });
    } catch {
      return openMicrophone(null);
    }
  }
  try {
    return await devices.getUserMedia({ audio: VOICE_PROCESSING, video: false });
  } catch {
    return null;
  }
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
    playback.boost.source.disconnect();
    playback.boost.gain.disconnect();
    playback.boost = null;
  }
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
  const volume = voice.silenced.has(userId) ? 0 : clampVolume(voice.volumes.get(userId) ?? 1);
  const context = volume > 1 && playback.stream !== null ? boostContext(voice) : null;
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
    playback.boost = { source, gain };
  }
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
  void playback.audio.play().catch(() => undefined);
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

function microphoneTrack(voice: VoiceConnection): MediaStreamTrack | null {
  return voice.microphone?.getAudioTracks()[0] ?? null;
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

function preferVideo(transceiver: RTCRtpTransceiver): void {
  if (typeof transceiver.setCodecPreferences !== "function") {
    return;
  }
  const capabilities = RTCRtpReceiver.getCapabilities?.("video");
  const codecs = capabilities?.codecs ?? [];
  const ordered = VIDEO_CODECS.flatMap((mime) =>
    codecs.filter((codec) => codec.mimeType.toLowerCase() === mime),
  );
  if (!ordered.some((codec) => codec.mimeType.toLowerCase() !== "video/rtx")) {
    return;
  }
  try {
    transceiver.setCodecPreferences(ordered);
  } catch {
    return;
  }
}

export function captureConstraints(profile: ShareProfile): MediaTrackConstraints {
  const { width, height } = PROFILES[profile];
  return {
    width: { ideal: width },
    height: { ideal: height },
    frameRate: { ideal: VIDEO_FRAME_RATE, max: VIDEO_FRAME_RATE },
  };
}

function simulcastEncodings(profile: ShareProfile): RTCRtpEncodingParameters[] {
  return PROFILES[profile].layers.map((layer, index) => ({
    rid: SIMULCAST_RIDS[index],
    active: layer.active,
    scaleResolutionDownBy: layer.scale,
    maxBitrate: layer.maxBitrate,
    maxFramerate: VIDEO_FRAME_RATE,
  }));
}

async function applyProfile(outlet: Outlet): Promise<void> {
  const sender = outlet.transceiver.sender;
  const parameters = sender.getParameters();
  const layers = PROFILES[outlet.profile].layers;
  if (parameters.encodings.length === 0) {
    return;
  }
  const single = parameters.encodings.length === 1;
  const ceiling = Math.max(...layers.filter((layer) => layer.active).map((layer) => layer.maxBitrate));
  parameters.encodings.forEach((encoding, index) => {
    const layer = layers[Math.min(index, layers.length - 1)];
    encoding.active = outlet.live && (single || layer.active);
    encoding.scaleResolutionDownBy = single ? 1 : layer.scale;
    encoding.maxBitrate = single ? ceiling : layer.maxBitrate;
    encoding.maxFramerate = VIDEO_FRAME_RATE;
  });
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
  };

  const microphone = voice.microphone;
  const tracks = microphone?.getAudioTracks() ?? [];
  if (microphone) {
    for (const track of tracks) {
      connection.addTrack(track, microphone);
    }
  }
  if (initiator && tracks.length === 0) {
    connection.addTransceiver("audio", { direction: "recvonly" });
  }
  voice.peers.set(userId, peer);
  voice.onPeerStatus(userId, "connecting");
  return peer;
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

async function answerPeer(voice: VoiceConnection, userId: Id, sdp: string): Promise<void> {
  const peer = createPeer(voice, userId, false);
  await peer.connection.setRemoteDescription({ type: "offer", sdp });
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
      await peer.connection.setRemoteDescription({ type: "answer", sdp: signal.sdp });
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
  return listed;
}

function publications(link: SfuLink): SfuPublication[] {
  const listed: SfuPublication[] = [];
  for (const outlet of link.outlets) {
    const mid = outlet.transceiver.mid;
    if (mid !== null) {
      listed.push({ mid, source: outlet.source });
    }
  }
  return listed;
}

function watches(watch: Watch | null, userId: Id, source: VideoSource): boolean {
  return watch !== null && watch.userId === userId && watch.source === source;
}

function videoSlot(link: SfuLink): VideoSlot {
  const transceiver = link.connection.addTransceiver("video", { direction: "recvonly" });
  preferVideo(transceiver);
  const slot: VideoSlot = {
    transceiver,
    stream: new MediaStream([transceiver.receiver.track]),
    watch: null,
    sample: null,
  };
  link.videoSlots.push(slot);
  return slot;
}

function receiverSlot(voice: VoiceConnection, link: SfuLink): SfuSlot {
  const transceiver = link.connection.addTransceiver("audio", { direction: "recvonly" });
  preferOpus(transceiver);
  const slot: SfuSlot = { ...createPlayback(voice), transceiver, userId: null };
  link.slots.push(slot);
  return slot;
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
    applyVolume(voice, userId, slot);
  }
  return added;
}

async function syncOnce(voice: VoiceConnection, link: SfuLink): Promise<void> {
  const added = reconcileSlots(voice, link) || link.renegotiate;
  if (link.session !== null && !added) {
    const answer = await link.negotiate({ session: link.session, subscriptions: subscriptions(link) });
    link.session = answer.session;
    return;
  }
  link.renegotiate = false;
  const offer = await link.connection.createOffer();
  await link.connection.setLocalDescription(offer);
  if (voice.closed || !offer.sdp) {
    return;
  }
  const request: SfuRequest =
    link.session === null
      ? { token: link.token, sdp: offer.sdp, subscriptions: subscriptions(link) }
      : { session: link.session, sdp: offer.sdp, subscriptions: subscriptions(link) };
  request.publications = publications(link);
  const answer = await link.negotiate(request);
  link.token = null;
  link.session = answer.session;
  if (voice.closed || answer.sdp === null) {
    return;
  }
  await link.connection.setRemoteDescription({ type: "answer", sdp: answer.sdp });
  await Promise.all(link.outlets.map((outlet) => applyProfile(outlet)));
}

function scheduleSync(voice: VoiceConnection, link: SfuLink): Promise<void> {
  link.dirty = true;
  if (link.busy) {
    return Promise.resolve();
  }
  link.busy = true;
  return (async () => {
    try {
      while (link.dirty && !voice.closed) {
        link.dirty = false;
        await syncOnce(voice, link);
      }
    } catch (failure) {
      if (!voice.closed) {
        link.onFailure(failure);
      }
    } finally {
      link.busy = false;
    }
  })();
}

function openSfu(voice: VoiceConnection, options: VoiceOptions): SfuLink {
  const connection = new RTCPeerConnection(voice.configuration);
  const track = microphoneTrack(voice);
  const uplink = connection.addTransceiver(track ?? "audio", {
    direction: "sendonly",
    streams: voice.microphone ? [voice.microphone] : [],
  });
  preferOpus(uplink);
  const link: SfuLink = {
    connection,
    sender: uplink.sender,
    slots: [],
    wanted: options.participants.filter((userId, index, all) => all.indexOf(userId) === index),
    videoSlots: [],
    outlets: [],
    renegotiate: false,
    session: null,
    token: options.token,
    busy: false,
    dirty: false,
    negotiate: options.negotiate,
    onFailure: options.onSfuFailure,
  };
  connection.ontrack = (event: RTCTrackEvent) => {
    const slot = link.slots.find((candidate) => candidate.transceiver === event.transceiver);
    if (slot !== undefined) {
      attach(voice, slot.userId, slot, event.track, new MediaStream([event.track]));
    }
  };
  connection.onconnectionstatechange = () => {
    if (voice.closed || voice.sfu !== link) {
      return;
    }
    const status = peerStatus(connection.connectionState);
    options.onLinkStatus(status);
    if (status === "failed") {
      link.onFailure(new Error("La connexion au relais vocal a échoué"));
    }
  };
  options.onLinkStatus("connecting");
  return link;
}

export async function joinVoice(options: VoiceOptions): Promise<VoiceConnection> {
  if (typeof RTCPeerConnection !== "function") {
    throw new Error("WebRTC n'est pas disponible dans cet environnement");
  }
  const microphone = await openMicrophone(options.inputDeviceId);
  for (const track of microphone?.getAudioTracks() ?? []) {
    track.enabled = options.microphoneEnabled;
  }
  const voice: VoiceConnection = {
    mode: options.mode,
    selfId: options.selfId,
    microphone,
    peers: new Map(),
    watchdogs: new Map(),
    attempts: new Map(),
    sfu: null,
    volumes: new Map(Object.entries(options.volumes)),
    silenced: new Set(),
    context: null,
    outputDeviceId: options.outputDeviceId,
    configuration: {
      iceServers: options.iceServers.map((urls) => ({ urls })),
      bundlePolicy: "max-bundle",
    },
    playback: true,
    closed: false,
    queue: Promise.resolve(),
    sample: null,
    sendSignal: options.sendSignal,
    onPeerStatus: options.onPeerStatus,
  };
  if (options.mode === "sfu") {
    const link = openSfu(voice, options);
    voice.sfu = link;
    link.dirty = true;
    link.busy = true;
    try {
      while (link.dirty && !voice.closed) {
        link.dirty = false;
        await syncOnce(voice, link);
      }
    } catch (failure) {
      leaveVoice(voice);
      throw failure;
    } finally {
      link.busy = false;
    }
    return voice;
  }
  for (const userId of options.participants) {
    if (initiates(voice, userId)) {
      await enqueue(voice, userId, () => callPeer(voice, userId));
    }
  }
  return voice;
}

export function addVoiceParticipant(voice: VoiceConnection, userId: Id): void {
  if (voice.closed || userId === voice.selfId) {
    return;
  }
  const link = voice.sfu;
  if (link === null) {
    if (voice.mode === "p2p" && initiates(voice, userId)) {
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
  const link = voice.sfu;
  if (link !== null) {
    link.wanted = link.wanted.filter((known) => known !== userId);
    reconcileSlots(voice, link);
    return;
  }
  disarm(voice, userId);
  voice.attempts.delete(userId);
  const peer = voice.peers.get(userId);
  if (!peer) {
    return;
  }
  voice.peers.delete(userId);
  releasePeer(peer);
  voice.onPeerStatus(userId, null);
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
  for (const receiver of receivers(connection)) {
    receiver.track.enabled = enabled;
  }
}

export function setPeerVolume(connection: VoiceConnection, userId: Id, volume: number): void {
  connection.volumes.set(userId, clampVolume(volume));
  for (const [owner, playback] of playbacks(connection)) {
    if (owner === userId) {
      applyVolume(connection, userId, playback);
    }
  }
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
  for (const [owner, playback] of playbacks(connection)) {
    if (owner === userId) {
      applyVolume(connection, userId, playback);
    }
  }
}

function senders(connection: VoiceConnection): RTCRtpSender[] {
  if (connection.sfu !== null) {
    return [connection.sfu.sender];
  }
  return [...connection.peers.values()].flatMap((peer) =>
    peer.connection.getSenders().filter((sender) => sender.track === null || sender.track.kind === "audio"),
  );
}

export async function replaceMicrophone(
  connection: VoiceConnection,
  deviceId: string | null,
): Promise<MediaStream | null> {
  const next = await openMicrophone(deviceId);
  if (next === null || connection.closed) {
    stopStream(next);
    return null;
  }
  const track = next.getAudioTracks()[0] ?? null;
  const enabled = connection.microphone?.getAudioTracks()[0]?.enabled ?? true;
  if (track !== null) {
    track.enabled = enabled;
  }
  for (const sender of senders(connection)) {
    await sender.replaceTrack(track).catch(() => undefined);
  }
  stopStream(connection.microphone);
  connection.microphone = next;
  return next;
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
  if (connection.context !== null) {
    routes.push(routeTo(connection.context as SinkTarget, deviceId));
  }
  await Promise.all(routes);
}

function numeric(value: unknown): number | null {
  return typeof value === "number" && Number.isFinite(value) ? value : null;
}

function grade(rttMs: number | null, lossPercent: number | null, jitterMs: number | null): QualityLevel {
  const rtt = rttMs ?? 0;
  const loss = lossPercent ?? 0;
  const jitter = jitterMs ?? 0;
  if (rtt > POOR_RTT_MS || loss > POOR_LOSS_PERCENT || jitter > POOR_JITTER_MS) {
    return "poor";
  }
  if (rtt > GOOD_RTT_MS || loss > GOOD_LOSS_PERCENT || jitter > GOOD_JITTER_MS) {
    return "fair";
  }
  return "good";
}

function average(values: number[]): number | null {
  if (values.length === 0) {
    return null;
  }
  return values.reduce((sum, value) => sum + value, 0) / values.length;
}

export async function readQuality(connection: VoiceConnection): Promise<NetworkQuality | null> {
  const links =
    connection.sfu !== null
      ? [connection.sfu.connection]
      : [...connection.peers.values()].map((peer) => peer.connection);
  const live = links.filter((link) => link.connectionState === "connected");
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
  return { rttMs, lossPercent, jitterMs, level: grade(rttMs, lossPercent, jitterMs) };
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
  onLevel: (level: number) => void;
}): Promise<MicrophoneTest | null> {
  if (typeof AudioContext !== "function") {
    return null;
  }
  const stream = await openMicrophone(options.deviceId);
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
  const analyser = context.createAnalyser();
  analyser.fftSize = ANALYSER_SIZE;
  source.connect(analyser);
  let looping = false;
  const setLoopback = (enabled: boolean): void => {
    if (enabled === looping) {
      return;
    }
    looping = enabled;
    if (enabled) {
      source.connect(context.destination);
    } else {
      source.disconnect(context.destination);
    }
  };
  setLoopback(options.loopback);
  const samples = new Float32Array(ANALYSER_SIZE);
  const timer = setInterval(() => {
    analyser.getFloatTimeDomainData(samples);
    options.onLevel(Math.min(1, rootMeanSquare(samples) * LEVEL_GAIN));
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
      stopStream(stream);
      void context.close().catch(() => undefined);
      options.onLevel(0);
    },
    setLoopback,
  };
}

export function watchSpeaking(
  stream: MediaStream | null,
  onChange: (speaking: boolean) => void,
  threshold: () => number = () => SPEAKING_THRESHOLD,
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
    if (live && level >= threshold()) {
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
}

export function leaveVoice(connection: VoiceConnection): void {
  connection.closed = true;
  for (const timer of connection.watchdogs.values()) {
    clearTimeout(timer);
  }
  connection.watchdogs.clear();
  stopStream(connection.microphone);
  for (const peer of connection.peers.values()) {
    releasePeer(peer);
  }
  connection.peers.clear();
  const link = connection.sfu;
  connection.sfu = null;
  if (link !== null) {
    link.connection.ontrack = null;
    link.connection.onconnectionstatechange = null;
    for (const slot of link.slots) {
      detach(slot);
    }
    link.slots.length = 0;
    link.videoSlots.length = 0;
    link.outlets.length = 0;
    link.connection.close();
  }
  const context = connection.context;
  connection.context = null;
  if (context !== null) {
    void context.close().catch(() => undefined);
  }
}

export async function captureScreen(profile: ShareProfile): Promise<MediaStream> {
  const devices = mediaDevices();
  if (devices === null || typeof devices.getDisplayMedia !== "function") {
    throw new Error("Le partage d'écran n'est pas disponible dans cet environnement");
  }
  const stream = await devices.getDisplayMedia({ video: captureConstraints(profile), audio: false });
  for (const track of stream.getVideoTracks()) {
    track.contentHint = "detail";
  }
  return stream;
}

export async function captureCamera(): Promise<MediaStream> {
  const devices = mediaDevices();
  if (devices === null || typeof devices.getUserMedia !== "function") {
    throw new Error("La caméra n'est pas disponible dans cet environnement");
  }
  const stream = await devices.getUserMedia({ video: captureConstraints("720p30"), audio: false });
  for (const track of stream.getVideoTracks()) {
    track.contentHint = "motion";
  }
  return stream;
}

export function carriesVideo(connection: VoiceConnection): boolean {
  return !connection.closed && connection.sfu !== null;
}

export async function publishVideo(
  connection: VoiceConnection,
  source: VideoSource,
  track: MediaStreamTrack | null,
  profile: ShareProfile,
): Promise<boolean> {
  const link = connection.sfu;
  if (link === null || connection.closed) {
    return false;
  }
  let outlet = link.outlets.find((candidate) => candidate.source === source);
  if (outlet === undefined) {
    if (track === null) {
      return true;
    }
    const transceiver = link.connection.addTransceiver(track, {
      direction: "sendonly",
      streams: [new MediaStream([track])],
      sendEncodings: simulcastEncodings(profile),
    });
    preferVideo(transceiver);
    outlet = { source, transceiver, profile, live: true, samples: new Map() };
    link.outlets.push(outlet);
    link.renegotiate = true;
    await scheduleSync(connection, link);
    return true;
  }
  outlet.profile = profile;
  outlet.live = track !== null;
  outlet.samples.clear();
  await outlet.transceiver.sender.replaceTrack(track).catch(() => undefined);
  await applyProfile(outlet);
  return true;
}

export function watchVideo(
  connection: VoiceConnection,
  userId: Id,
  source: VideoSource,
  quality: StreamQuality,
): MediaStream | null {
  const link = connection.sfu;
  if (link === null || connection.closed || userId === connection.selfId) {
    return null;
  }
  let slot = link.videoSlots.find((candidate) => watches(candidate.watch, userId, source));
  if (slot === undefined) {
    slot = link.videoSlots.find((candidate) => candidate.watch === null);
    if (slot === undefined) {
      slot = videoSlot(link);
      link.renegotiate = true;
    }
    slot.sample = null;
  }
  slot.watch = { userId, source, quality };
  void scheduleSync(connection, link);
  return slot.stream;
}

export function unwatchVideo(connection: VoiceConnection, userId: Id, source: VideoSource): void {
  const link = connection.sfu;
  if (link === null) {
    return;
  }
  const slot = link.videoSlots.find((candidate) => watches(candidate.watch, userId, source));
  if (slot === undefined) {
    return;
  }
  slot.watch = null;
  slot.sample = null;
  if (!connection.closed) {
    void scheduleSync(connection, link);
  }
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
  const slot = connection.sfu?.videoSlots.find((candidate) => watches(candidate.watch, userId, source));
  if (slot === undefined || connection.closed) {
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
    found = {
      width: numeric(stat.frameWidth),
      height: numeric(stat.frameHeight),
      fps: numeric(stat.framesPerSecond),
      kbps: kbps === null ? null : Math.round(kbps),
      framesDecoded: numeric(stat.framesDecoded),
    };
  });
  return found;
}

export async function readPublishStats(
  connection: VoiceConnection,
  source: VideoSource,
): Promise<LayerStats[]> {
  const outlet = connection.sfu?.outlets.find((candidate) => candidate.source === source);
  if (outlet === undefined || connection.closed) {
    return [];
  }
  const report = await outlet.transceiver.sender.getStats();
  const layers: LayerStats[] = [];
  report.forEach((stat: Record<string, unknown>) => {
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
    });
  });
  return layers.sort((left, right) => SIMULCAST_RIDS.indexOf(left.rid ?? "") - SIMULCAST_RIDS.indexOf(right.rid ?? ""));
}
