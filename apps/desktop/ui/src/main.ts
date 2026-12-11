import "./theme.css";
import App from "./App.svelte";
import { mount } from "svelte";
import { restoreAppearance } from "./lib/appearance";
import { display, restoreDisplay } from "./lib/displayPrefs";
import { restoreKeybinds } from "./lib/keybinds";
import { DESKTOP } from "./lib/platform";
import { quietChunkFailures, registerServiceWorker, removeServiceWorkers } from "./lib/pwa";
import { bootCustomCss } from "./lib/cssBoot";
import { restoreStreamer } from "./lib/streamerMode";
import { restoreIdentityPrefs } from "./lib/identityPrefs";
import { serveDecorationsWith } from "./lib/cosmeticIds";
import { avatarSource } from "./lib/format";

quietChunkFailures();
const styled = bootCustomCss();
restoreAppearance();
restoreDisplay();
restoreStreamer();
restoreKeybinds();
restoreIdentityPrefs();
serveDecorationsWith(avatarSource);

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
