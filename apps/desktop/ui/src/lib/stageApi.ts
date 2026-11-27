import { idSegment, request } from "./api";
import type { Id } from "./api";

export type StageRequest = { user_id: Id; requested_at: number };

export type StageState = {
  guild_id: Id;
  channel_id: Id;
  topic: string;
  speakers: Id[];
  listeners: Id[];
  requests: StageRequest[];
};

export const STAGE_TOPIC_MAX = 120;

function ids(value: unknown): Id[] {
  return Array.isArray(value) ? value.filter((entry): entry is Id => typeof entry === "string") : [];
}

export function readStage(value: unknown): StageState | null {
  if (typeof value !== "object" || value === null) {
    return null;
  }
  const payload = value as Record<string, unknown>;
  if (typeof payload.channel_id !== "string" || typeof payload.guild_id !== "string") {
    return null;
  }
  const requests: StageRequest[] = [];
  for (const entry of Array.isArray(payload.requests) ? payload.requests : []) {
    const request = entry as Record<string, unknown> | null;
    if (request !== null && typeof request.user_id === "string" && typeof request.requested_at === "number") {
      requests.push({ user_id: request.user_id, requested_at: request.requested_at });
    }
  }
  return {
    guild_id: payload.guild_id,
    channel_id: payload.channel_id,
    topic: typeof payload.topic === "string" ? payload.topic : "",
    speakers: ids(payload.speakers),
    listeners: ids(payload.listeners),
    requests,
  };
}

async function stage(method: string, path: string, body?: unknown): Promise<StageState | null> {
  return readStage(await request<unknown>(method, path, body));
}

export function loadStage(channelId: Id): Promise<StageState | null> {
  return stage("GET", `/channels/${idSegment(channelId)}/stage`);
}

export function setStageTopic(channelId: Id, topic: string): Promise<StageState | null> {
  return stage("PATCH", `/channels/${idSegment(channelId)}/stage`, { topic });
}

export function raiseHand(channelId: Id): Promise<StageState | null> {
  return stage("POST", `/channels/${idSegment(channelId)}/stage/request-speak`, {});
}

export function lowerHand(channelId: Id): Promise<StageState | null> {
  return stage("DELETE", `/channels/${idSegment(channelId)}/stage/request-speak`);
}

export function promoteSpeaker(channelId: Id, userId: Id): Promise<StageState | null> {
  return stage("POST", `/channels/${idSegment(channelId)}/stage/speakers/${idSegment(userId)}`, {});
}

export function moveToAudience(channelId: Id, userId: Id): Promise<StageState | null> {
  return stage("DELETE", `/channels/${idSegment(channelId)}/stage/speakers/${idSegment(userId)}`);
}

export function declineRequest(channelId: Id, userId: Id): Promise<StageState | null> {
  return stage("DELETE", `/channels/${idSegment(channelId)}/stage/requests/${idSegment(userId)}`);
}
