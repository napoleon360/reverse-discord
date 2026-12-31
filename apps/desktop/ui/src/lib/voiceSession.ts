import { get } from "svelte/store";
import * as api from "./api";
import type { Id } from "./api";
import { STANDARD_VAD_THRESHOLD, gainOf } from "./audioPrefs";
import { callSealed, sealRunning } from "./callSeal";
import { EFFECT_LOST, EFFECT_REFUSED, cameraRefusal } from "./cameraStatus";
import { engineCaps } from "./engineCaps";
import type { MediaCipher } from "./mediaCipher";
import { tellNoCalls } from "./noCalls";
import { STREAM, grants } from "./permissions";
import type { RelaySession } from "./relay/session";
import { forgetRoom, knownSealed, noteEntered } from "./sealMemory";
import { canSealMedia } from "./sealSupport";
import type { ShareSurface } from "./shareAudio";
import { ShareFailureRoute } from "./shareFailures";
import { evictedForWatch } from "./stageGrid";
import { STREAM_HOLD_MS, holdDecision } from "./streamHold";
import { dismissToast, pushToast } from "./toasts";
import { voiceAsking } from "./voiceDock";
import { RETURN_HOLD_MS } from "./voiceReturn";
import { IDLE_DETECTOR, stepSlowDetector } from "./voiceGate";
import { claimVoice, releaseVoice } from "./voiceTabs";
import type { PeerStatus, ShareProfile, TransportReport, VoiceConnection, VoiceSignal } from "./webrtc";
import {
  activationOf,
  adoptConnection,
  app,
  applyLocalAudio,
  callOthers,
  cameraCapture,
  comingBack,
  describe,
  endRejoin,
  endVoice,
  enterVoice,
  explainWithNotice,
  followSeat,
  gateway,
  idleVoice,
  inDmCall,
  inLocalSet,
  loseSeat,
  movedAt,
  nativeShare,
  noteEntry,
  playFx,
  previewStop,
  reenterVoice,
  reportOwnSpeech,
  resetVoice,
  rtc,
  run,
  screenCapture,
  seatTrail,
  sessionExpired,
  setCameraCapture,
  setNativeShare,
  setPreviewStop,
  setScreenCapture,
  setSpeakingMonitor,
  streamKey,
  suspendVoice,
  syncVoiceFlags,
  takeSignals,
  voiceConnection,
  voiceEpoch,
  voiceInput,
  voiceTarget,
} from "./store";
import type { AppState, RtcModule, Seat, VoiceFlags, VoicePresence, WatchedStream } from "./store";

export { canSealMedia };

let qualityTimer: ReturnType<typeof setInterval> | null = null;

let sealedRoom: Id | null = null;

let clearRoom: Id | null = null;

let accepted: Id | null = null;

let voiceRecoveries = 0;

let lastRecovery = 0;

const streamHolds = new Map<string, { since: number; limit: number; timer: ReturnType<typeof setTimeout> }>();

let cameraStart: Promise<boolean> | null = null;

const opening = new Set<MediaStream>();

const QUALITY_POLL_MS = 2_000;

const GATEWAY_CHECK_POLLS = 5;

export const UNHEARD_POLLS = 23;

const VOICE_RECOVERY_LIMIT = 3;

const VOICE_RECOVERY_WINDOW_MS = 60_000;

const SEAL_UNLOADED =
  "Le chiffrement de l'appel n'a pas pu se charger : rien n'a été envoyé. Vérifiez votre connexion, puis rejoignez l'appel";

const MOVED_JOIN_MS = 10_000;

const UNSEALED =
  "L'appel que vous alliez rejoindre était annoncé chiffré, et le serveur ne le chiffre plus : rien n'a été envoyé. Vérifiez le réglage affiché avant de le rejoindre de nouveau";

function remembered(channelId: Id): boolean {
  const userId = get(app).user?.id;
  return userId !== undefined && accepted !== channelId && knownSealed(userId, channelId);
}

export function sealExpected(channelId: Id, restoring: boolean): boolean {
  if (restoring) {
    accepted = null;
    if (clearRoom === channelId) {
      return sealRunning(get(app), channelId) === true;
    }
  }
  return sealedRoom === channelId || callSealed(get(app), channelId) || remembered(channelId);
}

export async function mayEnter(channelId: Id): Promise<boolean> {
  accepted = null;
  if (!engineCaps().peerConnection) {
    tellNoCalls(get(app).baseUrl);
    return false;
  }
  if (callSealed(get(app), channelId) || !remembered(channelId)) {
    return true;
  }
  voiceAsking.set(true);
  try {
    const { askUnsealed } = await import("./unsealedGate");
    if (!(await askUnsealed(channelId))) {
      return false;
    }
  } finally {
    voiceAsking.set(false);
  }
  accepted = channelId;
  return true;
}

export function forgetSeal(): void {
  releaseVoice();
  noteCameraRefusal(null);
  sealedRoom = null;
  clearRoom = null;
  accepted = null;
}

export function stopQualityPolling(): void {
  if (qualityTimer !== null) {
    clearInterval(qualityTimer);
    qualityTimer = null;
  }
}

export function stopOpening(): void {
  opening.forEach((stream) => rtc?.stopStream(stream));
}

export function releaseHolds(): void {
  for (const hold of streamHolds.values()) {
    clearTimeout(hold.timer);
  }
  streamHolds.clear();
}

function speechThreshold(): number {
  const state = get(app);
  const mode = voiceInput(state);
  const wanted =
    voiceConnection !== null && rtc !== null && mode.gate ? rtc.voiceSensitivity(voiceConnection) : mode.threshold;
  return wanted / Math.max(gainOf(state.audio.inputVolume), 0.05);
}

export function ownSpeech(): (level: number) => boolean {
  let detector = IDLE_DETECTOR;
  return (level) => {
    const state = get(app);
    if (voiceInput(state).gate) {
      detector = IDLE_DETECTOR;
      return level >= speechThreshold();
    }
    detector = stepSlowDetector(detector, level * gainOf(state.audio.inputVolume), STANDARD_VAD_THRESHOLD, performance.now());
    return detector.open;
  };
}

function setPeerStatus(userId: Id, status: PeerStatus | null): void {
  app.update((state) => {
    const peers = { ...state.voice.peers };
    if (status === null) {
      delete peers[userId];
    } else {
      peers[userId] = status;
    }
    return { ...state, voice: { ...state.voice, peers } };
  });
}

function sendSignal(userId: Id, signal: VoiceSignal): void {
  gateway?.sendVoiceSignal(userId, signal);
}

function setSending(epoch: number, sending: boolean): void {
  if (epoch !== voiceEpoch || get(app).voice.sending === sending) {
    return;
  }
  app.update((state) => ({ ...state, voice: { ...state.voice, sending } }));
}

function setUngated(epoch: number, ungated: boolean): void {
  if (epoch !== voiceEpoch || (get(app).voice.ungated === true) === ungated) {
    return;
  }
  app.update((state) => ({ ...state, voice: { ...state.voice, ungated } }));
  if (ungated) {
    void import("./voiceNotices").then((loaded) => loaded.showUngated()).catch(() => undefined);
  }
}

export function seatChanged(channelId: Id): boolean {
  const trail = seatTrail ?? [];
  const taken = trail.findIndex((seat) => seat?.channelId === channelId);
  const since = taken < 0 ? [] : trail.slice(taken);
  const last = since.at(-1);
  if (since.includes(null)) {
    loseSeat();
  } else if (last && last.channelId !== channelId) {
    followSeat(last);
  } else {
    return false;
  }
  return true;
}

function setLinkStatus(epoch: number, status: PeerStatus): void {
  if (epoch !== voiceEpoch) {
    return;
  }
  if (status === "connected") {
    voiceRecoveries = 0;
  }
  app.update((state) => ({ ...state, voice: { ...state.voice, link: status } }));
}

function setTransport(epoch: number, report: TransportReport): void {
  if (epoch !== voiceEpoch) {
    return;
  }
  app.update((state) => ({ ...state, voice: { ...state.voice, ...report } }));
  const connection = voiceConnection;
  const media = rtc;
  if (connection === null || media === null) {
    return;
  }
  const { watching } = get(app);
  const routed = watching.map((entry) => {
    const stream = media.watchedStream(connection, entry.userId, entry.source);
    return stream === entry.stream ? entry : { ...entry, stream };
  });
  if (routed.some((entry, index) => entry !== watching[index])) {
    app.update((state) => ({ ...state, watching: routed }));
  }
}

function recoverVoice(epoch: number, failure: unknown, linked = true): void {
  const target = voiceTarget;
  if (epoch !== voiceEpoch || target === null || seatChanged(target.channelId)) {
    return;
  }
  if (linked && voiceConnection !== null && rtc !== null && rtc.fallBackToRelay(voiceConnection)) {
    voiceRecoveries = 0;
    return;
  }
  const now = Date.now();
  voiceRecoveries = now - lastRecovery > VOICE_RECOVERY_WINDOW_MS ? 1 : voiceRecoveries + 1;
  lastRecovery = now;
  if (voiceRecoveries > VOICE_RECOVERY_LIMIT) {
    voiceRecoveries = 0;
    resetVoice();
    app.update((state) => ({
      ...state,
      voice: idleVoice(),
      error: state.voice.encrypted === true ? (failure instanceof TypeError ? SEAL_UNLOADED : describe(failure)) : `Relais vocal indisponible : ${describe(failure)}`,
    }));
    void api.leaveVoice().catch(() => undefined);
    return;
  }
  void run(() => reenterVoice(target.guildId, target.channelId));
}

function startQualityPolling(epoch: number): void {
  stopQualityPolling();
  let polls = 0;
  let unheard = 0;
  qualityTimer = setInterval(() => {
    const connection = voiceConnection;
    const media = rtc;
    if (connection === null || media === null || epoch !== voiceEpoch) {
      return;
    }
    const { link, peers } = get(app).voice;
    const linked = link === "connected" || Object.values(peers).includes("connected");
    polls += 1;
    unheard = linked ? 0 : unheard + 1;
    if (unheard > UNHEARD_POLLS) {
      suspendVoice();
      return;
    }
    if (!linked && polls % GATEWAY_CHECK_POLLS === 0) {
      void gateway?.ping().then((delay) => {
        unheard = delay === null ? unheard : 0;
      });
    }
    void media
      .readQuality(connection)
      .then((quality) => {
        if (epoch === voiceEpoch) {
          app.update((state) => ({ ...state, voice: { ...state.voice, quality } }));
        }
      })
      .catch(() => undefined);
  }, QUALITY_POLL_MS);
}

function volumeGains(volumes: Record<Id, number>): Record<Id, number> {
  const gains: Record<Id, number> = {};
  for (const [userId, percent] of Object.entries(volumes)) {
    gains[userId] = percent / 100;
  }
  return gains;
}

export type Boarding = {
  media: RtcModule;
  server: api.VoiceServer;
  epoch: number;
  relay: RelaySession | null;
  flags: VoiceFlags;
  from: Seat | null;
  guildId: Id | null;
  channelId: Id;
  sealed: boolean;
};

export async function openSeat(boarding: Boarding): Promise<void> {
  const { media, server, epoch, relay, from, guildId, channelId } = boarding;
  let { flags } = boarding;
  const restoring = flags.restoring === true;
  const resumed = restoring && clearRoom === server.channel_id;
  if (!server.encrypted && (boarding.sealed || (!resumed && remembered(server.channel_id)))) {
    void api.leaveVoice().catch(() => undefined);
    if (!restoring) {
      resetVoice();
      app.update((state) => ({ ...state, voice: idleVoice() }));
    }
    throw new Error(UNSEALED);
  }
  if (restoring && sealedRoom !== null && !server.encrypted) {
    flags = { ...flags, muted: true };
    await endScreenShare(false);
    await endCamera(false);
    void import("./voiceNotices").then((loaded) => loaded.showVoiceNotice("uncovered", [], ""));
    if (epoch !== voiceEpoch) {
      return;
    }
  }
  const seated = get(app).user?.id;
  if (seated !== undefined && server.encrypted) {
    noteEntered(seated, server.channel_id);
  } else if (seated !== undefined && accepted !== null) {
    forgetRoom(seated, accepted);
  }
  if (seated !== undefined) {
    claimVoice(seated, () => {
      if (voiceTarget !== null) {
        endVoice("tab");
      }
    });
  }
  accepted = null;
  sealedRoom = server.encrypted ? server.channel_id : null;
  clearRoom = server.encrypted ? null : server.channel_id;
  app.update((state) => {
    const voiceStates = { ...state.voiceStates };
    for (const userId of server.participants) {
      voiceStates[userId] = voiceStates[userId] ?? {
        guildId: server.guild_id,
        channelId: server.channel_id,
        muted: false,
        deafened: false,
        serverMuted: false,
        serverDeafened: false,
        streaming: false,
        video: false,
        since: null,
        encrypted: server.encrypted,
      };
    }
    return {
      ...state,
      voiceStates,
      voice: { ...idleVoice(), ...flags, mode: server.mode, canStream: state.voice.canStream, encrypted: server.encrypted },
    };
  });
  const joiningState = get(app);
  const { userVolumes, audioInputId, audioOutputId, user } = joiningState;
  const ownPresence = user === null ? undefined : joiningState.voiceStates[user.id];
  const joiningMode = voiceInput(joiningState);
  let connection: VoiceConnection;
  let cipher: MediaCipher | null = null;
  try {
    if (server.encrypted) {
      const [{ openCipher }] = await Promise.all([import("./voiceSeal"), import("./voiceMls")]);
      cipher = await openCipher(user?.id ?? "0", (failure) => recoverVoice(epoch, failure, false));
      if (epoch !== voiceEpoch) {
        cipher.close();
        return;
      }
    }
    connection = await media.joinVoice({
      cipher,
      mode: server.mode,
      selfId: user?.id ?? "0",
      token: server.token,
      iceServers: server.ice_servers,
      turn: server.turn,
      participants: server.participants,
      volumes: volumeGains(userVolumes),
      inputDeviceId: audioInputId,
      outputDeviceId: audioOutputId,
      microphoneEnabled:
        !flags.muted &&
        !flags.deafened &&
        ownPresence?.serverMuted !== true &&
        !joiningMode.pushToTalk,
      playbackEnabled: !flags.deafened && ownPresence?.serverDeafened !== true,
      voiceActivation: activationOf(joiningState),
      processing: joiningMode.processing,
      inputGain: gainOf(joiningState.audio.inputVolume),
      outputGain: gainOf(joiningState.audio.outputVolume),
      streamVolumes: volumeGains(joiningState.streamVolumes),
      relay,
      sendSignal,
      onPeerStatus: setPeerStatus,
      onLinkStatus: (status) => setLinkStatus(epoch, status),
      onTransport: (report) => setTransport(epoch, report),
      onSending: (sending) => setSending(epoch, sending),
      onUngated: (ungated) => setUngated(epoch, ungated),
      negotiate: media.negotiateSfu,
      probeToken: () => api.probeToken(),
      onSfuFailure: (failure) => recoverVoice(epoch, failure),
      onPlaybackBlocked: (blocked) => {
        if (epoch === voiceEpoch) {
          app.update((state) => (state.streamSoundBlocked === blocked ? state : { ...state, streamSoundBlocked: blocked }));
        }
      },
    });
  } catch (failure) {
    cipher?.close();
    if (epoch !== voiceEpoch) {
      return;
    }
    endRejoin();
    if (server.mode === "sfu") {
      recoverVoice(epoch, failure);
      return;
    }
    resetVoice();
    app.update((state) => ({ ...state, voice: idleVoice() }));
    void api.leaveVoice().catch(() => undefined);
    throw failure;
  }
  if (epoch !== voiceEpoch || seatChanged(server.channel_id)) {
    media.leaveVoice(connection);
    return;
  }
  adoptConnection(connection);
  void import("./voiceAddons").then((addons) => addons.attachVoice(connection));
  if (server.mode === "p2p" && (cipher === null || !restoring)) {
    voiceRecoveries = 0;
  }
  const answered = guildId === null && callOthers(get(app), get(app).calls[channelId]) > 0;
  if (answered && from?.channelId !== channelId && !restoring) {
    playFx("call.connected");
  } else if (guildId !== null && from?.channelId !== channelId && !restoring && Date.now() - movedAt > MOVED_JOIN_MS) {
    playFx("voice.join_self");
  }
  const microphone = media.hasMicrophone(connection);
  const muted = flags.muted || !microphone;
  const ownId = get(app).user?.id;
  const own = ownId === undefined ? undefined : get(app).voiceStates[ownId];
  app.update((state) => ({
    ...state,
    voice: {
      connected: true,
      muted,
      deafened: flags.deafened,
      serverMuted: own?.serverMuted === true,
      serverDeafened: own?.serverDeafened === true,
      suppressed: own?.suppressed === true,
      mode: server.mode,
      link: server.mode === "sfu" ? (state.voice.link ?? "connecting") : null,
      quality: null,
      endpoint: server.endpoint,
      guildId: server.guild_id,
      channelId: server.channel_id,
      ssrc: server.ssrc,
      microphone,
      peers: state.voice.peers,
      canStream: state.voice.canStream,
      pttHeld: false,
      transport: state.voice.transport,
      relayPeers: state.voice.relayPeers,
      videoReady: state.voice.videoReady,
      sending: state.voice.sending,
      ungated: state.voice.ungated === true,
      encrypted: server.encrypted,
    },
  }));
  void refreshStreamPermission();
  setSpeakingMonitor(media.watchSpeaking(connection.microphone, reportOwnSpeech, ownSpeech()));
  if (cipher !== null) {
    cipher.onHold = () => reportOwnSpeech(false);
  }
  for (const [userId, signal, room] of takeSignals()) {
    if (room === server.channel_id) {
      void media.handleVoiceSignal(connection, userId, signal);
    }
  }
  const { voiceStates, screenSharing } = get(app);
  for (const userId of media.voicePeerIds(connection)) {
    if (voiceStates[userId]?.channelId !== server.channel_id) {
      media.removeVoicePeer(connection, userId);
    }
  }
  if (connection.mode === "sfu") {
    for (const [userId, presence] of Object.entries(voiceStates)) {
      if (presence.channelId === server.channel_id && userId !== ownId) {
        media.addVoiceParticipant(connection, userId, presence.bot === true);
      }
    }
  } else {
    const linked = new Set(media.voicePeerIds(connection));
    for (const [userId, presence] of Object.entries(voiceStates)) {
      if (presence.channelId === server.channel_id && userId !== ownId && !linked.has(userId)) {
        media.addVoiceParticipant(connection, userId, presence.bot === true);
      }
    }
  }
  applyLocalAudio();
  startQualityPolling(epoch);
  const { cameraOn, shareProfile } = get(app);
  if (muted || flags.deafened || screenSharing || cameraOn) {
    syncVoiceFlags();
  }
  await restoreVideo(media, connection, shareProfile);
}

async function restoreVideo(media: RtcModule, connection: VoiceConnection, profile: ShareProfile): Promise<void> {
  const screenTrack = screenCapture?.getVideoTracks()[0] ?? null;
  const cameraTrack = cameraCapture?.getVideoTracks()[0] ?? null;
  if (!media.supportsVideo(connection)) {
    endRejoin();
    if (screenTrack !== null) {
      await endScreenShare(true);
    }
    if (cameraTrack !== null) {
      await endCamera(true);
    }
    app.update((state) => ({ ...state, watching: [], focusedStream: null }));
    return;
  }
  if (screenTrack !== null || cameraTrack !== null) {
    try {
      await api.setVoiceStream({ self_stream: screenTrack !== null, self_video: cameraTrack !== null });
    } catch (failure) {
      endRejoin();
      await endScreenShare(false);
      await endCamera(false);
      app.update((state) => ({ ...state, error: shareFailure(failure) }));
    }
  }
  endRejoin();
  if (screenCapture !== null && screenTrack !== null) {
    await media.publishVideo(connection, "screen", screenTrack, profile);
    const sound = screenCapture.getAudioTracks()[0] ?? null;
    if (sound !== null) {
      await media.publishScreenAudio(connection, sound).catch(() => false);
    }
  }
  if (cameraCapture !== null && cameraTrack !== null) {
    await media.publishVideo(connection, "camera", cameraTrack, "720p30");
  }
  const { watching, voiceStates } = get(app);
  if (watching.length === 0) {
    return;
  }
  const kept: WatchedStream[] = [];
  for (const entry of watching) {
    const presence = voiceStates[entry.userId];
    if (presence === undefined || !broadcasts(presence, entry.source)) {
      if (comingBack) {
        kept.push({ ...entry, held: true, stream: null });
        holdStream(entry, RETURN_HOLD_MS);
      }
      continue;
    }
    kept.push({ ...entry, stream: media.watchVideo(connection, entry.userId, entry.source, entry.quality) });
  }
  app.update((state) => ({ ...state, watching: kept }));
}

function broadcasts(presence: VoicePresence, source: api.VideoSource): boolean {
  return source === "screen" ? presence.streaming : presence.video;
}

export async function joinDmCall(dmId: Id, video: boolean): Promise<boolean> {
  if (!inDmCall(get(app), dmId)) {
    let joined: boolean;
    try {
      await enterVoice(null, dmId, { muted: false, deafened: false });
      joined = inDmCall(get(app), dmId);
    } catch (failure) {
      const direct = get(app).dms.find((entry) => entry.id === dmId)?.is_group === false;
      if (direct && failure instanceof api.ApiError && failure.status === 403) {
        explainWithNotice("call", dmId, failure);
      } else if (!sessionExpired(failure)) {
        const error = describe(failure);
        noteEntry(error);
        app.update((state) => ({ ...state, error }));
      }
      return false;
    }
    if (!joined) {
      return false;
    }
    noteEntry(null);
  }
  if (video) {
    return startCamera();
  }
  return true;
}

function streamPresence(presence: VoicePresence | null, source: api.VideoSource) {
  const channelId = voiceTarget?.channelId ?? null;
  return {
    present: presence !== null,
    sameChannel: presence !== null && presence.channelId === channelId,
    broadcasting: presence !== null && broadcasts(presence, source),
  };
}

function markHeld(key: string, held: boolean, stream: MediaStream | null): void {
  app.update((state) => ({
    ...state,
    watching: state.watching.map((entry) =>
      streamKey(entry.userId, entry.source) === key
        ? { ...entry, held, stream: stream ?? entry.stream }
        : entry,
    ),
  }));
}

function endHold(key: string): void {
  const hold = streamHolds.get(key);
  if (hold !== undefined) {
    clearTimeout(hold.timer);
    streamHolds.delete(key);
  }
}

function dropWatched(keys: string[]): void {
  if (keys.length === 0) {
    return;
  }
  const gone = get(app).watching.filter((entry) => keys.includes(streamKey(entry.userId, entry.source)));
  for (const entry of gone) {
    endHold(streamKey(entry.userId, entry.source));
    if (voiceConnection !== null && rtc !== null) {
      rtc.unwatchVideo(voiceConnection, entry.userId, entry.source);
    }
  }
  app.update((state) => forgetWatched(state, state.watching.filter((entry) => gone.includes(entry))));
}

function resumeStream(entry: WatchedStream): void {
  const key = streamKey(entry.userId, entry.source);
  endHold(key);
  const stream =
    voiceConnection === null || rtc === null
      ? null
      : rtc.watchVideo(voiceConnection, entry.userId, entry.source, entry.quality);
  markHeld(key, false, stream);
}

function expireHold(key: string): void {
  if (!streamHolds.has(key)) {
    return;
  }
  const entry = get(app).watching.find((candidate) => streamKey(candidate.userId, candidate.source) === key);
  if (entry === undefined) {
    endHold(key);
    return;
  }
  const presence = get(app).voiceStates[entry.userId] ?? null;
  const hold = streamHolds.get(key);
  const decision = holdDecision(streamPresence(presence, entry.source), hold?.since ?? null, Date.now(), hold?.limit);
  if (decision === "resume" || decision === "keep") {
    resumeStream(entry);
  } else {
    dropWatched([key]);
  }
}

function holdStream(entry: WatchedStream, limit: number = STREAM_HOLD_MS): void {
  const key = streamKey(entry.userId, entry.source);
  if (!streamHolds.has(key)) {
    streamHolds.set(key, {
      since: Date.now(),
      limit,
      timer: setTimeout(() => expireHold(key), limit),
    });
  }
  if (!entry.held) {
    markHeld(key, true, null);
  }
}

export function pruneWatching(userId: Id, presence: VoicePresence | null): void {
  const now = Date.now();
  const gone: string[] = [];
  if (get(app).voice.suspended === true || comingBack) {
    return;
  }
  for (const entry of get(app).watching) {
    if (entry.userId !== userId) {
      continue;
    }
    const key = streamKey(entry.userId, entry.source);
    const hold = streamHolds.get(key);
    const decision = holdDecision(streamPresence(presence, entry.source), hold?.since ?? null, now, hold?.limit);
    if (decision === "drop") {
      gone.push(key);
    } else if (decision === "hold") {
      holdStream(entry);
    } else if (decision === "resume") {
      resumeStream(entry);
    }
  }
  dropWatched(gone);
}

function forgetWatched(state: AppState, gone: WatchedStream[]): AppState {
  const watching = state.watching.filter((entry) => !gone.includes(entry));
  const focused = watching.some((entry) => streamKey(entry.userId, entry.source) === state.focusedStream);
  return {
    ...state,
    watching,
    focusedStream: focused
      ? state.focusedStream
      : watching.length > 0
        ? streamKey(watching[0].userId, watching[0].source)
        : null,
  };
}

function shareFailure(failure: unknown): string {
  if (failure instanceof Error && failure.name === "ScreenShareError") {
    return failure.message;
  }
  if (failure instanceof api.ApiError && failure.status === 403) {
    return "Vous n'avez pas la permission de diffuser de la vidéo dans ce salon (permission « Partager son écran »)";
  }
  if (failure instanceof DOMException && failure.name === "NotAllowedError") {
    return "Capture refusée par le navigateur";
  }
  return describe(failure);
}

export async function refreshStreamPermission(): Promise<void> {
  const { channelId, guildId } = get(app).voice;
  if (channelId === null) {
    return;
  }
  if (guildId === null) {
    app.update((state) =>
      state.voice.channelId === channelId
        ? { ...state, voice: { ...state.voice, canStream: true } }
        : state,
    );
    return;
  }
  try {
    const access = await api.channelPermissions(channelId);
    app.update((state) =>
      state.voice.channelId === channelId
        ? { ...state, voice: { ...state.voice, canStream: grants(access.permissions, STREAM) } }
        : state,
    );
  } catch {
    return;
  }
}

const SEAT_CHANGED =
  "Votre place dans le vocal a changé pendant le démarrage : la diffusion a été arrêtée. Vous pouvez recommencer.";

const CAPTURE_ENDED = "La capture s'est arrêtée pendant le démarrage. Vous pouvez recommencer.";

async function publishCapture(media: RtcModule, source: api.VideoSource, stream: MediaStream | null, profile: ShareProfile): Promise<void> {
  const connection = voiceConnection;
  const track = stream?.getVideoTracks()[0] ?? null;
  const sound = stream?.getAudioTracks()[0] ?? null;
  if (connection === null) {
    return;
  }
  if (stream === null || track !== null) {
    await media.publishVideo(connection, source, track, profile).catch(() => false);
  }
  if (source === "screen" && (stream === null || sound !== null)) {
    await media.publishScreenAudio(connection, sound).catch(() => false);
  }
}

const STREAM_ANSWER_MS = 20_000;
const STREAM_UNANSWERED = "Le serveur n'a pas répondu à temps : rien n'est diffusé, réessayez.";

function inTime<T>(asked: Promise<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => reject(new Error(STREAM_UNANSWERED)), STREAM_ANSWER_MS);
    void asked.then(resolve, reject).finally(() => clearTimeout(timer));
  });
}

export async function beginBroadcast(
  source: api.VideoSource,
  capture: (media: RtcModule) => Promise<MediaStream | null>,
  profile: ShareProfile,
  adopt: (stream: MediaStream) => void,
): Promise<boolean> {
  const media = rtc;
  const epoch = voiceEpoch;
  if (voiceConnection === null || media === null || !get(app).voice.connected) {
    shareFailureKind = null;
    noteBroadcastError("Rejoignez un salon vocal avant de diffuser");
    return false;
  }
  let stream: MediaStream;
  shareFailureKind = null;
  try {
    const captured = await capture(media);
    if (captured === null) {
      return false;
    }
    stream = captured;
  } catch (failure) {
    shareFailureKind = failure instanceof Error && "kind" in failure && typeof failure.kind === "string" ? failure.kind : null;
    noteBroadcastError(shareFailure(failure));
    return false;
  }
  const kept = (): boolean => epoch === voiceEpoch && stream.getVideoTracks()[0]?.readyState !== "ended";
  const flags = (live: boolean): api.VoiceStreamPatch => (source === "screen" ? { self_stream: live } : { self_video: live });
  let asked = false;
  opening.add(stream);
  try {
    if (kept()) {
      asked = true;
      await inTime(api.setVoiceStream(flags(true)));
    }
    if (kept()) {
      clearBroadcastError();
      await publishCapture(media, source, stream, profile);
    }
    if (kept()) {
      adopt(stream);
      return true;
    }
  } catch (failure) {
    media.stopStream(stream);
    noteBroadcastError(shareFailure(failure));
    if (asked && !(failure instanceof api.ApiError) && epoch === voiceEpoch && voiceTarget !== null) {
      void api.setVoiceStream(flags(false)).catch(() => undefined);
    }
    return false;
  } finally {
    opening.delete(stream);
  }
  media.stopStream(stream);
  if (voiceTarget !== null || shareFailures.holding()) {
    noteBroadcastError(epoch === voiceEpoch ? CAPTURE_ENDED : SEAT_CHANGED);
  }
  if (asked && voiceTarget !== null) {
    await publishCapture(media, source, null, profile);
    await api.setVoiceStream(flags(false)).catch(() => undefined);
  }
  return false;
}

let broadcastError: string | null = null;

export const shareFailures = new ShareFailureRoute();

function noteBroadcastError(text: string): void {
  if (shareFailures.route({ text, kind: shareFailureKind }) === "picker") {
    return;
  }
  broadcastError = text;
  app.update((state) => ({ ...state, error: text }));
}

function clearBroadcastError(): void {
  shareFailures.clear();
  const text = broadcastError;
  broadcastError = null;
  if (text !== null) {
    app.update((state) => (state.error === text ? { ...state, error: null } : state));
  }
}

export type ScreenShareOptions = {
  fps?: number;
  audio?: boolean;
  surface?: ShareSurface;
  remember?: boolean;
  onRetry?: () => void;
};

export function remembersShareChoice(options: ScreenShareOptions): boolean {
  return options.audio !== undefined && options.remember !== false;
}

let shareFailureKind: string | null = null;

const REFUSAL_TOAST_MS = 60_000;

let refusalToast: number | null = null;

function noteCameraRefusal(text: string | null): void {
  cameraRefusal.set(text);
  if (refusalToast !== null) {
    dismissToast(refusalToast);
  }
  refusalToast =
    text === null
      ? null
      : pushToast(
          {
            title: "Caméra coupée",
            body: text,
            tone: "warning",
            action: { label: "Réessayer", testid: "camera-refusal-retry", run: () => void startCamera() },
            other: { label: "Activer sans arrière-plan", testid: "camera-refusal-bare", run: () => void startCamera(true) },
          },
          REFUSAL_TOAST_MS,
        );
}

async function decorateCamera(media: RtcModule, raw: MediaStream, bare: boolean): Promise<MediaStream | null> {
  const { audio } = get(app);
  if (bare || audio.cameraEffect === "none") {
    return raw;
  }
  let shown: MediaStream | null = null;
  const lost = (): void => {
    noteCameraRefusal(EFFECT_LOST);
    shown?.getVideoTracks()[0]?.dispatchEvent(new Event("ended"));
    media.stopStream(shown);
  };
  try {
    shown = await (await import("./cameraEffects")).decorate(raw, audio, lost);
    return shown;
  } catch {
    media.stopStream(raw);
    noteCameraRefusal(EFFECT_REFUSED);
    return null;
  }
}

export async function endScreenShare(notify: boolean): Promise<void> {
  const stream = screenCapture;
  setScreenCapture(null);
  const share = nativeShare;
  setNativeShare(null);
  previewStop?.();
  setPreviewStop(null);
  const wasSharing = get(app).screenSharing;
  app.update((state) => ({
    ...state,
    screenSharing: false,
    screenAudio: false,
    shareAudioNotice: null,
    localVideo: { ...state.localVideo, screen: null },
  }));
  if (voiceConnection !== null && rtc !== null) {
    await rtc.publishScreenAudio(voiceConnection, null).catch(() => false);
    await rtc.publishVideo(voiceConnection, "screen", null, get(app).shareProfile).catch(() => false);
  }
  rtc?.stopStream(stream);
  if (share !== null) {
    await share.stop();
  }
  if (notify && wasSharing && get(app).voice.connected) {
    await api.setVoiceStream({ self_stream: false }).catch(() => undefined);
  }
}

export async function startCamera(bare = false): Promise<boolean> {
  if (get(app).cameraOn) {
    return true;
  }
  const cameraId = get(app).audio.cameraId;
  noteCameraRefusal(null);
  cameraStart ??= beginBroadcast(
    "camera",
    (media) => media.captureCamera(cameraId).then((raw) => decorateCamera(media, raw, bare)),
    "720p30",
    adoptCamera,
  ).finally(() => {
    cameraStart = null;
  });
  return cameraStart;
}

export async function restartCamera(): Promise<boolean> {
  await cameraStart;
  if (!get(app).cameraOn) {
    return true;
  }
  await endCamera(false);
  const started = await startCamera();
  if (!started) {
    await api.setVoiceStream({ self_video: false }).catch(() => undefined);
  }
  return started;
}

function adoptCamera(stream: MediaStream): void {
  setCameraCapture(stream);
  for (const track of stream.getVideoTracks()) {
    track.addEventListener("ended", () => void endCamera(true), { once: true });
  }
  app.update((state) => ({
    ...state,
    cameraOn: true,
    localVideo: { ...state.localVideo, camera: stream },
  }));
}

export async function endCamera(notify: boolean): Promise<void> {
  const stream = cameraCapture;
  setCameraCapture(null);
  const wasOn = get(app).cameraOn;
  app.update((state) => ({
    ...state,
    cameraOn: false,
    localVideo: { ...state.localVideo, camera: null },
  }));
  if (voiceConnection !== null && rtc !== null) {
    await rtc.publishVideo(voiceConnection, "camera", null, "720p30").catch(() => false);
  }
  rtc?.stopStream(stream);
  if (notify && wasOn && get(app).voice.connected) {
    await api.setVoiceStream({ self_video: false }).catch(() => undefined);
  }
}

export function watchStream(userId: Id, source: api.VideoSource): boolean {
  const connection = voiceConnection;
  const media = rtc;
  if (connection === null || media === null) {
    return false;
  }
  const current = get(app);
  if (source === "camera" && inLocalSet(current, "videoBlocked", userId)) {
    return false;
  }
  const existing = current.watching.find((entry) => entry.userId === userId && entry.source === source);
  const evicted = evictedForWatch(
    current.watching.map((entry) => streamKey(entry.userId, entry.source)),
    current.focusedStream,
    streamKey(userId, source),
  );
  const dropped = current.watching.find((entry) => streamKey(entry.userId, entry.source) === evicted);
  if (dropped !== undefined) {
    forgetStream(dropped.userId, dropped.source);
  }
  const quality = existing?.quality ?? media.preferredQuality(current.user?.id ?? null);
  const stream = media.watchVideo(connection, userId, source, quality);
  if (stream === null) {
    app.update((state) => ({
      ...state,
      error: "Aucun chemin vidéo vers ce participant : ni le relais SFU ni le relais du serveur ne sont utilisables",
    }));
    return false;
  }
  const key = streamKey(userId, source);
  app.update((state) => ({
    ...state,
    watching: [
      ...state.watching.filter((entry) => streamKey(entry.userId, entry.source) !== key),
      { userId, source, quality, stream, held: false },
    ],
    focusedStream: key,
  }));
  if (source === "screen" && existing === undefined) {
    playFx("stream.watch_start");
  }
  return true;
}

function forgetStream(userId: Id, source: api.VideoSource): boolean {
  const watched = get(app).watching.some((entry) => entry.userId === userId && entry.source === source);
  endHold(streamKey(userId, source));
  if (voiceConnection !== null && rtc !== null) {
    rtc.unwatchVideo(voiceConnection, userId, source);
  }
  app.update((state) =>
    forgetWatched(
      state,
      state.watching.filter((entry) => entry.userId === userId && entry.source === source),
    ),
  );
  return watched;
}

export function stopWatching(userId: Id, source: api.VideoSource): void {
  if (forgetStream(userId, source) && source === "screen") {
    playFx("stream.watch_stop");
  }
}

export function focusStream(userId: Id, source: api.VideoSource): void {
  app.update((state) => ({ ...state, focusedStream: streamKey(userId, source) }));
}
