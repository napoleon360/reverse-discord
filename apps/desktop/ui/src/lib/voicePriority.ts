import { get } from "svelte/store";
import * as api from "./api";
import type { Id } from "./api";
import { DUCK_STEP_MS, duckTargets, stepToward } from "./ducking";
import { PRIORITY_SPEAKER, grants } from "./permissions";
import { app, guildPermissions, run } from "./store";
import type { AppState } from "./store";
import { refreshPeer } from "./webrtc";
import type { VoiceConnection } from "./webrtc";

const signatures = new WeakMap<VoiceConnection, string>();

export function duckVoices(connection: VoiceConnection, goal: Map<Id, number>): void {
  connection.duckGoal = goal;
  if (connection.duckTimer !== null || connection.closed) {
    return;
  }
  let last = performance.now();
  connection.duckTimer = setInterval(() => {
    const now = performance.now();
    const elapsed = now - last;
    last = now;
    let settled = true;
    const ids = new Set([...connection.ducks.keys(), ...connection.duckGoal.keys()]);
    for (const id of ids) {
      const current = connection.ducks.get(id) ?? 1;
      const target = connection.duckGoal.get(id) ?? 1;
      if (current === target) {
        continue;
      }
      const next = stepToward(current, target, elapsed);
      if (next === 1) {
        connection.ducks.delete(id);
      } else {
        connection.ducks.set(id, next);
      }
      settled &&= next === target;
      refreshPeer(connection, id);
    }
    if ((settled || connection.closed) && connection.duckTimer !== null) {
      clearInterval(connection.duckTimer);
      connection.duckTimer = null;
    }
  }, DUCK_STEP_MS);
}

export function syncDucking(connection: VoiceConnection, state: AppState): void {
  const self = state.user?.id ?? null;
  const own = self === null ? undefined : state.voiceStates[self];
  const goal =
    own === undefined ? new Map<Id, number>() : duckTargets(state.voiceStates, state.speaking, self, own.channelId);
  const signature = [...goal.keys()].sort().join(",");
  if (signature !== (signatures.get(connection) ?? "")) {
    signatures.set(connection, signature);
    duckVoices(connection, goal);
  }
}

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
