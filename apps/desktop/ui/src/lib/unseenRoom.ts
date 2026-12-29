import type { Id } from "./api";
import type { Automation } from "./automationRules";

export const UNSEEN_ROOM: Id = "0";
export const UNSEEN_ROOM_LABEL = "Salon hors de votre vue";

export function unseenChoice(chosen: Id | null): { value: Id; label: string }[] {
  return chosen === UNSEEN_ROOM ? [{ value: UNSEEN_ROOM, label: UNSEEN_ROOM_LABEL }] : [];
}

export function usesUnseenRoom({ trigger, actions }: Pick<Automation, "trigger" | "actions">): boolean {
  return [trigger, ...actions].some((part) => "channel_id" in part && part.channel_id === UNSEEN_ROOM);
}
