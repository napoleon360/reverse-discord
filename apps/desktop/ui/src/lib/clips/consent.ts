import type { Id } from "../api";
import type { AppState } from "../store";

export type ShareRefusal = "browser" | "screen" | "program" | "sound";

export type OwnShare = { refusal: ShareRefusal | null };

export type Seat = { streaming: boolean; voice: boolean; share: boolean };

export type ClipView = {
  selfId: Id | null;
  channelId: Id | null;
  live: boolean;
  seats: ReadonlyMap<Id, Seat>;
  share: OwnShare | null;
  screens: readonly Id[];
};

type NativeFacts = {
  stream: object;
  source: { kind: string };
  ticket: { isolated: boolean; audio: { mode: string } | null };
} | null;

export const SHARE_REFUSALS: Readonly<Record<ShareRefusal, string>> = {
  browser:
    "Aucun clip de ce partage : un navigateur ne dit pas à rcord ce que montre l'onglet ou la fenêtre partagée, qui peut afficher la caméra ou le partage de quelqu'un d'autre. Pour avoir un clip, partagez la fenêtre d'un jeu ou d'un logiciel depuis rcord pour Windows.",
  screen:
    "Aucun clip de ce partage : l'écran entier peut montrer la caméra ou le partage de quelqu'un d'autre. Pour avoir un clip, partagez seulement la fenêtre de votre jeu ou de votre logiciel.",
  program:
    "Aucun clip de ce partage : ce programme peut afficher des pages web ou une copie de l'écran, donc rcord, ou bien rcord n'a pas pu le vérifier. Pour avoir un clip, partagez la fenêtre d'un jeu ou d'un autre logiciel.",
  sound:
    "Aucun clip de ce partage : son son n'a pas pu être séparé de celui de l'appel. Pour avoir un clip, partagez de nouveau cette fenêtre sans le son.",
};

export function describeShare(screen: MediaStream | null, native: NativeFacts): OwnShare | null {
  if (screen === null || screen.getVideoTracks()[0]?.readyState !== "live") {
    return null;
  }
  if (native === null) {
    return { refusal: "browser" };
  }
  if (native.source.kind === "screen") {
    return { refusal: "screen" };
  }
  if (native.stream !== screen || native.source.kind !== "window" || native.ticket.isolated !== true) {
    return { refusal: "program" };
  }
  const silent = native.ticket.audio === null && screen.getAudioTracks().length === 0;
  return { refusal: silent || native.ticket.audio?.mode === "application" ? null : "sound" };
}

export function clipView(state: AppState, share: OwnShare | null): ClipView {
  const { voice } = state;
  const channelId = voice.channelId;
  const selfId = state.user?.id ?? null;
  if (selfId === null || channelId === null || (!voice.connected && voice.suspended !== true)) {
    return { selfId, channelId: null, live: false, seats: new Map(), share: null, screens: [] };
  }
  const seats = new Map<Id, Seat>();
  for (const [userId, presence] of Object.entries(state.voiceStates)) {
    if (presence.channelId === channelId) {
      seats.set(userId, {
        streaming: presence.streaming,
        voice: presence.allowReplay === true,
        share: presence.allowClips === true,
      });
    }
  }
  return {
    selfId,
    channelId,
    live: voice.connected && voice.suspended !== true && state.gatewayStatus === "online" && seats.has(selfId),
    seats,
    share: state.screenSharing ? share : null,
    screens: state.watching
      .filter((entry) => entry.source === "screen" && !entry.held && entry.stream !== null)
      .map((entry) => entry.userId),
  };
}

function known(view: ClipView, channelId: Id | null): boolean {
  return view.live && view.channelId !== null && view.channelId === channelId;
}

export function keepsPicture(view: ClipView, owner: Id, channelId: Id | null): boolean {
  if (view.selfId === null || owner === view.selfId) {
    return view.selfId !== null;
  }
  const seat = view.seats.get(owner);
  return known(view, channelId) && seat?.streaming === true && seat.share;
}

export function keepsVoice(view: ClipView, owner: Id, channelId: Id | null): boolean {
  if (view.selfId === null || !known(view, channelId)) {
    return view.selfId !== null && owner === view.selfId;
  }
  return view.seats.get(owner)?.voice === true && view.seats.get(view.selfId)?.voice === true;
}

export function capturesPicture(view: ClipView, owner: Id): boolean {
  if (!view.live || view.seats.get(owner)?.streaming !== true) {
    return false;
  }
  if (owner === view.selfId) {
    return view.share !== null && view.share.refusal === null;
  }
  return view.screens.includes(owner) && keepsPicture(view, owner, view.channelId);
}

export function capturesVoice(view: ClipView, owner: Id): boolean {
  return view.live && keepsVoice(view, owner, view.channelId);
}
