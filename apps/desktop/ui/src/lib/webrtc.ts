import type { Id } from "./api";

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

export type VoiceOptions = {
  endpoint: string | null;
  token: string | null;
  iceServers: string[];
  participants: Id[];
  volumes: Record<Id, number>;
  sendSignal: (userId: Id, signal: VoiceSignal) => void;
  onPeerStatus: (userId: Id, status: PeerStatus | null) => void;
};

type VolumeBoost = {
  source: MediaStreamAudioSourceNode;
  gain: GainNode;
};

type VoicePeer = {
  connection: RTCPeerConnection;
  audio: HTMLAudioElement;
  pendingCandidates: RTCIceCandidateInit[];
  stream: MediaStream | null;
  boost: VolumeBoost | null;
};

export type VoiceConnection = {
  endpoint: string | null;
  token: string | null;
  microphone: MediaStream | null;
  peers: Map<Id, VoicePeer>;
  volumes: Map<Id, number>;
  context: AudioContext | null;
  configuration: RTCConfiguration;
  playback: boolean;
  closed: boolean;
  queue: Promise<void>;
  sendSignal: (userId: Id, signal: VoiceSignal) => void;
  onPeerStatus: (userId: Id, status: PeerStatus | null) => void;
};

export type SpeakingMonitor = { stop: () => void };

export const VOLUME_MAX = 2;
const SPEAKING_THRESHOLD = 0.02;
const SPEAKING_HANGOVER_MS = 350;
const SPEAKING_POLL_MS = 80;
const ANALYSER_SIZE = 512;

const MICROPHONE_CONSTRAINTS: MediaStreamConstraints = {
  audio: { echoCancellation: true, noiseSuppression: true, autoGainControl: true },
  video: false,
};

function mediaDevices(): MediaDevices | null {
  const devices: MediaDevices | undefined = navigator.mediaDevices;
  return devices ?? null;
}

async function openMicrophone(): Promise<MediaStream | null> {
  const devices = mediaDevices();
  if (devices === null || typeof devices.getUserMedia !== "function") {
    return null;
  }
  try {
    return await devices.getUserMedia(MICROPHONE_CONSTRAINTS);
  } catch {
    return null;
  }
}

function releaseBoost(peer: VoicePeer): void {
  if (peer.boost !== null) {
    peer.boost.source.disconnect();
    peer.boost.gain.disconnect();
    peer.boost = null;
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
  } catch {
    voice.context = null;
  }
  return voice.context;
}

function clampVolume(volume: number): number {
  return Number.isFinite(volume) ? Math.min(Math.max(volume, 0), VOLUME_MAX) : 1;
}

function applyVolume(voice: VoiceConnection, userId: Id, peer: VoicePeer): void {
  const volume = clampVolume(voice.volumes.get(userId) ?? 1);
  const context = volume > 1 && peer.stream !== null ? boostContext(voice) : null;
  if (context === null || peer.stream === null) {
    releaseBoost(peer);
    peer.audio.volume = Math.min(volume, 1);
    peer.audio.muted = !voice.playback;
    return;
  }
  if (peer.boost === null) {
    const source = context.createMediaStreamSource(peer.stream);
    const gain = context.createGain();
    source.connect(gain);
    gain.connect(context.destination);
    peer.boost = { source, gain };
  }
  peer.boost.gain.gain.value = volume;
  peer.audio.volume = 1;
  peer.audio.muted = true;
  void context.resume().catch(() => undefined);
}

function releasePeer(peer: VoicePeer): void {
  releaseBoost(peer);
  peer.stream = null;
  peer.connection.ontrack = null;
  peer.connection.onicecandidate = null;
  peer.connection.onconnectionstatechange = null;
  peer.connection.close();
  peer.audio.srcObject = null;
  peer.pendingCandidates.length = 0;
}

function peerStatus(state: RTCPeerConnectionState): PeerStatus {
  if (state === "connected") {
    return "connected";
  }
  return state === "failed" || state === "closed" ? "failed" : "connecting";
}

function createPeer(voice: VoiceConnection, userId: Id, initiator: boolean): VoicePeer {
  const previous = voice.peers.get(userId);
  if (previous) {
    releasePeer(previous);
  }
  const connection = new RTCPeerConnection(voice.configuration);
  const audio = new Audio();
  audio.autoplay = true;
  audio.muted = !voice.playback;
  const peer: VoicePeer = { connection, audio, pendingCandidates: [], stream: null, boost: null };
  const current = (): boolean => !voice.closed && voice.peers.get(userId) === peer;

  connection.ontrack = (event: RTCTrackEvent) => {
    event.track.enabled = voice.playback;
    const stream = event.streams[0] ?? new MediaStream([event.track]);
    if (peer.stream !== stream) {
      releaseBoost(peer);
      peer.stream = stream;
    }
    audio.srcObject = stream;
    applyVolume(voice, userId, peer);
    void audio.play().catch(() => undefined);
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
    if (current()) {
      voice.onPeerStatus(userId, peerStatus(connection.connectionState));
    }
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

async function callPeer(voice: VoiceConnection, userId: Id): Promise<void> {
  const peer = createPeer(voice, userId, true);
  const offer = await peer.connection.createOffer();
  await peer.connection.setLocalDescription(offer);
  if (!voice.closed && voice.peers.get(userId) === peer && offer.sdp) {
    voice.sendSignal(userId, { kind: "offer", sdp: offer.sdp });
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
  if (voice.closed) {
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

export async function joinVoice(options: VoiceOptions): Promise<VoiceConnection> {
  if (typeof RTCPeerConnection !== "function") {
    throw new Error("WebRTC n'est pas disponible dans cet environnement");
  }
  const microphone = await openMicrophone();
  const voice: VoiceConnection = {
    endpoint: options.endpoint,
    token: options.token,
    microphone,
    peers: new Map(),
    volumes: new Map(Object.entries(options.volumes)),
    context: null,
    configuration: {
      iceServers: options.iceServers.map((urls) => ({ urls })),
      bundlePolicy: "max-bundle",
    },
    playback: true,
    closed: false,
    queue: Promise.resolve(),
    sendSignal: options.sendSignal,
    onPeerStatus: options.onPeerStatus,
  };
  for (const userId of options.participants) {
    await enqueue(voice, userId, () => callPeer(voice, userId));
  }
  return voice;
}

export function removeVoicePeer(voice: VoiceConnection, userId: Id): void {
  const peer = voice.peers.get(userId);
  if (!peer) {
    return;
  }
  voice.peers.delete(userId);
  releasePeer(peer);
  voice.onPeerStatus(userId, null);
}

export function voicePeerIds(voice: VoiceConnection): Id[] {
  return [...voice.peers.keys()];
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
  for (const peer of connection.peers.values()) {
    peer.audio.muted = !enabled || peer.boost !== null;
    for (const receiver of peer.connection.getReceivers()) {
      receiver.track.enabled = enabled;
    }
  }
}

export function setPeerVolume(connection: VoiceConnection, userId: Id, volume: number): void {
  connection.volumes.set(userId, clampVolume(volume));
  const peer = connection.peers.get(userId);
  if (peer) {
    applyVolume(connection, userId, peer);
  }
}

export function watchSpeaking(
  stream: MediaStream | null,
  onChange: (speaking: boolean) => void,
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
  const signalLevel = (): number => {
    analyser.getFloatTimeDomainData(samples);
    let energy = 0;
    for (const sample of samples) {
      energy += sample * sample;
    }
    return Math.sqrt(energy / samples.length);
  };
  let speaking = false;
  let quietSince = 0;
  const timer = setInterval(() => {
    const live = stream.getAudioTracks().some((track) => track.enabled);
    const level = live ? signalLevel() : 0;
    const now = Date.now();
    if (level >= SPEAKING_THRESHOLD) {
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
  stopStream(connection.microphone);
  for (const peer of connection.peers.values()) {
    releasePeer(peer);
  }
  connection.peers.clear();
  const context = connection.context;
  connection.context = null;
  if (context !== null) {
    void context.close().catch(() => undefined);
  }
}

export async function startScreenShare(): Promise<MediaStream> {
  if (mediaDevices() === null || typeof navigator.mediaDevices.getDisplayMedia !== "function") {
    throw new Error("Le partage d'écran n'est pas disponible dans cet environnement");
  }
  return navigator.mediaDevices.getDisplayMedia({
    video: { frameRate: 30, height: 720 },
    audio: false,
  });
}
