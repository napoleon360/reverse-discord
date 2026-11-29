import type { Id } from "./api";

export const OVERLAY_LIMIT = 25;

export type OverlayParticipant = {
  id: Id;
  name: string;
  avatar: string | null;
  speaking: boolean;
  muted: boolean;
  deafened: boolean;
  whispering: boolean;
  streaming: boolean;
  video: boolean;
};

export type OverlayPresence = {
  channelId: Id;
  muted: boolean;
  deafened: boolean;
  serverMuted: boolean;
  serverDeafened: boolean;
  streaming?: boolean;
  video?: boolean;
};

export type OverlayLabel = { name: string; avatar: string | null };

export type OverlayInput = {
  selfId: Id | null;
  channelId: Id | null;
  connected: boolean;
  voiceStates: Readonly<Record<Id, OverlayPresence>>;
  speaking: Readonly<Record<Id, boolean>>;
  whisperTargets: readonly Id[];
  whisperFrom: readonly Id[];
  label: (userId: Id) => OverlayLabel;
};

function ranked(selfId: Id | null): (left: OverlayParticipant, right: OverlayParticipant) => number {
  return (left, right) => {
    if (left.id === selfId) {
      return -1;
    }
    if (right.id === selfId) {
      return 1;
    }
    return left.name.localeCompare(right.name);
  };
}

export function overlayRoster(input: OverlayInput): OverlayParticipant[] {
  if (!input.connected || input.channelId === null) {
    return [];
  }
  const listed: OverlayParticipant[] = [];
  for (const [id, presence] of Object.entries(input.voiceStates)) {
    if (presence.channelId !== input.channelId) {
      continue;
    }
    const muted = presence.muted || presence.serverMuted;
    const { name, avatar } = input.label(id);
    listed.push({
      id,
      name,
      avatar,
      speaking: input.speaking[id] === true && !muted,
      muted,
      deafened: presence.deafened || presence.serverDeafened,
      whispering:
        input.whisperFrom.includes(id) || (id === input.selfId && input.whisperTargets.length > 0),
      streaming: presence.streaming === true,
      video: presence.video === true,
    });
  }
  return listed.sort(ranked(input.selfId)).slice(0, OVERLAY_LIMIT);
}
