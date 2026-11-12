import "./theme.css";
import App from "./App.svelte";
import { mount } from "svelte";
import { restoreAppearance } from "./lib/appearance";

restoreAppearance();

mount(App, { target: document.getElementById("app")! });
