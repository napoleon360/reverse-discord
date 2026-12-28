import type { ActionReturn } from "svelte/action";
import { covered } from "./panels";

export function cover(node: HTMLElement, selector: string | null): ActionReturn<string | null> {
  const host = selector === null ? null : document.querySelector<HTMLElement>(selector);
  if (host === null) {
    return {};
  }
  const hidden = [...host.children].filter((child): child is HTMLElement => child instanceof HTMLElement && !child.inert);
  for (const child of hidden) {
    child.inert = true;
  }
  host.append(node);
  covered.set(true);
  return {
    destroy() {
      for (const child of hidden) {
        child.inert = false;
      }
      node.remove();
      covered.set(false);
    },
  };
}
