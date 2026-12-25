import { get } from "svelte/store";
import { askAgreements } from "./agreements";
import * as api from "./api";
import type { Id } from "./api";
import { begin, discard, dmPlace, post, refusalOf } from "./delivery";
import type { Place } from "./delivery";
import type { HeardMedia } from "./handover";
import { app } from "./store";
import type { AppState } from "./store";
import { pushToast } from "./toasts";
import { replayPrefs } from "./voiceExtras";
import { replayWanted } from "./replayPrefs";
import { REPLAY_SAMPLE_RATE, ReplayBuffer, encodeWav, replayFileName } from "./voiceReplay";
import { directVoices } from "./webrtc";
import type { VoiceConnection } from "./webrtc";

export type ReplayTarget = "download" | "share";

const REFUSALS: Readonly<Record<ReplayTarget, string>> = {
  download:
    "Le serveur n'a pas confirmé que les personnes entendues sont toujours d'accord : le replay n'a pas été enregistré. Réessayez dans un instant.",
  share:
    "Le serveur n'a pas confirmé que les personnes entendues sont toujours d'accord : le replay n'a pas été partagé. Réessayez dans un instant.",
};

export class ReplayRefused extends Error {
  constructor(target: ReplayTarget, reason: string = REFUSALS[target]) {
    super(reason);
    this.name = "ReplayRefused";
  }
}

export type ReplayOutcome = { fileName: string; seconds: number; sources: number; sharedIn: Id | null };

type Tap = { stream: MediaStream; source: MediaStreamAudioSourceNode; node: AudioWorkletNode };

type Owners = (userId: Id) => MediaStream | undefined;

type Watch = { kept: boolean; stop: () => void };

const WORKLET_NAME = "rcord-replay-tap";
const RESYNC_MS = 1000;
const CONFIRM_GRACE_MS = 400;
const RETRY_FLOOR_MS = 500;
const RETRY_MAX_MS = 30_000;
const WITHDRAWAL_RETRY_MS = 1_000;
const SHARE_TEXT = "Replay vocal des 30 dernières secondes";

class Recorder {
  readonly buffer: ReplayBuffer;
  private readonly context: AudioContext;
  private readonly sink: GainNode;
  private readonly taps = new Map<Id, Tap>();
  private owners: Owners = () => undefined;
  private hushed = new Set<Id>();
  private closed = false;

  private constructor(context: AudioContext, sink: GainNode) {
    this.context = context;
    this.sink = sink;
    this.buffer = new ReplayBuffer(context.sampleRate);
  }

  static async open(): Promise<Recorder> {
    const context = new AudioContext({ sampleRate: REPLAY_SAMPLE_RATE, latencyHint: "playback" });
    try {
      await context.audioWorklet.addModule(new URL("./replay-worklet.js?no-inline", import.meta.url));
    } catch (failure) {
      void context.close().catch(() => undefined);
      throw failure;
    }
    const sink = context.createGain();
    sink.gain.value = 0;
    sink.connect(context.destination);
    void context.resume().catch(() => undefined);
    return new Recorder(context, sink);
  }

  sync(wanted: Map<Id, HeardMedia>, owners: Owners, hushed: Set<Id>): void {
    if (this.closed) {
      return;
    }
    this.owners = owners;
    this.hushed = hushed;
    for (const [userId, tap] of [...this.taps]) {
      const next = wanted.get(userId);
      if (next === undefined) {
        this.drop(userId);
      } else if (next.stream !== tap.stream || !next.settled) {
        this.untap(userId);
      }
    }
    for (const [userId, media] of wanted) {
      if (media.settled && !this.taps.has(userId)) {
        this.tap(userId, media.stream);
      }
    }
    void this.context.resume().catch(() => undefined);
  }

  private tap(userId: Id, stream: MediaStream): void {
    const source = this.context.createMediaStreamSource(stream);
    const node = new AudioWorkletNode(this.context, WORKLET_NAME, {
      numberOfInputs: 1,
      numberOfOutputs: 1,
      outputChannelCount: [1],
    });
    const epoch = this.buffer.epoch(userId);
    node.port.onmessage = (event: MessageEvent<{ frame: number; samples: Float32Array }>) => {
      if (this.hushed.has(userId) || this.owners(userId) !== stream) {
        return;
      }
      this.buffer.write(userId, epoch, event.data.frame, event.data.samples);
    };
    source.connect(node);
    node.connect(this.sink);
    this.taps.set(userId, { stream, source, node });
  }

  private untap(userId: Id): void {
    const tap = this.taps.get(userId);
    if (tap !== undefined) {
      tap.node.port.onmessage = null;
      tap.source.disconnect();
      tap.node.disconnect();
      this.taps.delete(userId);
    }
  }

  drop(userId: Id): void {
    this.untap(userId);
    this.buffer.purge(userId);
  }

  close(): void {
    if (this.closed) {
      return;
    }
    this.closed = true;
    for (const userId of [...this.taps.keys()]) {
      this.drop(userId);
    }
    this.buffer.clear();
    this.sink.disconnect();
    void this.context.close().catch(() => undefined);
  }
}

let recorder: Recorder | null = null;
let opening: Promise<Recorder | null> | null = null;
let asking = false;
let askedAt = -Infinity;
let quietUntil = 0;
let failures = 0;
let recheck: ReturnType<typeof setTimeout> | null = null;
let resync: ReturnType<typeof setInterval> | null = null;
let lastConnection: VoiceConnection | null = null;

function consenting(state: AppState, channelId: Id, selfId: Id): Set<Id> {
  const allowed = new Set<Id>();
  for (const [userId, presence] of Object.entries(state.voiceStates)) {
    if (presence.channelId === channelId && presence.allowReplay === true) {
      allowed.add(userId);
    }
  }
  allowed.add(selfId);
  return allowed;
}

function stopRecording(): void {
  if (resync !== null) {
    clearInterval(resync);
    resync = null;
  }
  recorder?.close();
  recorder = null;
  opening = null;
}

function later(delay: number): void {
  if (recheck !== null) {
    clearTimeout(recheck);
  }
  recheck = setTimeout(() => {
    recheck = null;
    syncReplay(lastConnection, get(app));
  }, delay);
}

function askServer(allowed: boolean): void {
  if (asking) {
    return;
  }
  const delay = (allowed ? quietUntil : Math.min(quietUntil, askedAt + WITHDRAWAL_RETRY_MS)) - performance.now();
  if (delay > 0) {
    later(delay);
    return;
  }
  asking = true;
  askedAt = performance.now();
  void api
    .setVoiceStream({ allow_voice_replay: allowed })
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
      later(Math.max(0, Math.min(quietUntil - performance.now(), WITHDRAWAL_RETRY_MS)));
    });
}

function hushedVoices(state: AppState, selfId: Id): Set<Id> {
  const hushed = new Set(state.whisper.from);
  if (state.whisper.targets.length > 0) {
    hushed.add(selfId);
  }
  return hushed;
}

function feed(connection: VoiceConnection, state: AppState, channelId: Id, selfId: Id): void {
  if (recorder === null) {
    return;
  }
  const allowed = consenting(state, channelId, selfId);
  const streams = new Map([...directVoices(connection)].filter(([userId]) => allowed.has(userId)));
  const owners: Owners = (userId) => {
    const media = allowed.has(userId) ? directVoices(connection).get(userId) : undefined;
    return media?.settled === true ? media.stream : undefined;
  };
  recorder.sync(streams, owners, hushedVoices(state, selfId));
}

export function syncReplay(connection: VoiceConnection | null, state: AppState): void {
  lastConnection = connection;
  const selfId = state.user?.id ?? null;
  const voice = state.voice;
  const channelId = voice.connected ? voice.channelId : null;
  if (channelId === null || selfId === null) {
    failures = 0;
    quietUntil = 0;
    stopRecording();
    return;
  }
  const wanted = replayWanted(get(replayPrefs), channelId);
  const own = state.voiceStates[selfId];
  const granted = own?.channelId === channelId && own.allowReplay === true;
  if (wanted !== granted) {
    askServer(wanted);
  }
  const live = wanted && granted && connection !== null && state.gatewayStatus === "online";
  if (!live || connection === null) {
    stopRecording();
    return;
  }
  if (recorder !== null) {
    feed(connection, state, channelId, selfId);
    return;
  }
  if (opening !== null) {
    return;
  }
  const attempt: Promise<Recorder | null> = Recorder.open().then(
    (opened) => {
      if (opening !== attempt) {
        opened.close();
        return null;
      }
      recorder = opened;
      resync ??= setInterval(() => {
        if (lastConnection !== null) {
          syncReplay(lastConnection, get(app));
        }
      }, RESYNC_MS);
      syncReplay(lastConnection, get(app));
      return opened;
    },
    () => {
      if (opening === attempt) {
        opening = null;
      }
      return null;
    },
  );
  opening = attempt;
}

function linkedChannel(state: AppState): Place | null {
  const { voice } = state;
  if (!voice.connected || voice.channelId === null) {
    return null;
  }
  if (voice.guildId === null) {
    return dmPlace(voice.channelId);
  }
  const texts = state.channels
    .filter((channel) => channel.guild_id === voice.guildId && channel.kind === "text")
    .sort((left, right) => left.position - right.position);
  const active = texts.find((channel) => channel.id === state.activeChannelId);
  const chosen = active ?? texts[0];
  return chosen === undefined ? null : { kind: "channel", id: chosen.id };
}

function download(file: File): void {
  const url = URL.createObjectURL(file);
  const anchor = document.createElement("a");
  anchor.href = url;
  anchor.download = file.name;
  anchor.rel = "noopener";
  document.body.appendChild(anchor);
  anchor.click();
  anchor.remove();
  setTimeout(() => URL.revokeObjectURL(url), 30_000);
}

function stillAgreed(sources: readonly Id[], spoken: Id | null): boolean {
  const { user, voice, voiceStates, gatewayStatus } = get(app);
  const channelId = voice.connected ? voice.channelId : null;
  return (
    user !== null &&
    channelId !== null &&
    channelId === spoken &&
    gatewayStatus === "online" &&
    [...sources, user.id].every((userId) => voiceStates[userId]?.channelId === channelId && voiceStates[userId]?.allowReplay === true)
  );
}

async function confirmed(sources: readonly Id[]): Promise<boolean> {
  const { user, voice } = get(app);
  if (sources.every((userId) => userId === user?.id)) {
    return true;
  }
  const answer = await askAgreements();
  return answer !== null && answer.channelId === voice.channelId && sources.every((userId) => answer.voices.has(userId));
}

function refused(failure: unknown): unknown {
  const reason = refusalOf(failure);
  return reason === null ? failure : new ReplayRefused("share", reason);
}

async function share(file: File, place: Place, watch: Watch, insist: () => Promise<void>): Promise<void> {
  const running = begin(place, file);
  watch.stop = running.abort;
  const attachmentId = await running.done.catch((failure: unknown) => {
    throw watch.kept ? refused(failure) : new ReplayRefused("share");
  });
  try {
    await insist();
    await post(place, SHARE_TEXT, attachmentId);
  } catch (failure) {
    const told = refused(failure);
    if (told instanceof ReplayRefused) {
      discard(place, attachmentId);
    }
    throw told;
  }
}

export async function saveReplay(target: ReplayTarget): Promise<ReplayOutcome | null> {
  if (recorder === null) {
    return null;
  }
  const mix = recorder.buffer.mix();
  if (mix.samples.length === 0) {
    return null;
  }
  const fileName = replayFileName(new Date());
  const file = new File([encodeWav(mix.samples, mix.sampleRate)], fileName, { type: "audio/wav" });
  const spoken = get(app).voice.channelId;
  const linked = target === "share" ? linkedChannel(get(app)) : null;
  if (target === "share" && linked === null) {
    return null;
  }
  const watch: Watch = { kept: true, stop: () => undefined };
  const unwatch = app.subscribe(() => {
    if (watch.kept && !stillAgreed(mix.sources, spoken)) {
      watch.kept = false;
      watch.stop();
    }
  });
  const insist = async (): Promise<void> => {
    if (!(await confirmed(mix.sources)) || !watch.kept) {
      throw new ReplayRefused(target);
    }
  };
  try {
    await insist();
    if (linked !== null) {
      await share(file, linked, watch, insist);
    } else {
      download(file);
    }
  } finally {
    unwatch();
  }
  return {
    fileName,
    seconds: mix.samples.length / mix.sampleRate,
    sources: mix.sources.length,
    sharedIn: linked?.id ?? null,
  };
}

export async function saveReplayNow(): Promise<void> {
  try {
    await saveReplay("download");
  } catch (failure) {
    const body = failure instanceof ReplayRefused ? failure.message : "Le replay n'a pas pu être enregistré.";
    pushToast({ title: "Aucun replay enregistré", body, tone: "warning", action: null });
  }
}
