import "./theme.css";
import App from "./App.svelte";
import { mount } from "svelte";
import { restoreAppearance } from "./lib/appearance";
import { restoreAvatarMotion } from "./lib/avatarMotion";
import { bootLook, onLook, readOwn } from "./lib/look";
import { DISPLAY_KEY, adoptDisplay, display, readDisplay } from "./lib/displayPrefs";
import { restoreKeybinds } from "./lib/keybinds";
import { DESKTOP } from "./lib/platform";
import { lookForNewVersion } from "./lib/outdated";
import { quietChunkFailures, registerServiceWorker, removeServiceWorkers } from "./lib/pwa";
import { bootCustomCss } from "./lib/cssBoot";
import { restoreStreamer } from "./lib/streamerMode";
import { restoreIdentityPrefs } from "./lib/identityPrefs";
import { profileLook, readProfileLook, serveDecorationsWith } from "./lib/cosmeticIds";
import { avatarSource } from "./lib/format";

quietChunkFailures(lookForNewVersion);
bootLook();
const styled = bootCustomCss();
dress();
onLook(dress);
restoreStreamer();
restoreKeybinds();
serveDecorationsWith(avatarSource);

function dress(): void {
  restoreAppearance();
  adoptDisplay(readDisplay(readOwn(DISPLAY_KEY)));
  restoreAvatarMotion();
  restoreIdentityPrefs();
  profileLook.set(readProfileLook(readOwn("rcord.profileLook")));
}

function start(): void {
  mount(App, { target: document.getElementById("app")! });
}

if (styled === null) {
  start();
} else {
  void styled.then(start);
}

void import("./lib/tooltip").then((tooltip) => tooltip.installTooltips());

display.subscribe((prefs) => {
  if (prefs.accessibility.tts === "active") {
    void import("./lib/tts").then((tts) => tts.startReader());
  }
});

if (DESKTOP) {
  removeServiceWorkers();
  void import("./lib/desktopIntegration").then((desktop) => desktop.startDesktop());
} else {
  registerServiceWorker();
}
