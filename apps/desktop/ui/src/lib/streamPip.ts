import { writable } from "svelte/store";
import { ICONS } from "./icons";
import type { IconName } from "./icons";
import { DESKTOP } from "./platform";
import { pipFeatures } from "./stageGrid";
import { app, streamKey } from "./store";

export type PipTarget = {
  key: string;
  title: string;
  stream: MediaStream;
  video: HTMLVideoElement | null;
  muted: boolean;
};

export type PipControls = {
  toggleMute: () => boolean;
  returnToApp: () => void;
};

type Popup = {
  window: Window;
  video: HTMLVideoElement;
  title: HTMLElement;
  mute: HTMLButtonElement;
  controls: PipControls;
};

const PIP_ADDRESS = "about:blank#rcord-stream-pip";
const PIP_NAME = "rcord-stream-pip";
export const PIP_PAUSED = "Vocal suspendu, retour automatique";
const READY_MS = 6000;
const WATCH_MS = 500;
const SVG = "http://www.w3.org/2000/svg";
const PIP_CSS = `
:root { color-scheme: dark; }
html, body { width: 100%; height: 100%; margin: 0; overflow: hidden; background: #000; font: 600 12px/1.3 system-ui, "Segoe UI", sans-serif; color: #fff; user-select: none; }
.stage { position: fixed; inset: 0; cursor: grab; }
.stage:active { cursor: grabbing; }
video { width: 100%; height: 100%; display: block; object-fit: contain; background: #000; pointer-events: none; }
.bar { position: fixed; inset: 0 0 auto 0; display: flex; align-items: center; gap: 6px; padding: 8px; background: linear-gradient(rgba(0, 0, 0, 0.72), rgba(0, 0, 0, 0)); opacity: 0; transition: opacity 0.15s ease; }
.stage:hover .bar, .bar:focus-within { opacity: 1; }
.title { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
button { display: inline-flex; align-items: center; justify-content: center; width: 28px; height: 28px; padding: 0; border: 0; border-radius: 6px; background: rgba(255, 255, 255, 0.14); color: #fff; cursor: pointer; }
button:hover { background: rgba(255, 255, 255, 0.28); }
button.close:hover { background: #da373c; }
button:focus-visible { outline: 2px solid #8fb4ff; outline-offset: 1px; }
svg { width: 16px; height: 16px; fill: none; stroke: currentColor; stroke-width: 2; stroke-linecap: round; stroke-linejoin: round; }
`;

export const pipKey = writable<string | null>(null);

let popup: Popup | null = null;
let watcher: ReturnType<typeof setInterval> | null = null;
let webVideo: HTMLVideoElement | null = null;
let unguard: (() => void) | null = null;

function guard(key: string): void {
  unguard?.();
  unguard = app.subscribe((state) => {
    if (!state.watching.some((entry) => streamKey(entry.userId, entry.source) === key)) {
      closePip();
    }
  });
}

export function pipSupported(): boolean {
  return DESKTOP || (typeof document !== "undefined" && document.pictureInPictureEnabled === true);
}

async function desktopInvoke(command: string): Promise<unknown> {
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke(command).catch(() => null);
}

function icon(owner: Document, name: IconName): SVGSVGElement {
  const svg = owner.createElementNS(SVG, "svg");
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("aria-hidden", "true");
  for (const outline of ICONS[name]) {
    const path = owner.createElementNS(SVG, "path");
    path.setAttribute("d", outline);
    svg.appendChild(path);
  }
  return svg;
}

function button(owner: Document, name: IconName, label: string, testid: string, action: () => void): HTMLButtonElement {
  const element = owner.createElement("button");
  element.type = "button";
  element.setAttribute("aria-label", label);
  element.title = label;
  element.dataset.testid = testid;
  element.appendChild(icon(owner, name));
  element.addEventListener("click", (event) => {
    event.stopPropagation();
    action();
  });
  element.addEventListener("mousedown", (event) => event.stopPropagation());
  return element;
}

function paintMute(target: Popup, muted: boolean): void {
  const label = muted ? "Rétablir le son" : "Couper le son";
  target.mute.replaceChildren(icon(target.window.document, muted ? "volume-off" : "volume"));
  target.mute.setAttribute("aria-label", label);
  target.mute.title = label;
  target.mute.dataset.muted = muted ? "true" : "false";
}

async function documentOf(opened: Window): Promise<Document | null> {
  const started = performance.now();
  while (performance.now() - started < READY_MS) {
    let ready = false;
    try {
      ready = opened.document.readyState === "complete" && opened.document.body !== null;
    } catch {
      ready = false;
    }
    if (ready) {
      return opened.document;
    }
    await new Promise((resolve) => setTimeout(resolve, 40));
  }
  return null;
}

function forget(): void {
  if (watcher !== null) {
    clearInterval(watcher);
    watcher = null;
  }
  unguard?.();
  unguard = null;
  popup = null;
  pipKey.set(null);
}

function build(opened: Window, owner: Document, target: PipTarget, controls: PipControls): Popup {
  const Sheet = (opened as Window & { CSSStyleSheet: typeof CSSStyleSheet }).CSSStyleSheet;
  const sheet = new Sheet();
  sheet.replaceSync(PIP_CSS);
  owner.adoptedStyleSheets = [sheet];
  const stage = owner.createElement("div");
  stage.className = "stage";
  stage.dataset.testid = "pip-stage";
  const video = owner.createElement("video");
  video.muted = true;
  video.autoplay = true;
  video.playsInline = true;
  video.dataset.testid = "pip-video";
  const bar = owner.createElement("div");
  bar.className = "bar";
  const title = owner.createElement("span");
  title.className = "title";
  const built: Popup = {
    window: opened,
    video,
    title,
    mute: button(owner, "volume", "Couper le son", "pip-mute", () => {
      paintMute(built, built.controls.toggleMute());
    }),
    controls,
  };
  const back = button(owner, "fullscreen-exit", "Revenir dans rcord", "pip-return", () => {
    built.controls.returnToApp();
    void desktopInvoke("return_from_pip");
  });
  const close = button(owner, "close", "Fermer l'incrustation", "pip-close", () => {
    void desktopInvoke("close_stream_pip");
  });
  close.classList.add("close");
  bar.append(title, built.mute, back, close);
  stage.append(video, bar);
  stage.addEventListener("mousedown", (event) => {
    if (event.button === 0 && event.detail === 1) {
      void desktopInvoke("drag_stream_pip");
    }
  });
  stage.addEventListener("dblclick", () => {
    built.controls.returnToApp();
    void desktopInvoke("return_from_pip");
  });
  owner.body.replaceChildren(stage);
  return built;
}

function show(target: Popup, next: PipTarget, controls: PipControls): void {
  target.controls = controls;
  if (target.video.srcObject !== next.stream) {
    target.video.srcObject = next.stream;
  }
  void target.video.play().catch(() => undefined);
  target.title.textContent = next.title;
  target.window.document.title = `${next.title} · rcord`;
  paintMute(target, next.muted);
}

async function openDesktop(target: PipTarget, controls: PipControls): Promise<boolean> {
  if (popup !== null && !popup.window.closed) {
    show(popup, target, controls);
    pipKey.set(target.key);
    guard(target.key);
    return true;
  }
  const opened = window.open(PIP_ADDRESS, PIP_NAME, pipFeatures(window.screen as Screen & { availLeft: number; availTop: number }));
  if (opened === null) {
    return false;
  }
  const owner = await documentOf(opened);
  if (owner === null) {
    return false;
  }
  const built = build(opened, owner, target, controls);
  popup = built;
  show(built, target, controls);
  pipKey.set(target.key);
  guard(target.key);
  watcher = setInterval(() => {
    if (popup === null || popup.window.closed) {
      forget();
    }
  }, WATCH_MS);
  return true;
}

async function openWeb(target: PipTarget): Promise<boolean> {
  const video = target.video;
  if (video === null || typeof video.requestPictureInPicture !== "function") {
    return false;
  }
  try {
    await video.requestPictureInPicture();
  } catch {
    return false;
  }
  webVideo = video;
  pipKey.set(target.key);
  guard(target.key);
  video.addEventListener(
    "leavepictureinpicture",
    () => {
      unguard?.();
      unguard = null;
      webVideo = null;
      pipKey.set(null);
    },
    { once: true },
  );
  return true;
}

export function openPip(target: PipTarget, controls: PipControls): Promise<boolean> {
  return DESKTOP ? openDesktop(target, controls) : openWeb(target);
}

export function refreshPip(target: PipTarget, controls: PipControls): void {
  if (popup !== null && !popup.window.closed) {
    show(popup, target, controls);
  }
}

export function pausePip(): void {
  if (popup === null || popup.window.closed) {
    return;
  }
  popup.video.srcObject = null;
  popup.title.textContent = PIP_PAUSED;
  popup.window.document.title = `${PIP_PAUSED} · rcord`;
}

export function closePip(): void {
  if (DESKTOP) {
    if (popup !== null) {
      void desktopInvoke("close_stream_pip");
    }
    forget();
    return;
  }
  if (webVideo !== null && document.pictureInPictureElement === webVideo) {
    void document.exitPictureInPicture().catch(() => undefined);
  }
  unguard?.();
  unguard = null;
  webVideo = null;
  pipKey.set(null);
}
