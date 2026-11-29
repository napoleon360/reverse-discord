import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import "./overlay.css";
import {
  NOTICES_MAX,
  NOTICE_LIFETIME_MS,
  OVERLAY_EVENT,
  OVERLAY_NOTICE_EVENT,
  cameraRows,
  describeRow,
  initialsOf,
  readNotice,
  readSnapshot,
  shortcutLabel,
  streamingRows,
  toneOf,
  visibleRows,
} from "./view";
import type { NoticeKind, OverlayNotice, OverlayRow, OverlaySnapshot, ShownRow } from "./view";

const SVG = "http://www.w3.org/2000/svg";
const ICONS: Readonly<Record<string, readonly string[]>> = {
  mic: ["M12 3a3 3 0 0 0-3 3v5a3 3 0 0 0 6 0V6a3 3 0 0 0-3-3z", "M5.5 11a6.5 6.5 0 0 0 13 0", "M12 17.5V21", "M9 21h6"],
  micOff: [
    "M12 3a3 3 0 0 0-3 3v5a3 3 0 0 0 6 0V6a3 3 0 0 0-3-3z",
    "M5.5 11a6.5 6.5 0 0 0 13 0",
    "M12 17.5V21",
    "M9 21h6",
    "M3.5 3.5l17 17",
  ],
  headphones: [
    "M4 15v-3a8 8 0 0 1 16 0v3",
    "M4 14.5h2.5a1 1 0 0 1 1 1V19a1 1 0 0 1-1 1h-1A1.5 1.5 0 0 1 4 18.5z",
    "M20 14.5h-2.5a1 1 0 0 0-1 1V19a1 1 0 0 0 1 1h1a1.5 1.5 0 0 0 1.5-1.5z",
  ],
  headphonesOff: [
    "M4 15v-3a8 8 0 0 1 16 0v3",
    "M4 14.5h2.5a1 1 0 0 1 1 1V19a1 1 0 0 1-1 1h-1A1.5 1.5 0 0 1 4 18.5z",
    "M20 14.5h-2.5a1 1 0 0 0-1 1V19a1 1 0 0 0 1 1h1a1.5 1.5 0 0 0 1.5-1.5z",
    "M3.5 3.5l17 17",
  ],
  pin: ["M9 4h6l-1 5 3 3v2H7v-2l3-3z", "M12 14v6"],
  speaker: ["M4 9.5h3l4-3.5v12l-4-3.5H4z", "M15 9.6a3.4 3.4 0 0 1 0 4.8", "M17.6 7a7 7 0 0 1 0 10"],
  live: ["M3 6.5h18v11H3z", "M8 21h8", "M12 17.5V21"],
  camera: ["M3.5 7.5h11v9h-11z", "M14.5 10.5l6-3v9l-6-3"],
  gamepad: ["M6 9h12a3 3 0 0 1 3 3v2a3 3 0 0 1-5.2 2L14 14h-4l-1.8 2A3 3 0 0 1 3 14v-2a3 3 0 0 1 3-3z", "M8 11v3", "M6.5 12.5h3", "M15.5 12h.01", "M17.5 13.5h.01"],
  message: ["M4 5.5h16v10H9l-5 4z"],
  bell: ["M6 16V11a6 6 0 0 1 12 0v5l1.5 2h-15z", "M10 20.5a2 2 0 0 0 4 0"],
};
const NOTICE_ICONS: Readonly<Record<NoticeKind, string>> = {
  message: "message",
  welcome: "bell",
  go_live: "live",
  game_activity: "gamepad",
  playing: "gamepad",
};
const DRAG_REGION = "data-tauri-drag-region";

const root = document.getElementById("overlay");
let current: OverlaySnapshot = readSnapshot(null);
let notices: Array<OverlayNotice & { id: number; until: number }> = [];
let seed = 0;
let lastFit = "";
let lastZones = "";

function icon(name: string, label: string | null = null): SVGSVGElement {
  const svg = document.createElementNS(SVG, "svg");
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("class", "icon");
  if (label === null) {
    svg.setAttribute("aria-hidden", "true");
  } else {
    svg.setAttribute("role", "img");
    svg.setAttribute("aria-label", label);
  }
  for (const outline of ICONS[name] ?? []) {
    const path = document.createElementNS(SVG, "path");
    path.setAttribute("d", outline);
    svg.append(path);
  }
  return svg;
}

function element<K extends keyof HTMLElementTagNameMap>(tag: K, className: string, label = ""): HTMLElementTagNameMap[K] {
  const node = document.createElement(tag);
  node.className = className;
  if (label !== "") {
    node.textContent = label;
  }
  return node;
}

function avatarOf(row: OverlayRow): HTMLElement {
  const avatar = element("span", `avatar tone-${toneOf(row.id)}`);
  if (row.avatar !== null) {
    const image = document.createElement("img");
    image.alt = "";
    image.referrerPolicy = "no-referrer";
    image.decoding = "async";
    image.src = row.avatar;
    image.addEventListener("error", () => {
      image.remove();
      avatar.textContent = initialsOf(row.name);
    });
    avatar.append(image);
  } else {
    avatar.textContent = initialsOf(row.name);
  }
  return avatar;
}

function rowOf(row: ShownRow): HTMLLIElement {
  const item = element("li", "row pill");
  item.classList.toggle("speaking", row.speaking);
  item.classList.toggle("whispering", row.whispering);
  item.classList.toggle("nameless", !row.showName);
  item.dataset.userId = row.id;
  item.setAttribute("aria-label", describeRow(row));
  item.append(avatarOf(row));
  if (row.showName) {
    item.append(element("span", "name", row.name));
  }
  if (row.whispering && row.showName) {
    item.append(element("span", "badge whisper", "Chuchote"));
  }
  if (row.muted) {
    item.append(icon("micOff", "micro coupé"));
  }
  if (row.deafened) {
    item.append(icon("headphonesOff", "sourdine"));
  }
  return item;
}

function header(snapshot: OverlaySnapshot): HTMLElement {
  const head = element("div", "channel pill");
  head.append(icon("speaker"));
  const titles = element("span", "titles");
  titles.append(element("span", "kicker", "Salon vocal"));
  if (snapshot.channel !== null) {
    titles.append(element("span", "where", snapshot.channel));
  }
  head.append(titles);
  const pin = element("span", snapshot.locked ? "pin" : "pin open");
  pin.title = snapshot.locked
    ? `Verrouillé : ${shortcutLabel(snapshot.shortcut)} pour déverrouiller`
    : "Déverrouillé : glissez pour déplacer";
  pin.append(icon("pin", snapshot.locked ? "overlay verrouillé" : "overlay déverrouillé"));
  head.append(pin);
  return head;
}

function action(name: "toggle-mute" | "toggle-deafen", on: boolean, label: string, glyph: string): HTMLButtonElement {
  const button = element("button", on ? "action on" : "action");
  button.type = "button";
  button.dataset.zone = name;
  button.setAttribute("aria-pressed", String(on));
  button.setAttribute("aria-label", label);
  button.title = label;
  button.append(icon(glyph));
  button.addEventListener("click", () => {
    void invoke("overlay_action", { action: name }).catch(() => undefined);
  });
  return button;
}

function quickActions(snapshot: OverlaySnapshot): HTMLElement {
  const bar = element("div", "actions pill");
  bar.append(
    action("toggle-mute", snapshot.selfMuted, snapshot.selfMuted ? "Réactiver le micro" : "Couper le micro", snapshot.selfMuted ? "micOff" : "mic"),
    action(
      "toggle-deafen",
      snapshot.selfDeafened,
      snapshot.selfDeafened ? "Réactiver le son" : "Mettre en sourdine",
      snapshot.selfDeafened ? "headphonesOff" : "headphones",
    ),
  );
  return bar;
}

function chips(rows: readonly OverlayRow[], className: string, glyph: string, prefix: string): HTMLElement {
  const list = element("ul", `chips ${className}`);
  for (const row of rows) {
    const chip = element("li", "chip pill");
    chip.append(icon(glyph), element("span", "tag", prefix), element("span", "name", row.name));
    list.append(chip);
  }
  return list;
}

function noticeOf(notice: OverlayNotice): HTMLElement {
  const card = element("li", `notice pill kind-${notice.kind}`);
  card.setAttribute("role", "status");
  card.append(icon(NOTICE_ICONS[notice.kind]));
  const words = element("span", "words");
  words.append(element("span", "title", notice.title));
  if (notice.body !== "") {
    words.append(element("span", "body", notice.body));
  }
  card.append(words);
  return card;
}

function report(): void {
  if (root === null) {
    return;
  }
  const box = root.getBoundingClientRect();
  const fit = `${Math.ceil(box.width)}x${Math.ceil(box.height)}`;
  if (fit !== lastFit && box.width > 0 && box.height > 0) {
    lastFit = fit;
    void invoke("overlay_fit", { width: box.width, height: box.height }).catch(() => undefined);
  }
  const zones = [...root.querySelectorAll<HTMLElement>("[data-zone]")].map((node) => {
    const rect = node.getBoundingClientRect();
    return { x: rect.left, y: rect.top, width: rect.width, height: rect.height };
  });
  const encoded = JSON.stringify(zones);
  if (encoded !== lastZones) {
    lastZones = encoded;
    void invoke("overlay_hit_zones", { zones }).catch(() => undefined);
  }
}

function render(): void {
  if (root === null) {
    return;
  }
  const snapshot = current;
  const now = Date.now();
  notices = notices.filter((notice) => notice.until > now);
  document.documentElement.classList.toggle("unlocked", !snapshot.locked);
  root.dataset.size = snapshot.voice.avatar_size;
  const parts: HTMLElement[] = [];
  if (snapshot.widgets.voice) {
    parts.push(header(snapshot));
    const { shown, hidden } = visibleRows(snapshot.participants, snapshot.voice);
    const list = element("ul", "rows");
    list.setAttribute("aria-label", "Participants du salon vocal");
    list.append(...shown.map(rowOf));
    if (hidden > 0) {
      list.append(element("li", "more pill", `+${hidden}`));
    }
    parts.push(list);
  }
  if (snapshot.widgets.quick_actions) {
    parts.push(quickActions(snapshot));
  }
  const live = streamingRows(snapshot.participants);
  if (snapshot.widgets.streams && live.length > 0) {
    parts.push(chips(live, "live", "live", "EN DIRECT"));
  }
  const cameras = cameraRows(snapshot.participants);
  if (snapshot.widgets.video && cameras.length > 0) {
    parts.push(chips(cameras, "cameras", "camera", "Caméra"));
  }
  if (snapshot.widgets.activity && snapshot.activity !== null) {
    const activity = element("p", "activity pill");
    activity.append(icon("gamepad"), element("span", "name", snapshot.activity));
    parts.push(activity);
  }
  if (snapshot.widgets.notifications && notices.length > 0) {
    const stack = element("ol", "notices");
    stack.append(...notices.map(noticeOf));
    parts.push(stack);
  }
  root.replaceChildren(...parts);
  for (const node of [document.body, root, ...root.querySelectorAll("*")]) {
    node.toggleAttribute(DRAG_REGION, !snapshot.locked && node.closest("button") === null);
  }
  requestAnimationFrame(report);
}

function adopt(value: unknown): void {
  current = readSnapshot(value);
  render();
}

function notify(value: unknown): void {
  const notice = readNotice(value);
  if (notice === null) {
    return;
  }
  seed += 1;
  notices = [...notices, { ...notice, id: seed, until: Date.now() + NOTICE_LIFETIME_MS }].slice(-NOTICES_MAX);
  render();
  setTimeout(render, NOTICE_LIFETIME_MS + 50);
}

void listen(OVERLAY_EVENT, (event) => adopt(event.payload)).catch(() => undefined);
void listen(OVERLAY_NOTICE_EVENT, (event) => notify(event.payload)).catch(() => undefined);
void invoke("overlay_snapshot")
  .then(adopt)
  .catch(() => undefined);
