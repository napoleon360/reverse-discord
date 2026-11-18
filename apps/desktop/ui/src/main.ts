import "./theme.css";
import App from "./App.svelte";
import { mount } from "svelte";
import { restoreAppearance } from "./lib/appearance";
import { DESKTOP } from "./lib/platform";
import { registerServiceWorker, removeServiceWorkers } from "./lib/pwa";

restoreAppearance();

mount(App, { target: document.getElementById("app")! });

if (DESKTOP) {
  removeServiceWorkers();
  void import("./lib/desktopIntegration").then((desktop) => desktop.startDesktop());
} else {
  registerServiceWorker();
}
