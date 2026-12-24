import type { Id } from "../api";
import { anotherSite } from "../ownTab";
import type { AppState } from "../store";

export type Surface = "tab" | "window" | "open";

export type OwnShare = { surface: Surface; soundApart: boolean };

export type Seat = { streaming: boolean; voice: boolean; share: boolean };

export type ClipView = {
  selfId: Id | null;
  channelId: Id | null;
  live: boolean;
  seats: ReadonlyMap<Id, Seat>;
  share: OwnShare | null;
  screens: readonly Id[];
  cameras: readonly Id[];
  glimpse: boolean;
};

export type Standing = "allowed" | "waiting" | "refused";

export const NOWHERE: ClipView = {
  selfId: null,
  channelId: null,
  live: false,
  seats: new Map(),
  share: null,
  screens: [],
  cameras: [],
  glimpse: false,
};

type ShareFacts = { source: { kind: string }; ticket: { audio: { mode: string } | null } } | null;

export function describeShare(screen: MediaStream | null, native: ShareFacts): OwnShare | null {
  const track = screen?.getVideoTracks()[0];
  if (track === undefined || track.readyState !== "live") {
    return null;
  }
  if (native !== null) {
    const mode = native.ticket.audio?.mode ?? null;
    return {
      surface: native.source.kind === "window" ? "window" : "open",
      soundApart: mode === "application" || mode === "system_without_rcord",
    };
  }
  const tab = (track.getSettings() as { displaySurface?: unknown }).displaySurface === "browser" && anotherSite(track);
  return { surface: tab ? "tab" : "open", soundApart: tab };
}

export function clipView(state: AppState, share: OwnShare | null, glimpse = false): ClipView {
  const { voice } = state;
  const channelId = voice.channelId;
  const selfId = state.user?.id ?? null;
  if (selfId === null || channelId === null || (!voice.connected && voice.suspended !== true)) {
    return { ...NOWHERE, selfId };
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
  const watched = state.watching.filter((entry) => !entry.held && entry.stream !== null);
  return {
    selfId,
    channelId,
    live: voice.connected && voice.suspended !== true && state.gatewayStatus === "online" && seats.has(selfId),
    seats,
    share: state.screenSharing ? share : null,
    screens: watched.filter((entry) => entry.source === "screen").map((entry) => entry.userId),
    cameras: watched.filter((entry) => entry.source === "camera").map((entry) => entry.userId),
    glimpse,
  };
}

export function mayShowSomebodyElse(view: ClipView): boolean {
  if (view.share === null || view.share.surface !== "open") {
    return false;
  }
  return view.glimpse || view.cameras.length > 0 || view.screens.length > 0;
}

export function offersOwnShare(view: ClipView, wanted: boolean): boolean {
  return wanted && view.live && !mayShowSomebodyElse(view);
}

export function pictureStanding(view: ClipView, owner: Id, channelId: Id | null): Standing {
  if (view.selfId === null) {
    return "refused";
  }
  if (owner === view.selfId) {
    return "allowed";
  }
  if (view.channelId === null || view.channelId !== channelId) {
    return "refused";
  }
  if (!view.live) {
    return "waiting";
  }
  const seat = view.seats.get(owner);
  return seat !== undefined && seat.streaming && seat.share ? "allowed" : "refused";
}

export function voiceStanding(view: ClipView, owner: Id, channelId: Id | null): Standing {
  if (view.selfId === null) {
    return "refused";
  }
  if (view.channelId === null || view.channelId !== channelId) {
    return owner === view.selfId ? "allowed" : "refused";
  }
  if (!view.live) {
    return owner === view.selfId ? "allowed" : "waiting";
  }
  const allowed = view.seats.get(owner)?.voice === true && view.seats.get(view.selfId)?.voice === true;
  return allowed ? "allowed" : "refused";
}

export function mixedStanding(view: ClipView, witnesses: Iterable<Id>, channelId: Id | null): Standing {
  let waiting = false;
  for (const witness of witnesses) {
    const standing = voiceStanding(view, witness, channelId);
    if (standing === "refused") {
      return "refused";
    }
    waiting = waiting || standing === "waiting";
  }
  return waiting ? "waiting" : "allowed";
}

export function capturesPicture(view: ClipView, owner: Id): boolean {
  if (!view.live || view.selfId === null || view.seats.get(owner)?.streaming !== true) {
    return false;
  }
  if (owner === view.selfId) {
    return view.share !== null && !mayShowSomebodyElse(view);
  }
  return view.screens.includes(owner) && pictureStanding(view, owner, view.channelId) === "allowed";
}

export function capturesVoice(view: ClipView, owner: Id): boolean {
  return view.live && voiceStanding(view, owner, view.channelId) === "allowed";
}

export function soundWitnesses(view: ClipView, owner: Id): Id[] {
  if (owner === view.selfId && view.share?.soundApart === true) {
    return [];
  }
  return [...view.seats.keys()];
}

export function capturesSound(view: ClipView, owner: Id): boolean {
  return capturesPicture(view, owner) && soundWitnesses(view, owner).every((witness) => capturesVoice(view, witness));
}
