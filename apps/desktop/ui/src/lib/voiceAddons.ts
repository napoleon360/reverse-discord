import { get } from "svelte/store";
import { app } from "./store";
import type { AppState } from "./store";
import { normalizePrefs, replayPrefs } from "./voiceExtras";
import { setNormalization } from "./webrtc";
import type { VoiceConnection } from "./webrtc";

let current: VoiceConnection | null = null;
let wired = false;
let replayModule: Promise<typeof import("./replayControl")> | null = null;

function replayNeeded(state: AppState): boolean {
  const prefs = get(replayPrefs);
  return (
    state.voice.connected &&
    (prefs.enabled ||
      Object.values(prefs.channels).includes(true) ||
      Object.values(state.voiceStates).some((presence) => presence.allowReplay === true))
  );
}

function live(): VoiceConnection | null {
  if (current !== null && current.closed) {
    current = null;
  }
  return current;
}

function syncReplay(state: AppState): void {
  if (replayModule === null && !replayNeeded(state)) {
    return;
  }
  replayModule ??= import("./replayControl");
  void replayModule.then((loaded) => loaded.syncReplay(live(), get(app)));
}

export function attachVoice(connection: VoiceConnection): void {
  current = connection;
  void import("./voiceMls").then((mls) => mls.startMls());
  const prefs = get(normalizePrefs);
  setNormalization(connection, prefs.all, prefs.users);
  if (wired) {
    syncReplay(get(app));
    return;
  }
  wired = true;
  normalizePrefs.subscribe((next) => {
    const connected = live();
    if (connected !== null) {
      setNormalization(connected, next.all, next.users);
    }
  });
  replayPrefs.subscribe(() => syncReplay(get(app)));
  app.subscribe(syncReplay);
}
