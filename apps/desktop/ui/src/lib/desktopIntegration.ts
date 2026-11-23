import { get } from "svelte/store";
import * as bridge from "./desktopBridge";
import type { ShortcutPlan, TrayState } from "./desktopBridge";
import { desktopShortcuts } from "./desktopState";
import { keybinds, keybindsNow } from "./keybinds";
import type { Keybinds } from "./keybinds";
import { OBS_POLL_MS, setStreamerSignal, streamerPrefs } from "./streamerMode";
import { activateNotification } from "./notify";
import { avatarSource, displayName } from "./format";
import { overlayRoster } from "./overlayModel";
import type { OverlayLabel } from "./overlayModel";
import {
  app,
  findUser,
  holdPushToTalk,
  openInviteLanding,
  toggleDeafen,
  toggleMute,
  voiceInput,
} from "./store";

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
  let lastTray = "";
  let lastOverlay = "";
  app.subscribe((state) => {
    const { voice, settings } = state;
    const label = (userId: string): OverlayLabel => {
      const user = findUser(state, userId);
      const profile =
        voice.guildId !== null && voice.guildId === state.activeGuildId ? state.memberProfiles[userId] : undefined;
      return {
        name: profile?.nick ?? displayName(user, userId),
        avatar: avatarSource(profile?.avatar_url ?? user?.avatar_url),
      };
    };
    const roster = overlayRoster({
      selfId: state.user?.id ?? null,
      channelId: voice.channelId,
      connected: voice.connected,
      voiceStates: state.voiceStates,
      speaking: state.speaking,
      whisperTargets: state.whisper.targets,
      whisperFrom: state.whisper.from,
      label,
    });
    const overlayKey = JSON.stringify(roster);
    if (overlayKey !== lastOverlay) {
      lastOverlay = overlayKey;
      void bridge.updateOverlayState(roster).catch(() => undefined);
    }

    syncPlan(planOf(voice.connected, voiceInput(state).pushToTalk, settings.ui.ptt_key, keybindsNow()));
    const tray: TrayState = { inVoice: voice.connected, muted: voice.muted, deafened: voice.deafened };
    const trayKey = `${tray.inVoice}|${tray.muted}|${tray.deafened}`;
    if (trayKey !== lastTray) {
      lastTray = trayKey;
      void bridge.showTrayState(tray).catch(() => undefined);
    }
  });
}
