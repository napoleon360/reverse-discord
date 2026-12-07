import type { ActionReturn } from "svelte/action";

type Owner = () => HTMLElement | null;

const OWNED_ATTRIBUTE = "data-portal-owned";
const DEPTH_MAX = 8;
const owners = new WeakMap<Element, Owner>();
const hosted = new Set<HTMLElement>();
let following = false;

function layerHost(): HTMLElement {
  const full = document.fullscreenElement;
  return full instanceof HTMLElement ? full : document.body;
}

function rehome(): void {
  const target = layerHost();
  for (const node of hosted) {
    if (node.parentElement !== target && !node.contains(target) && node.querySelector("iframe") === null) {
      target.appendChild(node);
    }
  }
}

export function portal(node: HTMLElement, owner?: Owner): ActionReturn<Owner | undefined> {
  if (owner !== undefined) {
    owners.set(node, owner);
    node.setAttribute(OWNED_ATTRIBUTE, "");
  }
  hosted.add(node);
  if (!following) {
    following = true;
    document.addEventListener("fullscreenchange", rehome);
  }
  layerHost().appendChild(node);
  return {
    update(next: Owner | undefined) {
      if (next === undefined) {
        owners.delete(node);
        node.removeAttribute(OWNED_ATTRIBUTE);
      } else {
        owners.set(node, next);
        node.setAttribute(OWNED_ATTRIBUTE, "");
      }
    },
    destroy() {
      hosted.delete(node);
      owners.delete(node);
      node.remove();
    },
  };
}

function ownedRoot(node: Node): Element | null {
  const element = node instanceof Element ? node : node.parentElement;
  return element === null ? null : element.closest(`[${OWNED_ATTRIBUTE}]`);
}

export function holds(container: Node, target: Node | null): boolean {
  let current = target;
  for (let depth = 0; current !== null && depth < DEPTH_MAX; depth += 1) {
    if (container.contains(current)) {
      return true;
    }
    const root = ownedRoot(current);
    current = root === null ? null : (owners.get(root)?.() ?? null);
  }
  return false;
}
