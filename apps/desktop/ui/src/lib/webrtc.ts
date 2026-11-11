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
  sendSignal: (userId: Id, signal: VoiceSignal) => void;
  onPeerStatus: (userId: Id, status: PeerStatus | null) => void;
};

type VoicePeer = {
  connection: RTCPeerConnection;
  audio: HTMLAudioElement;
  pendingCandidates: RTCIceCandidateInit[];
};

export type VoiceConnection = {
  endpoint: string | null;
  token: string | null;
  microphone: MediaStream | null;
  peers: Map<Id, VoicePeer>;
  configuration: RTCConfiguration;
  playback: boolean;
  closed: boolean;
  queue: Promise<void>;
  sendSignal: (userId: Id, signal: VoiceSignal) => void;
  onPeerStatus: (userId: Id, status: PeerStatus | null) => void;
};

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

function releasePeer(peer: VoicePeer): void {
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
  const peer: VoicePeer = { connection, audio, pendingCandidates: [] };
  const current = (): boolean => !voice.closed && voice.peers.get(userId) === peer;

  connection.ontrack = (event: RTCTrackEvent) => {
    event.track.enabled = voice.playback;
    audio.srcObject = event.streams[0] ?? new MediaStream([event.track]);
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
    peer.audio.muted = !enabled;
    for (const receiver of peer.connection.getReceivers()) {
      receiver.track.enabled = enabled;
    }
  }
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
