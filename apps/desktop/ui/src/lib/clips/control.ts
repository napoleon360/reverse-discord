import { get } from "svelte/store";
import { loadActivity, onActivityPrefs } from "../activityPrefs";
import type { ClipPrefs } from "../activityPrefs";
import * as api from "../api";
import type { Id } from "../api";
import { clipCards, clipEditor, clipStatus, previewedStream } from "../clipState";
import type { ClipStatus } from "../clipState";
import type { HeardMedia } from "../handover";
import { app, nativeShare } from "../store";
import type { AppState } from "../store";
import { pushToast } from "../toasts";
import { heardVoices, watchedScreen } from "../webrtc";
import type { VoiceConnection } from "../webrtc";
import { clipsSupported } from "./codec";
import {
  capturesPicture,
  capturesSound,
  capturesVoice,
  clipView,
  describeShare,
  mayShowSomebodyElse,
  mixedStanding,
  offersOwnShare,
  soundWitnesses,
} from "./consent";
import type { ClipView, Surface } from "./consent";
import { DraftShelf, exportable, reviewDraft } from "./drafts";
import type { ClipDraft, ClipVoice } from "./drafts";
import { audible } from "./mix";
import { MOMENT_TAIL_MS, MOMENT_TEXTS, MomentDetector, loudness } from "./moments";
import type { MomentKind } from "./moments";
import { PictureRecorder } from "./picture";
import { SoundRecorder } from "./sound";
import { CLIP_MIN_MS } from "./timeline";

type Session = {
  owner: Id;
  own: boolean;
  channelId: Id;
  stream: MediaStream;
  surface: Surface | null;
  seconds: number;
  since: number;
  picture: PictureRecorder;
  sound: SoundRecorder | null;
  witnesses: Set<Id>;
  soundLeftOut: boolean;
};

export type SaveOutcome = { ok: true; id: number } | { ok: false; reason: string };

export const EXPOSURE_MARGIN_MS = 2_000;
const RESYNC_MS = 1_000;
const CONFIRM_GRACE_MS = 400;
const RETRY_FLOOR_MS = 500;
const RETRY_MAX_MS = 30_000;
const EMPTY = "Le tampon de clips est encore vide : réessayez dans quelques secondes.";
const NOTHING =
  "Aucun tampon de clips ne tourne : partagez votre écran, ou regardez un partage dont l'auteur autorise les clips.";
const DISABLED = "Les clips sont désactivés : activez-les dans Paramètres → Clips et Replay.";

let prefs: ClipPrefs = loadActivity().clips;
let connection: VoiceConnection | null = null;
let account: Id | null = null;
let session: Session | null = null;
let detector: MomentDetector | null = null;
let supported: boolean | null = null;
let exposedAt = -Infinity;
let asking = false;
let quietUntil = 0;
let failures = 0;
let recheck: ReturnType<typeof setTimeout> | null = null;
let heartbeat: ReturnType<typeof setInterval> | null = null;
let tail: ReturnType<typeof setTimeout> | null = null;

export const shelf = new DraftShelf((drafts) => {
  clipCards.set(
    drafts.map((draft) => ({
      id: draft.id,
      takenAt: draft.takenAt,
      owner: draft.owner,
      own: draft.own,
      duration: draft.duration,
      moment: draft.moment,
      voices: draft.voices.map((voice) => voice.userId),
      sound: draft.sound !== null,
    })),
  );
});

onActivityPrefs((next) => {
  const before = prefs;
  prefs = next.clips;
  if (before.auto.sensitivity !== prefs.auto.sensitivity || before.auto.pause !== prefs.auto.pause || !prefs.auto.enabled) {
    detector = null;
  }
  if (session !== null && (before.quality !== prefs.quality || before.duration !== prefs.duration)) {
    stop();
  }
  syncClips(connection, get(app));
});

export function currentView(): ClipView {
  const state = get(app);
  return clipView(state, describeShare(state.localVideo.screen, nativeShare), showsSomebodyElse());
}

function showsSomebodyElse(): boolean {
  const opened = get(clipEditor);
  return get(previewedStream) !== null || (opened !== null && shelf.find(opened)?.own === false);
}

function clean(view: ClipView, now: number): boolean {
  if (mayShowSomebodyElse(view)) {
    exposedAt = now;
  }
  return now - exposedAt >= EXPOSURE_MARGIN_MS;
}

function liveConnection(): VoiceConnection | null {
  return connection !== null && !connection.closed ? connection : null;
}

function pictureOfOwner(owner: Id, own: boolean): HeardMedia | null {
  if (own) {
    const stream = get(app).localVideo.screen;
    return stream === null ? null : { stream, settled: true };
  }
  const linked = liveConnection();
  return linked === null ? null : watchedScreen(linked, owner).video;
}

function soundOfOwner(owner: Id, own: boolean): HeardMedia | null {
  if (own) {
    const stream = get(app).localVideo.screen;
    return stream === null || stream.getAudioTracks().length === 0 ? null : { stream, settled: true };
  }
  const linked = liveConnection();
  return linked === null ? null : watchedScreen(linked, owner).sound;
}

function pictureAllowed(running: Session): boolean {
  const view = currentView();
  const media = pictureOfOwner(running.owner, running.own);
  return (
    session === running &&
    view.channelId === running.channelId &&
    sameSurface(running, view) &&
    capturesPicture(view, running.owner) &&
    media !== null &&
    media.settled &&
    media.stream === running.stream &&
    (!running.own || clean(view, performance.now()))
  );
}

function sameSurface(running: Session, view: ClipView): boolean {
  return !running.own || view.share?.surface === running.surface;
}

function hushed(state: AppState): Set<Id> {
  const quiet = new Set(state.whisper.from);
  if (state.whisper.targets.length > 0 && state.user !== null) {
    quiet.add(state.user.id);
  }
  return quiet;
}

function voiceSource(running: Session, userId: Id): MediaStream | null {
  const linked = liveConnection();
  const view = currentView();
  if (session !== running || linked === null || !prefs.includeVoice || view.channelId !== running.channelId) {
    return null;
  }
  const media = heardVoices(linked).get(userId);
  const open = capturesVoice(view, userId) && !hushed(get(app)).has(userId);
  return open && media !== undefined && media.settled ? media.stream : null;
}

function soundSource(running: Session): MediaStream | null {
  const view = currentView();
  if (session !== running || view.channelId !== running.channelId || !sameSurface(running, view) || !capturesSound(view, running.owner)) {
    return null;
  }
  const media = soundOfOwner(running.owner, running.own);
  if (media === null || !media.settled) {
    return null;
  }
  for (const witness of soundWitnesses(view, running.owner)) {
    running.witnesses.add(witness);
  }
  return media.stream;
}

function heard(running: Session, userId: Id, samples: Float32Array): void {
  if (session !== running || !prefs.auto.enabled) {
    return;
  }
  detector ??= new MomentDetector(prefs.auto.sensitivity, prefs.auto.pause);
  const moment = detector.hear(userId, performance.now(), loudness(samples));
  if (moment === null || tail !== null) {
    return;
  }
  tail = setTimeout(() => {
    tail = null;
    if (session !== running) {
      return;
    }
    const saved = saveClip(moment.kind);
    if (saved.ok) {
      announce("Moment fort capturé — Éditer ?", MOMENT_TEXTS[moment.kind], saved.id);
    }
  }, MOMENT_TAIL_MS);
}

function announce(title: string, body: string, id: number): void {
  pushToast({
    title,
    body: `${body} Rien n'a quitté cet appareil.`,
    tone: "event",
    action: { label: "Éditer", testid: "clip-toast-edit", run: () => clipEditor.set(id) },
  });
}

function stop(): void {
  const running = session;
  session = null;
  if (running !== null) {
    running.picture.close();
    running.sound?.close();
    running.witnesses.clear();
  }
  if (tail !== null) {
    clearTimeout(tail);
    tail = null;
  }
  detector = null;
}

function publish(status: ClipStatus | null): void {
  clipStatus.update((current) => (JSON.stringify(current) === JSON.stringify(status) ? current : status));
}

function later(delay: number): void {
  if (recheck !== null) {
    clearTimeout(recheck);
  }
  recheck = setTimeout(() => {
    recheck = null;
    syncClips(connection, get(app));
  }, delay);
}

for (const shown of [previewedStream, clipEditor]) {
  shown.subscribe(() => {
    if (account !== null) {
      syncClips(connection, get(app));
    }
  });
}

function askServer(allowed: boolean): void {
  if (asking) {
    return;
  }
  const wait = quietUntil - performance.now();
  if (wait > 0) {
    later(wait);
    return;
  }
  asking = true;
  void api
    .setVoiceStream({ allow_stream_clips: allowed })
    .then(
      () => {
        failures = 0;
        quietUntil = performance.now() + CONFIRM_GRACE_MS;
      },
      () => {
        failures += 1;
        quietUntil = performance.now() + Math.min(RETRY_MAX_MS, RETRY_FLOOR_MS * 2 ** failures);
      },
    )
    .finally(() => {
      asking = false;
      later(Math.max(0, quietUntil - performance.now()));
    });
}

function settleConsent(view: ClipView, spotless: boolean): void {
  if (!view.live || view.selfId === null) {
    failures = 0;
    quietUntil = 0;
    return;
  }
  const wanted = offersOwnShare(view, prefs.allowMine) && (view.share === null || view.share.surface !== "open" || spotless);
  if (view.seats.get(view.selfId)?.share !== wanted) {
    askServer(wanted);
  }
}

function chooseOwner(view: ClipView, state: AppState): { owner: Id; own: boolean } | null {
  if (!prefs.enabled || !view.live || view.selfId === null) {
    return null;
  }
  if (view.share !== null && view.seats.get(view.selfId)?.streaming === true) {
    return { owner: view.selfId, own: true };
  }
  const allowed = view.screens.filter((userId) => capturesPicture(view, userId));
  const focused = allowed.find((userId) => state.focusedStream?.includes(userId) === true);
  const owner = focused ?? allowed[0];
  return owner === undefined ? null : { owner, own: false };
}

function open(owner: Id, own: boolean, channelId: Id, media: HeardMedia): void {
  const track = media.stream.getVideoTracks()[0];
  if (track === undefined || track.readyState !== "live") {
    return;
  }
  const seconds = prefs.duration;
  let running: Session | null = null;
  const picture = new PictureRecorder(media.stream, track, seconds, prefs.quality, !own, () => running !== null && pictureAllowed(running));
  running = {
    owner,
    own,
    channelId,
    stream: media.stream,
    surface: own ? (currentView().share?.surface ?? null) : null,
    seconds,
    since: Date.now(),
    picture,
    sound: null,
    witnesses: new Set(),
    soundLeftOut: false,
  };
  const started = running;
  session = started;
  void SoundRecorder.open(seconds, {
    voice: (userId) => voiceSource(started, userId),
    sound: () => soundSource(started),
    heard: (userId, samples) => heard(started, userId, samples),
  }).then(
    (opened) => {
      if (session !== started) {
        opened.close();
        return;
      }
      started.sound = opened;
      syncClips(connection, get(app));
    },
    () => undefined,
  );
}

function feed(running: Session, view: ClipView): void {
  const recorder = running.sound;
  if (recorder === null) {
    return;
  }
  for (const userId of recorder.heldVoices()) {
    if (!prefs.includeVoice || !capturesVoice(view, userId)) {
      recorder.forgetVoice(userId);
      detector?.forget(userId);
    }
  }
  if (recorder.holdsSound() && mixedStanding(view, running.witnesses, running.channelId) === "refused") {
    recorder.forgetSound();
    running.witnesses.clear();
  }
  const linked = liveConnection();
  const voices = new Map<Id, HeardMedia>();
  if (linked !== null && prefs.includeVoice) {
    for (const [userId, media] of heardVoices(linked)) {
      if (capturesVoice(view, userId)) {
        voices.set(userId, media);
      }
    }
  }
  const sound = soundOfOwner(running.owner, running.own);
  const audibleSound = sound !== null && capturesSound(view, running.owner);
  running.soundLeftOut = sound !== null && !audibleSound;
  recorder.sync(voices, audibleSound ? sound : null);
}

export function syncClips(linked: VoiceConnection | null, state: AppState): void {
  connection = linked;
  const selfId = state.user?.id ?? null;
  if (selfId !== account) {
    stop();
    shelf.clear();
    clipEditor.set(null);
    account = selfId;
  }
  const view = currentView();
  const now = performance.now();
  const spotless = clean(view, now);
  shelf.review(view);
  settleConsent(view, spotless);
  const chosen = chooseOwner(view, state);
  const media = chosen === null ? null : pictureOfOwner(chosen.owner, chosen.own);
  if (
    session !== null &&
    (chosen === null ||
      media === null ||
      session.owner !== chosen.owner ||
      session.channelId !== view.channelId ||
      session.stream !== media.stream ||
      !sameSurface(session, view) ||
      session.picture.failed)
  ) {
    stop();
  }
  keepWatch(view.live && (prefs.enabled || prefs.allowMine));
  if (!prefs.enabled || view.channelId === null || selfId === null) {
    publish(null);
    return;
  }
  if (supported === null) {
    void clipsSupported().then((able) => {
      supported = able;
      syncClips(connection, get(app));
    });
    return;
  }
  if (session === null && supported && chosen !== null && media !== null && media.settled && view.channelId !== null) {
    open(chosen.owner, chosen.own, view.channelId, media);
  }
  const running = session;
  if (running !== null) {
    feed(running, view);
  }
  publish({
    phase: supported === false ? "unsupported" : running === null ? (chosen === null ? "idle" : "waiting") : "recording",
    owner: running?.owner ?? null,
    own: running?.own ?? false,
    seconds: prefs.duration,
    since: running?.since ?? 0,
    voices: running?.sound?.heldVoices().sort() ?? [],
    sound: running?.sound?.holdsSound() ?? false,
    soundLeftOut: running?.soundLeftOut ?? false,
    pause: running !== null && running.own && !spotless ? "others" : null,
  });
}

function keepWatch(needed: boolean): void {
  if (needed && heartbeat === null) {
    heartbeat = setInterval(() => syncClips(connection, get(app)), RESYNC_MS);
  } else if (!needed && heartbeat !== null) {
    clearInterval(heartbeat);
    heartbeat = null;
  }
}

function takeVoices(running: Session, view: ClipView, from: number, duration: number): ClipVoice[] {
  const recorder = running.sound;
  if (recorder === null || !prefs.includeVoice) {
    return [];
  }
  return recorder
    .heldVoices()
    .filter((userId) => capturesVoice(view, userId))
    .map((userId) => ({ userId, pcm: recorder.cutVoice(userId, from, duration) }))
    .filter((voice) => audible(voice.pcm));
}

function takeSound(running: Session, view: ClipView, from: number, duration: number): ClipDraft["sound"] {
  const recorder = running.sound;
  if (recorder === null || !recorder.holdsSound() || mixedStanding(view, running.witnesses, running.channelId) !== "allowed") {
    return null;
  }
  const pcm = recorder.cutSound(from, duration);
  return audible(pcm.left) || audible(pcm.right) ? { pcm, witnesses: [...running.witnesses] } : null;
}

export function saveClip(moment: MomentKind | null = null): SaveOutcome {
  if (!prefs.enabled) {
    return { ok: false, reason: DISABLED };
  }
  const running = session;
  const view = currentView();
  if (running === null || !view.live || view.channelId !== running.channelId || !sameSurface(running, view)) {
    return { ok: false, reason: NOTHING };
  }
  if (!running.own && !capturesPicture(view, running.owner)) {
    return { ok: false, reason: NOTHING };
  }
  const now = performance.now();
  const video = running.picture.cut(now - running.seconds * 1_000);
  const from = video[0]?.at ?? now;
  const shape = running.picture.shape;
  const duration = now - from;
  if (shape === null || video.length === 0 || duration < CLIP_MIN_MS) {
    return { ok: false, reason: EMPTY };
  }
  const draft = shelf.add({
    takenAt: Date.now(),
    channelId: running.channelId,
    owner: running.owner,
    own: running.own,
    width: shape.width,
    height: shape.height,
    fps: shape.fps,
    bitrate: shape.bitrate,
    duration,
    video: video.map((chunk) => ({ ...chunk, at: chunk.at - from })),
    voices: takeVoices(running, view, from, duration),
    sound: takeSound(running, view, from, duration),
    moment,
  });
  return { ok: true, id: draft.id };
}

export function captureClip(): SaveOutcome {
  const saved = saveClip();
  if (saved.ok) {
    announce("Clip capturé — Éditer ?", "Il reste dans vos clips récents jusqu'à la fin de la session.", saved.id);
  } else {
    pushToast({ title: "Aucun clip enregistré", body: saved.reason, tone: "warning", action: null });
  }
  return saved;
}

export function permitFor(id: number, used: readonly Id[], withSound: boolean): string | null {
  const draft = shelf.find(id);
  if (draft === null) {
    return "Ce clip n'existe plus : son auteur a retiré son accord, a quitté le vocal, ou vous l'avez supprimé.";
  }
  const review = reviewDraft(draft, currentView());
  if (review.picture === "refused" || used.some((userId) => review.voices.get(userId) !== "allowed" && review.voices.get(userId) !== "waiting")) {
    return "Un accord vient d'être retiré : le clip a été mis à jour, vérifiez-le puis recommencez.";
  }
  if (withSound && review.sound !== "allowed" && review.sound !== "waiting") {
    return "Un accord vient d'être retiré : le son du partage n'est plus dans ce clip. Vérifiez-le puis recommencez.";
  }
  if (!exportable(review)) {
    return "Connexion au vocal interrompue : les accords seront vérifiés à son retour, puis vous pourrez exporter ce clip.";
  }
  return null;
}
