import "./theme.css";
import App from "./App.svelte";
import { mount } from "svelte";
import { restoreAppearance } from "./lib/appearance";
import { registerServiceWorker } from "./lib/pwa";

restoreAppearance();

mount(App, { target: document.getElementById("app")! });

registerServiceWorker();
