import type { ActionReturn } from "svelte/action";

export const TOOLTIP_DELAY_MS = 450;
export const TOOLTIP_GAP = 8;
export const STASHED_TITLE = "data-rcord-title";

type Placement = { top: number; left: number; below: boolean };

let bubble: HTMLDivElement | null = null;
let owner: Element | null = null;
let timer: ReturnType<typeof setTimeout> | null = null;
let installed = false;

export function tooltipPlacement(
  anchor: { top: number; bottom: number; left: number; width: number },
  size: { width: number; height: number },
  viewport: { width: number; height: number },
): Placement {
  const below = anchor.top - size.height - TOOLTIP_GAP < 4;
  const top = below ? anchor.bottom + TOOLTIP_GAP : anchor.top - size.height - TOOLTIP_GAP;
  const centre = anchor.left + anchor.width / 2 - size.width / 2;
  const left = Math.min(Math.max(centre, 4), Math.max(viewport.width - size.width - 4, 4));
  return { top, left, below };
}

function element(): HTMLDivElement {
  if (bubble === null) {
    bubble = document.createElement("div");
    bubble.className = "rcord-tooltip";
    bubble.setAttribute("role", "tooltip");
    bubble.setAttribute("aria-hidden", "true");
    bubble.id = "rcord-tooltip";
    bubble.hidden = true;
    document.body.append(bubble);
  }
  return bubble;
}

function clearTimer(): void {
  if (timer !== null) {
    clearTimeout(timer);
    timer = null;
  }
}

export function hideTooltip(): void {
  clearTimer();
  if (owner !== null) {
    const stashed = owner.getAttribute(STASHED_TITLE);
    if (stashed !== null) {
      if (!owner.hasAttribute("title")) {
        owner.setAttribute("title", stashed);
      }
      owner.removeAttribute(STASHED_TITLE);
    }
    if (owner.getAttribute("aria-describedby") === "rcord-tooltip") {
      owner.removeAttribute("aria-describedby");
    }
  }
  owner = null;
  if (bubble !== null) {
    bubble.hidden = true;
  }
}

export function showTooltip(target: Element, text: string, describe: boolean): void {
  clearTimer();
  if (owner !== null && owner !== target) {
    hideTooltip();
  }
  if (text.trim() === "" || !target.isConnected) {
    return;
  }
  owner = target;
  const node = element();
  node.textContent = text;
  node.hidden = false;
  const rect = target.getBoundingClientRect();
  const placed = tooltipPlacement(
    rect,
    { width: node.offsetWidth, height: node.offsetHeight },
    { width: window.innerWidth, height: window.innerHeight },
  );
  node.style.setProperty("top", `${placed.top}px`);
  node.style.setProperty("left", `${placed.left}px`);
  node.dataset.side = placed.below ? "below" : "above";
  if (describe && !target.hasAttribute("aria-describedby")) {
    target.setAttribute("aria-describedby", "rcord-tooltip");
  }
}

function named(target: Element): boolean {
  return target.hasAttribute("aria-label") || (target.textContent ?? "").trim() !== "";
}

function schedule(target: Element, text: string, describe: boolean, delay: number): void {
  clearTimer();
  timer = setTimeout(() => {
    timer = null;
    showTooltip(target, text, describe);
  }, delay);
}

function titled(start: EventTarget | null): Element | null {
  if (!(start instanceof Element)) {
    return null;
  }
  const found = start.closest("[title]");
  return found !== null && named(found) && found.closest("[data-rcord-native-title]") === null ? found : null;
}

function stash(target: Element): string {
  const title = target.getAttribute("title") ?? "";
  target.setAttribute(STASHED_TITLE, title);
  target.removeAttribute("title");
  return title;
}

export function installTooltips(): void {
  if (installed) {
    return;
  }
  installed = true;
  document.addEventListener("pointerover", (event) => {
    const target = titled(event.target);
    if (target === null || target === owner) {
      return;
    }
    hideTooltip();
    owner = target;
    schedule(target, stash(target), false, TOOLTIP_DELAY_MS);
  });
  document.addEventListener("pointerout", (event) => {
    if (owner !== null && !(event.relatedTarget instanceof Node && owner.contains(event.relatedTarget))) {
      hideTooltip();
    }
  });
  document.addEventListener("focusin", (event) => {
    const target = titled(event.target);
    if (target === null || !(target as HTMLElement).matches(":focus-visible")) {
      return;
    }
    hideTooltip();
    owner = target;
    schedule(target, stash(target), false, 0);
  });
  document.addEventListener("focusout", hideTooltip);
  document.addEventListener("pointerdown", hideTooltip, true);
  document.addEventListener("keydown", (event) => {
    if (event.key === "Escape" && owner !== null && bubble !== null && !bubble.hidden) {
      hideTooltip();
    }
  });
  window.addEventListener("scroll", hideTooltip, true);
}

export function tooltip(node: HTMLElement, text: string): ActionReturn<string> {
  let current = text;
  const enter = () => schedule(node, current, true, TOOLTIP_DELAY_MS);
  const focus = () => {
    if (node.matches(":focus-visible")) {
      schedule(node, current, true, 0);
    }
  };
  const leave = () => {
    if (owner === node || timer !== null) {
      hideTooltip();
    }
  };
  node.addEventListener("pointerenter", enter);
  node.addEventListener("pointerleave", leave);
  node.addEventListener("focusin", focus);
  node.addEventListener("focusout", leave);
  return {
    update(next: string) {
      current = next;
      if (owner === node && bubble !== null && !bubble.hidden) {
        bubble.textContent = next;
      }
    },
    destroy() {
      node.removeEventListener("pointerenter", enter);
      node.removeEventListener("pointerleave", leave);
      node.removeEventListener("focusin", focus);
      node.removeEventListener("focusout", leave);
      if (owner === node) {
        hideTooltip();
      }
    },
  };
}
