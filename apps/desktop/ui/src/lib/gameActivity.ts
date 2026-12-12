import { get } from "svelte/store";
import * as bridge from "./desktopBridge";
import type { WatcherConfig } from "./desktopBridge";
import { loadActivity, onActivityPrefs, watchedGames } from "./activityPrefs";
import { EMPTY_REPORT, detectedActivity, gameSessionState } from "./desktopState";
import type { ActivityReport } from "./desktopState";
import { GAME_SESSION_KEY, beginSession, readSavedSession, restorePlan, sessionSummary } from "./gameSessionPlan";
import type { SavedSession, SessionChanges, SessionKnobs } from "./gameSessionPlan";
import { app, setPresenceStatus, updateSettings, voiceInput } from "./store";
import { setAudioPrefs, shareActivities } from "./lateActions";
import { setDndAllowCloseFriends, setSoundFx } from "./sharedActions";

let prefs = loadActivity();
let report: ActivityReport = EMPTY_REPORT;
let lastConfig = "";
let wantedGame: string | null = null;
let queue: Promise<void> = Promise.resolve();
let started = false;

function ready(): boolean {
  const state = get(app);
  return state.user !== null && state.gatewayStatus === "online";
}

function invisible(): boolean {
  return get(app).selfStatus === "offline";
}

function configure(): void {
  const config: WatcherConfig = {
    enabledGames: prefs.detectGames,
    enabledMedia: prefs.detectMedia,
    registeredGames: watchedGames(prefs),
    mediaFilter: prefs.mediaFilter,
    gameSession: prefs.session.enabled,
    shareActivity: prefs.shareActivity,
    invisible: invisible(),
  };
  const key = JSON.stringify(config);
  if (key === lastConfig) {
    return;
  }
  lastConfig = key;
  void bridge.setActivityWatcherConfig(config).catch(() => undefined);
}

function publish(): void {
  const allowed = prefs.shareActivity && !invisible() && ready();
  shareActivities(allowed ? report.activities : [], prefs.shareInGuilds);
}

function receive(next: ActivityReport): void {
  report = next;
  detectedActivity.set(next);
  if (next.session !== null) {
    wantedGame = next.session;
  }
  publish();
}

function stored(): SavedSession | null {
  try {
    return readSavedSession(localStorage.getItem(GAME_SESSION_KEY));
  } catch {
    return null;
  }
}

function owned(session: SavedSession | null): SavedSession | null {
  const userId = get(app).user?.id ?? null;
  if (session !== null && session.userId !== userId) {
    keep(null);
    return null;
  }
  return session;
}

function keep(session: SavedSession | null): void {
  try {
    if (session === null) {
      localStorage.removeItem(GAME_SESSION_KEY);
    } else {
      localStorage.setItem(GAME_SESSION_KEY, JSON.stringify(session));
    }
  } catch {
    return;
  }
}

async function knobs(): Promise<SessionKnobs> {
  const state = get(app);
  const overlay = await bridge
    .overlaySettings()
    .then((settings) => settings.enabled)
    .catch(() => null);
  return {
    status: state.selfStatus,
    dndAllowCloseFriends: state.settings.ui.dnd_allow_close_friends !== false,
    overlayEnabled: overlay,
    soundVolume: state.soundfx.master,
    inputProfile: state.audio.inputProfile,
    pttEnabled: state.settings.ui.ptt_enabled,
    pushToTalk: voiceInput(state).pushToTalk,
  };
}

async function apply(changes: SessionChanges): Promise<void> {
  if (changes.status !== undefined) {
    setPresenceStatus(changes.status);
  }
  if (changes.dndAllowCloseFriends !== undefined) {
    setDndAllowCloseFriends(changes.dndAllowCloseFriends);
  }
  if (changes.soundVolume !== undefined) {
    setSoundFx({ master: changes.soundVolume });
  }
  if (changes.inputProfile !== undefined) {
    setAudioPrefs({ inputProfile: changes.inputProfile });
  }
  if (changes.pttEnabled !== undefined) {
    updateSettings({ ui: { ptt_enabled: changes.pttEnabled } });
  }
  if (typeof changes.overlayEnabled === "boolean") {
    await bridge.setOverlayEnabled(changes.overlayEnabled).catch(() => undefined);
  }
}

async function reconcile(): Promise<void> {
  if (!ready()) {
    return;
  }
  const session = owned(stored());
  const userId = get(app).user?.id ?? null;
  if (wantedGame !== null && session === null && userId !== null) {
    const current = await knobs();
    const begun = beginSession(current, prefs.session, wantedGame, Date.now(), userId);
    keep(begun.saved);
    gameSessionState.set({ game: wantedGame, summary: sessionSummary(begun.apply) });
    await apply(begun.apply);
  } else if (wantedGame === null && session !== null) {
    const current = await knobs();
    keep(null);
    gameSessionState.set(null);
    await apply(restorePlan(session, current));
  } else if (session !== null) {
    gameSessionState.set({ game: session.game, summary: sessionSummary(session.applied) });
  }
}

function settle(): void {
  queue = queue.then(reconcile).catch(() => undefined);
}

export async function startGameActivity(): Promise<void> {
  if (started) {
    return;
  }
  started = true;
  await bridge.onActivity(receive);
  await bridge.onGameSession((signal) => {
    wantedGame = signal.phase === "start" ? signal.game : null;
    settle();
  });
  onActivityPrefs((next) => {
    prefs = next;
    configure();
    publish();
  });
  let lastStatus = get(app).selfStatus;
  let wasReady = ready();
  app.subscribe((state) => {
    const nowReady = state.user !== null && state.gatewayStatus === "online";
    if (state.selfStatus !== lastStatus) {
      lastStatus = state.selfStatus;
      configure();
      publish();
    }
    if (nowReady !== wasReady) {
      wasReady = nowReady;
      publish();
      if (nowReady) {
        settle();
      }
    }
  });
  configure();
  const current = await bridge.activityReport().catch(() => EMPTY_REPORT);
  wantedGame = current.session;
  receive(current);
  settle();
}
