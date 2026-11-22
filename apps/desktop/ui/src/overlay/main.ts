import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import "./overlay.css";
import { OVERLAY_EVENT, describeRow, initialsOf, readSnapshot, toneOf } from "./view";
import type { OverlayRow, OverlaySnapshot } from "./view";

const SVG = "http://www.w3.org/2000/svg";
const MIC_OFF = [
  "M12 3a3 3 0 0 0-3 3v5a3 3 0 0 0 6 0V6a3 3 0 0 0-3-3z",
  "M5.5 11a6.5 6.5 0 0 0 13 0",
  "M12 17.5V21",
  "M9 21h6",
  "M3.5 3.5l17 17",
];
const HEADPHONES_OFF = [
  "M4 15v-3a8 8 0 0 1 16 0v3",
  "M4 14.5h2.5a1 1 0 0 1 1 1V19a1 1 0 0 1-1 1h-1A1.5 1.5 0 0 1 4 18.5z",
  "M20 14.5h-2.5a1 1 0 0 0-1 1V19a1 1 0 0 0 1 1h1a1.5 1.5 0 0 0 1.5-1.5z",
  "M3.5 3.5l17 17",
];
const DRAG_REGION = "data-tauri-drag-region";

const list = document.getElementById("overlay");

function icon(paths: readonly string[], label: string): SVGSVGElement {
  const svg = document.createElementNS(SVG, "svg");
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("class", "icon");
  svg.setAttribute("aria-label", label);
  for (const outline of paths) {
    const path = document.createElementNS(SVG, "path");
    path.setAttribute("d", outline);
    svg.append(path);
  }
  return svg;
}

function avatarOf(row: OverlayRow): HTMLElement {
  const avatar = document.createElement("span");
  avatar.className = `avatar tone-${toneOf(row.id)}`;
  if (row.avatar !== null) {
    const image = document.createElement("img");
    image.alt = "";
    image.referrerPolicy = "no-referrer";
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

function rowOf(row: OverlayRow): HTMLLIElement {
  const item = document.createElement("li");
  item.className = "row";
  item.classList.toggle("speaking", row.speaking);
  item.classList.toggle("whispering", row.whispering);
  item.dataset.userId = row.id;
  item.setAttribute("aria-label", describeRow(row));
  const name = document.createElement("span");
  name.className = "name";
  name.textContent = row.name;
  item.append(avatarOf(row), name);
  if (row.whispering) {
    const badge = document.createElement("span");
    badge.className = "badge whisper";
    badge.textContent = "Chuchote";
    item.append(badge);
  }
  if (row.muted) {
    item.append(icon(MIC_OFF, "micro coupé"));
  }
  if (row.deafened) {
    item.append(icon(HEADPHONES_OFF, "sourdine"));
  }
  return item;
}

function render(snapshot: OverlaySnapshot): void {
  if (list === null) {
    return;
  }
  document.documentElement.classList.toggle("unlocked", !snapshot.locked);
  list.replaceChildren(...snapshot.participants.map(rowOf));
  for (const element of [document.body, list, ...list.querySelectorAll("*")]) {
    element.toggleAttribute(DRAG_REGION, !snapshot.locked);
  }
}

void listen(OVERLAY_EVENT, (event) => render(readSnapshot(event.payload))).catch(() => undefined);
void invoke("overlay_snapshot")
  .then((snapshot) => render(readSnapshot(snapshot)))
  .catch(() => undefined);
