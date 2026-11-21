import * as bridge from "./desktopBridge";
import type { ShortcutPlan, TrayState } from "./desktopBridge";
import { desktopShortcuts } from "./desktopState";
import { activateNotification } from "./notify";
import {
  app,
  holdPushToTalk,
  openInviteLanding,
  toggleDeafen,
  toggleMute,
  voiceInput,
} from "./store";

let started = false;

function planOf(connected: boolean, pttEnabled: boolean, pttKey: string): ShortcutPlan {
  return {
    pushToTalk: connected && pttEnabled && pttKey !== "" ? pttKey : null,
    toggleMute: connected,
  };
}

export async function startDesktop(): Promise<void> {
  if (started) {
    return;
  }
  started = true;
  await bridge.onShortcut(({ name, pressed }) => {
    if (name === "push-to-talk") {
      holdPushToTalk(pressed);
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
  let lastTray = "";
  app.subscribe((state) => {
    const { voice, settings } = state;
    const plan = planOf(voice.connected, voiceInput(state).pushToTalk, settings.ui.ptt_key);
    const planKey = `${plan.pushToTalk ?? ""}|${plan.toggleMute}`;
    if (planKey !== lastPlan) {
      lastPlan = planKey;
      void bridge
        .planShortcuts(plan)
        .then((report) => desktopShortcuts.set(report))
        .catch(() => undefined);
    }
    const tray: TrayState = { inVoice: voice.connected, muted: voice.muted, deafened: voice.deafened };
    const trayKey = `${tray.inVoice}|${tray.muted}|${tray.deafened}`;
    if (trayKey !== lastTray) {
      lastTray = trayKey;
      void bridge.showTrayState(tray).catch(() => undefined);
    }
  });
}
