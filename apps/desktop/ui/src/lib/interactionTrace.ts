import type { Id } from "./api";
import type { ModalCreate } from "./appTypes";

export type AnswerTrace = {
  interactionId: Id | null;
  messageId: Id | null;
  updated: boolean;
};

const DM_SCOPE = "dm:";

export function dmScope(dmId: Id): string {
  return `${DM_SCOPE}${dmId}`;
}

export function scopedDm(scope: string): Id | null {
  return scope.startsWith(DM_SCOPE) ? scope.slice(DM_SCOPE.length) : null;
}

function record(value: unknown): Record<string, unknown> | null {
  return typeof value === "object" && value !== null && !Array.isArray(value) ? (value as Record<string, unknown>) : null;
}

export function readModal(payload: Record<string, unknown>): ModalCreate | null {
  const ids = [payload.id, payload.interaction_id, payload.application_id, payload.channel_id];
  if (!ids.every((value) => typeof value === "string") || !Array.isArray(payload.components)) {
    return null;
  }
  if (payload.guild_id !== undefined && payload.guild_id !== null && typeof payload.guild_id !== "string") {
    return null;
  }
  if (typeof payload.title !== "string" || typeof payload.application_name !== "string") {
    return null;
  }
  return payload as unknown as ModalCreate;
}

export function answerTrace(event: string, payload: Record<string, unknown>): AnswerTrace | null {
  if (event !== "MESSAGE_CREATE" && event !== "MESSAGE_UPDATE" && event !== "DM_MESSAGE_CREATE" && event !== "DM_MESSAGE_UPDATE") {
    return null;
  }
  const body = event === "DM_MESSAGE_CREATE" ? (record(payload.message) ?? {}) : payload;
  const interaction = record(record(body.app)?.interaction);
  return {
    interactionId: typeof interaction?.id === "string" ? interaction.id : null,
    messageId: typeof body.id === "string" ? body.id : null,
    updated: event === "MESSAGE_UPDATE" || event === "DM_MESSAGE_UPDATE",
  };
}
