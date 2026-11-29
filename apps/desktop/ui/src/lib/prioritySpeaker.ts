import { get } from "svelte/store";
import * as api from "./api";
import { PRIORITY_SPEAKER, grants } from "./permissions";
import { app, guildPermissions, run } from "./store";
import type { AppState } from "./store";

export function canPrioritySpeak(state: AppState): boolean {
  const self = state.user?.id;
  const own = self === undefined ? undefined : state.voiceStates[self];
  return own !== undefined && own.guildId !== null && !own.serverMuted && grants(guildPermissions(state), PRIORITY_SPEAKER);
}

export async function togglePrioritySpeaking(): Promise<void> {
  const state = get(app);
  const self = state.user?.id;
  const own = self === undefined ? undefined : state.voiceStates[self];
  if (own === undefined || (own.priority !== true && !canPrioritySpeak(state))) {
    return;
  }
  await run(() => api.setVoiceStream({ priority_speaking: own.priority !== true }));
}
