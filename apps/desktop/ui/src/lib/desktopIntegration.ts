import { get } from "svelte/store";
import * as bridge from "./desktopBridge";
import type { ShortcutPlan, TrayState } from "./desktopBridge";
import { desktopShortcuts } from "./desktopState";
import { keybinds, keybindsNow } from "./keybinds";
import type { Keybinds } from "./keybinds";
import { OBS_POLL_MS, setStreamerSignal, streamerPrefs } from "./streamerMode";
import { activateNotification } from "./notify";
import { startOverlayFeed } from "./overlayFeed";
import { app, openInviteLanding, toggleDeafen, toggleMute, voiceInput } from "./store";
import { holdPushToTalk } from "./voiceActions";

let started = false;

function planOf(connected: boolean, pttEnabled: boolean, pttKey: string, binds: Keybinds): ShortcutPlan {
  return {
    pushToTalk: connected && pttEnabled && pttKey !== "" ? pttKey : null,
    toggleMute: connected ? binds.global["toggle-mute"] : null,
    toggleDeafen: connected ? binds.global["toggle-deafen"] : null,
  };
}

function watchStreamingApps(): void {
  let timer: ReturnType<typeof setInterval> | null = null;
  const probe = (): void => {
    void bridge
      .streamingAppRunning()
      .then((running) => setStreamerSignal("obsRunning", running))
      .catch(() => setStreamerSignal("obsRunning", false));
  };
  streamerPrefs.subscribe((prefs) => {
    if (prefs.autoObs && timer === null) {
      probe();
      timer = setInterval(probe, OBS_POLL_MS);
    } else if (!prefs.autoObs && timer !== null) {
      clearInterval(timer);
      timer = null;
      setStreamerSignal("obsRunning", false);
    }
  });
}

export async function startDesktop(): Promise<void> {
  if (started) {
    return;
  }
  started = true;
  await bridge.onShortcut(({ name, pressed }) => {
    if (name === "push-to-talk") {
      holdPushToTalk(pressed);
    } else if (pressed && name === "toggle-deafen") {
      toggleDeafen();
    } else if (pressed) {
      toggleMute();
    }
  });
  await bridge.onShortcutReport((report) => desktopShortcuts.set(report));
  await bridge.onTray((action) => {
    if (action === "toggle-mute") {
      toggleMute();
    } else {
      toggleDeafen();
    }
  });
  await bridge.onNotificationOpen(activateNotification);
  const showPendingInvite = (): void => {
    void bridge
      .takePendingInvite()
      .then((code) => {
        if (code !== null) {
          openInviteLanding(code);
        }
      })
      .catch(() => undefined);
  };
  await bridge.onInvite(showPendingInvite);
  showPendingInvite();
  let lastPlan = "";
  const syncPlan = (plan: ShortcutPlan): void => {
    const planKey = `${plan.pushToTalk ?? ""}|${plan.toggleMute ?? ""}|${plan.toggleDeafen ?? ""}`;
    if (planKey !== lastPlan) {
      lastPlan = planKey;
      void bridge
        .planShortcuts(plan)
        .then((report) => desktopShortcuts.set(report))
        .catch(() => undefined);
    }
  };
  keybinds.subscribe((binds) => {
    const state = get(app);
    syncPlan(planOf(state.voice.connected, voiceInput(state).pushToTalk, state.settings.ui.ptt_key, binds));
  });
  watchStreamingApps();
  void import("./gameActivity").then((module) => module.startGameActivity()).catch(() => undefined);
  startOverlayFeed();
  let lastTray = "";
  app.subscribe((state) => {
    const { voice, settings } = state;
    syncPlan(planOf(voice.connected, voiceInput(state).pushToTalk, settings.ui.ptt_key, keybindsNow()));
    const tray: TrayState = { inVoice: voice.connected, muted: voice.muted, deafened: voice.deafened };
    const trayKey = `${tray.inVoice}|${tray.muted}|${tray.deafened}`;
    if (trayKey !== lastTray) {
      lastTray = trayKey;
      void bridge.showTrayState(tray).catch(() => undefined);
    }
  });
}
