import "./theme.css";
import App from "./App.svelte";
import { mount } from "svelte";
import { restoreAppearance } from "./lib/appearance";
import { display, restoreDisplay } from "./lib/displayPrefs";
import { restoreKeybinds } from "./lib/keybinds";
import { DESKTOP } from "./lib/platform";
import { registerServiceWorker, removeServiceWorkers } from "./lib/pwa";
import { bootCustomCss } from "./lib/safeMode";
import { restoreStreamer } from "./lib/streamerMode";

bootCustomCss();
restoreAppearance();
restoreDisplay();
restoreStreamer();
restoreKeybinds();

mount(App, { target: document.getElementById("app")! });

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
