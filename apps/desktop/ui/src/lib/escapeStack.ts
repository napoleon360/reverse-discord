import type { ActionReturn } from "svelte/action";
import { holds } from "./portal";

type Layer = { node: HTMLElement; close: () => void };

const layers: Layer[] = [];

function holdsFocus(layer: Layer): boolean {
  const focused = document.activeElement;
  return focused === null || focused === document.body || holds(layer.node, focused);
}

function onKeydown(event: KeyboardEvent): void {
  if (event.key !== "Escape" || event.isComposing) {
    return;
  }
  const top = layers[layers.length - 1];
  if (top === undefined || !holdsFocus(top)) {
    return;
  }
  event.preventDefault();
  event.stopImmediatePropagation();
  top.close();
}

export function escapeLayer(node: HTMLElement, close: () => void): ActionReturn<() => void> {
  const layer: Layer = { node, close };
  layers.push(layer);
  node.dataset.escapeLayer = "";
  if (layers.length === 1) {
    window.addEventListener("keydown", onKeydown, true);
  }
  return {
    update(next: () => void) {
      layer.close = next;
    },
    destroy() {
      const index = layers.indexOf(layer);
      if (index >= 0) {
        layers.splice(index, 1);
      }
      if (layers.length === 0) {
        window.removeEventListener("keydown", onKeydown, true);
      }
    },
  };
}
