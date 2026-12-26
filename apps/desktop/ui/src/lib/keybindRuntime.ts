import { get, writable } from "svelte/store";
import { ApiError, request } from "./api";
import {
  comboFromKey,
  comboFromMouse,
  comboKey,
  firesOnRelease,
  holdsInFields,
  isMouseCombo,
  normalizeCustomKeybinds,
} from "./customKeybinds";
import type { CustomKeybind } from "./customKeybinds";
import { DESKTOP } from "./platform";
import { app, toggleDeafen, toggleMute } from "./store";
import { endCamera, startCamera } from "./voiceSession";
import { playSound } from "./lateActions";
import { holdPushToTalk } from "./voiceActions";
import { loadSounds } from "./sharedActions";
import { togglePrioritySpeaking } from "./prioritySpeaker";

export type SaveOutcome = { ok: true } | { ok: false; text: string };

export const customKeybinds = writable<CustomKeybind[]>([]);
export const customProblems = writable<Record<string, string>>({});

let installed = false;
let recording = false;
let desktopListening = false;
let watchingVoice = false;
let lastPlan = "";
const held = new Set<string>();

function editable(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) {
    return false;
  }
  return target.isContentEditable || target.closest("input, textarea, select, [contenteditable='true']") !== null;
}

async function playBound(sound: string | null | undefined): Promise<void> {
  if (typeof sound !== "string") {
    return;
  }
  if (!/^\d+$/.test(sound)) {
    await playSound({ builtin: sound });
    return;
  }
  const guildId = get(app).voice.guildId;
  if (guildId === null) {
    return;
  }
  if (get(app).soundboard.sounds[guildId] === undefined) {
    await loadSounds(guildId);
  }
  const found = get(app).soundboard.sounds[guildId]?.find((entry) => entry.id === sound);
  if (found !== undefined) {
    await playSound({ sound: found });
  }
}

export function runKeybind(bind: CustomKeybind, pressed: boolean): void {
  if (bind.action === "push-to-talk") {
    holdPushToTalk(pressed);
    return;
  }
  if (!pressed || !get(app).voice.connected) {
    return;
  }
  switch (bind.action) {
    case "toggle-mute":
      toggleMute();
      break;
    case "toggle-deafen":
      toggleDeafen();
      break;
    case "toggle-priority":
      void togglePrioritySpeaking();
      break;
    case "toggle-camera":
      void (get(app).cameraOn ? endCamera(true) : startCamera());
      break;
    case "save-clip":
      void import("./clips/control").then((loaded) => loaded.captureClip());
      break;
    case "soundboard":
      void playBound(bind.sound);
      break;
  }
}

function handled(bind: CustomKeybind): boolean {
  return bind.enabled && !(DESKTOP && bind.global);
}

function fire(combo: string | null, pressed: boolean, target: EventTarget | null): boolean {
  if (combo === null || recording) {
    return false;
  }
  let matched = false;
  for (const bind of get(customKeybinds)) {
    if (!handled(bind) || bind.combo !== combo) {
      continue;
    }
    if (editable(target) && !holdsInFields(combo)) {
      continue;
    }
    if (!pressed && !firesOnRelease(bind.action)) {
      matched = true;
      continue;
    }
    if (pressed && held.has(bind.id)) {
      matched = true;
      continue;
    }
    if (pressed) {
      held.add(bind.id);
    } else {
      held.delete(bind.id);
    }
    runKeybind(bind, pressed);
    matched = true;
  }
  return matched;
}

function releaseHeld(combo: string | null, key: string | null): void {
  for (const bind of get(customKeybinds)) {
    if (!held.has(bind.id)) {
      continue;
    }
    const sameKey = key !== null && comboKey(bind.combo) === key;
    if (bind.combo === combo || sameKey) {
      held.delete(bind.id);
      if (firesOnRelease(bind.action)) {
        runKeybind(bind, false);
      }
    }
  }
}

function releaseAll(): void {
  for (const bind of get(customKeybinds)) {
    if (held.delete(bind.id) && firesOnRelease(bind.action)) {
      runKeybind(bind, false);
    }
  }
}

function onKeyDown(event: KeyboardEvent): void {
  if (event.repeat) {
    const combo = comboFromKey(event);
    if (combo !== null && get(customKeybinds).some((bind) => handled(bind) && bind.combo === combo)) {
      event.preventDefault();
    }
    return;
  }
  if (fire(comboFromKey(event), true, event.target)) {
    event.preventDefault();
    event.stopPropagation();
  }
}

function onKeyUp(event: KeyboardEvent): void {
  const combo = comboFromKey(event);
  releaseHeld(combo, combo === null ? null : comboKey(combo));
}

function onMouseDown(event: MouseEvent): void {
  if (fire(comboFromMouse(event), true, event.target)) {
    event.preventDefault();
  }
}

function onMouseUp(event: MouseEvent): void {
  const combo = comboFromMouse(event);
  if (combo === null) {
    return;
  }
  const matched = get(customKeybinds).some((bind) => handled(bind) && bind.combo === combo);
  releaseHeld(combo, null);
  if (matched) {
    event.preventDefault();
  }
}

function onAuxClick(event: MouseEvent): void {
  const combo = comboFromMouse(event);
  if (combo !== null && get(customKeybinds).some((bind) => handled(bind) && bind.combo === combo)) {
    event.preventDefault();
  }
}

function install(): void {
  if (installed) {
    return;
  }
  installed = true;
  window.addEventListener("keydown", onKeyDown, true);
  window.addEventListener("keyup", onKeyUp, true);
  window.addEventListener("mousedown", onMouseDown, true);
  window.addEventListener("mouseup", onMouseUp, true);
  window.addEventListener("auxclick", onAuxClick, true);
  window.addEventListener("blur", releaseAll);
}

async function syncDesktop(binds: readonly CustomKeybind[]): Promise<void> {
  if (!DESKTOP) {
    return;
  }
  const connected = get(app).voice.connected;
  const plan = binds
    .filter((bind) => connected && bind.enabled && bind.global && !isMouseCombo(bind.combo))
    .map((bind) => ({ id: bind.id, combo: bind.combo }));
  const key = JSON.stringify(plan);
  const bridge = await import("./desktopBridge");
  if (!desktopListening) {
    desktopListening = true;
    await bridge.onCustomShortcut(({ id, pressed }) => {
      const bind = get(customKeybinds).find((entry) => entry.id === id);
      if (bind !== undefined && bind.enabled) {
        runKeybind(bind, pressed);
      }
    });
  }
  if (key === lastPlan) {
    return;
  }
  lastPlan = key;
  customProblems.set(await bridge.planCustomShortcuts(plan).catch(() => ({})));
}

function watchVoice(): void {
  if (watchingVoice || !DESKTOP) {
    return;
  }
  watchingVoice = true;
  let connected = get(app).voice.connected;
  app.subscribe((state) => {
    if (state.voice.connected === connected) {
      return;
    }
    connected = state.voice.connected;
    if (!connected) {
      releaseAll();
    }
    void syncDesktop(get(customKeybinds)).catch(() => undefined);
  });
}

export function adoptKeybinds(payload: unknown): CustomKeybind[] {
  const binds = normalizeCustomKeybinds(payload);
  releaseAll();
  customKeybinds.set(binds);
  if (binds.length > 0) {
    install();
  }
  watchVoice();
  void syncDesktop(binds).catch(() => undefined);
  return binds;
}

export async function startKeybinds(): Promise<void> {
  try {
    adoptKeybinds(await request<unknown>("GET", "/users/@me/keybinds"));
  } catch {
    return;
  }
}

export function setRecording(active: boolean): void {
  recording = active;
  if (active) {
    releaseAll();
  }
}

export async function saveCustomKeybinds(binds: CustomKeybind[]): Promise<SaveOutcome> {
  try {
    adoptKeybinds(await request<unknown>("PUT", "/users/@me/keybinds", { keybinds: binds }));
    return { ok: true };
  } catch (failure) {
    if (failure instanceof ApiError && failure.code === 40085) {
      return { ok: false, text: "Deux raccourcis actifs utilisent la même combinaison : modifiez-en un ou désactivez-le." };
    }
    if (failure instanceof ApiError && failure.status === 400) {
      return { ok: false, text: `Raccourci refusé par le serveur : ${failure.message}` };
    }
    return { ok: false, text: "Les raccourcis n'ont pas pu être enregistrés." };
  }
}
