import { get } from "svelte/store";
import { loadActivity, onActivityPrefs } from "./activityPrefs";
import type { ClipPrefs } from "./activityPrefs";
import type { NativeShare } from "./desktopCapture";
import { app } from "./store";
import type { AppState } from "./store";
import { normalizePrefs, replayPrefs } from "./voiceExtras";
import { setNormalization } from "./webrtc";
import type { VoiceConnection } from "./webrtc";

let current: VoiceConnection | null = null;
let wired = false;
let replayModule: Promise<typeof import("./replayControl")> | null = null;
let clipModule: Promise<typeof import("./clips/control")> | null = null;
let clips: ClipPrefs = loadActivity().clips;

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

function loadClips(): Promise<typeof import("./clips/control")> {
  clipModule ??= import("./clips/control").catch((failure: unknown) => {
    clipModule = null;
    throw failure;
  });
  return clipModule;
}

function syncClips(state: AppState): void {
  if (clipModule === null && (!state.voice.connected || (!clips.enabled && !clips.allowMine))) {
    return;
  }
  void loadClips().then(
    (loaded) => loaded.syncClips(live(), get(app)),
    () => undefined,
  );
}

export async function releaseShare(stream: MediaStream, share: NativeShare | null): Promise<void> {
  const { user, voiceStates } = get(app);
  if (clipModule === null && (user === null || voiceStates[user.id]?.allowClips !== true)) {
    return;
  }
  await (await loadClips()).releaseShare(stream, share);
}

function syncAddons(state: AppState): void {
  syncReplay(state);
  syncClips(state);
}

export function attachVoice(connection: VoiceConnection): void {
  current = connection;
  void import("./voiceMls").then((mls) => mls.startMls(connection.cipher));
  const prefs = get(normalizePrefs);
  setNormalization(connection, prefs.all, prefs.users);
  if (wired) {
    syncAddons(get(app));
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
  onActivityPrefs((next) => {
    clips = next.clips;
    syncClips(get(app));
  });
  app.subscribe(syncAddons);
}
